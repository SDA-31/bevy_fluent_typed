use super::{
	deferred::{self, Deferred},
	parallel::{MIN_FORMATTING_BINDINGS, MIN_REPAIR_BINDINGS, should_parallelize},
	selection::{Language, Policy, Route},
	state::State,
};
use crate::bevy::{
	ecs::system::SystemChangeTick,
	prelude::{
		Commands, DetectChanges, DetectChangesMut, Entity, Local, Mut, ParamSet, Query, Res, World,
	},
	utils::Parallel,
};
use crate::message::MsgIdentity;
use crate::state::{LocaleSnapshot, LocaleSnapshots, SnapshotStamp};
use crate::{
	CachePolicy, FluentScope, LocalizationTarget, LocalizationUpdate, Localized, TargetItem,
	UpdateResult, cache_policy,
};
use std::sync::Arc;

/// The adapter's declared query, extended with its binding and tracking state.
type Bindings<'w, 's, S, T> = Query<
	'w,
	's,
	(
		Entity,
		&'static Localized<T, S>,
		<T as LocalizationTarget>::Data,
		&'static mut State<S, T>,
	),
	<T as LocalizationTarget>::Filter,
>;

/// Potentially overlapping catalog and target borrows, accessed through a ParamSet.
type Parameters<'w, 's, S, T> = (
	(Option<Res<'w, S>>, Option<Res<'w, LocaleSnapshots<S>>>),
	Bindings<'w, 's, S, T>,
);

/// Work retained per worker until all parallel target callbacks have finished.
///
/// Structural updates run later on the World. Superseded weak message identities
/// are also retired together after the parallel pass.
struct Work<S: FluentScope> {
	deferred: Vec<Deferred<S>>,
	retired: Vec<MsgIdentity<S>>,
}

impl<S: FluentScope> Default for Work<S> {
	fn default() -> Self {
		Self {
			deferred: Vec::new(),
			retired: Vec::new(),
		}
	}
}

pub(super) fn refresh<S: FluentScope, T: LocalizationTarget>(world: &mut World) {
	match cache_policy::for_scope::<S>(world) {
		CachePolicy::Rendered => world.run_system_cached(refresh_bindings::<S, T, true>),
		CachePolicy::None => world.run_system_cached(refresh_bindings::<S, T, false>),
	}
	.expect("valid localization target query");
}

pub(super) fn unregister<S: FluentScope, T: LocalizationTarget>(world: &mut World) {
	let _ = world.unregister_system_cached(refresh_bindings::<S, T, true>);
	let _ = world.unregister_system_cached(refresh_bindings::<S, T, false>);
}

/// Catalog snapshot and invalidation clocks shared by one complete query pass.
struct Refresh<'a, S: FluentScope> {
	policy: &'a Policy<Language<S>>,
	snapshots: &'a Option<Arc<Vec<LocaleSnapshot<S>>>>,
	stamp: Option<SnapshotStamp>,
	catalog: &'a Option<S::Limited>,
	changed: bool,
	sources_changed: bool,
	previous: u64,
	current: u64,
	this_run: u32,
}

impl<S: FluentScope> Refresh<'_, S> {
	fn binding_changed<T: LocalizationTarget>(
		&self,
		binding: &Localized<T, S>,
		state: &State<S, T>,
	) -> bool {
		!state.current(&binding.message, self.previous)
			|| state.locale != binding.locale
			|| state.placeholder != binding.placeholder
			|| state
				.route
				.as_ref()
				.is_none_or(|old| self.route(binding).changed(old, state.backup.is_some()))
	}

	fn route<T: LocalizationTarget>(&self, binding: &Localized<T, S>) -> Route<Language<S>> {
		self.policy
			.route(binding, self.snapshots.as_deref().map(Vec::as_slice))
	}

	/// Unvisited rows stay invalidated until consumed; clean rows need no lookup
	/// while neither catalog source's version has changed since its last snapshot.
	fn invalidated<T: LocalizationTarget>(
		&self,
		binding: &Localized<T, S>,
		state: &State<S, T>,
	) -> bool {
		self.binding_changed(binding, state)
			|| self.sources_changed && state.snapshot != self.stamp(binding)
	}

	/// Resolve the selected catalog and its identity together, once per update.
	fn selected<T: LocalizationTarget>(
		&self,
		binding: &Localized<T, S>,
	) -> Option<(&S::Limited, SnapshotStamp)> {
		match binding.locale {
			None => self.catalog.as_ref().zip(self.stamp),
			Some(locale) => self
				.snapshots
				.as_deref()
				.and_then(|snapshots| snapshots.iter().find(|snapshot| snapshot.locale == locale))
				.map(|snapshot| (&snapshot.value, snapshot.stamp)),
		}
	}

	fn stamp<T: LocalizationTarget>(&self, binding: &Localized<T, S>) -> Option<SnapshotStamp> {
		match binding.locale {
			None => self.stamp,
			Some(locale) => self
				.snapshots
				.as_deref()
				.and_then(|snapshots| snapshots.iter().find(|snapshot| snapshot.locale == locale))
				.map(|snapshot| snapshot.stamp),
		}
	}
}

fn needs_update<S: FluentScope, T: LocalizationTarget>(
	binding: &Localized<T, S>,
	data: &TargetItem<'_, '_, T>,
	state: &mut Mut<'_, State<S, T>>,
	frame: &Refresh<S>,
) -> bool {
	let invalidated = frame.invalidated(binding, state);
	let changed = invalidated || state.pending;
	let update =
		LocalizationUpdate::cached(changed, "").observe(State::observed(state), frame.this_run);
	let needed = T::needs_update(data, &update)
		|| binding.requested.is_none() && state.observed_result.is_some();

	// A predicate can suspend work across catalog changes. Keep the old visit
	// until that invalidation is handled, so a later pass uses the latest value.
	if !needed && !invalidated {
		state.bypass_change_detection().pass = frame.current;
	}

	needed
}

fn update<S: FluentScope, T: LocalizationTarget, const CACHE: bool>(
	entity: Entity,
	binding: &Localized<T, S>,
	data: TargetItem<'_, '_, T>,
	mut tracking: Mut<'_, State<S, T>>,
	frame: &Refresh<S>,
) -> (Option<MsgIdentity<S>>, Option<Deferred<S>>) {
	let Refresh {
		current, this_run, ..
	} = *frame;
	let observed = State::observed(&tracking);
	let state = tracking.bypass_change_detection();
	let selected = frame.selected(binding);
	let snapshot = selected.map(|(_, stamp)| stamp);
	let invalidated = frame.binding_changed(binding, state)
		|| frame.sources_changed && state.snapshot != snapshot;
	state.pending |= invalidated;
	let route = frame.route(binding);
	if invalidated {
		state.prepared = None;
	}

	if !state.pending
		&& binding.requested.is_none()
		&& let Some(outcome) = state.observed_result.clone()
	{
		let update = LocalizationUpdate::cached(false, "").observe(observed, this_run);
		if !T::needs_update(&data, &update) {
			state.pass = current;
			return (
				None,
				Some(Deferred {
					entity,
					locale: binding.locale,
					snapshot,
					message: binding.message.identity(),
					changed: false,
					text: None,
					read: true,
					applied: true,
					direct: true,
					outcome: Some(outcome),
					route: Some(route),
				}),
			);
		}
	}

	let captured = std::cell::Cell::new(None);
	let render = || {
		let (text, outcome) = route.format(
			&binding.message,
			selected.map(|(scope, _)| scope),
			frame.snapshots.as_deref().map(Vec::as_slice),
			&binding.placeholder,
		);
		captured.set(Some(outcome));
		text
	};

	let fresh = (CACHE && (invalidated || state.text.is_none())).then(render);

	let mut context = if CACHE {
		LocalizationUpdate::cached_update(
			state.pending,
			state.text.get_or_insert_with(Box::default),
			fresh,
		)
	} else {
		LocalizationUpdate::lazy(state.pending, &render)
	}
	.observe(observed, this_run);
	let result = T::update(data, &mut context);
	context.prepare_cache();
	let read = context.was_read();
	let mut outcome = captured.take().or_else(|| state.prepared.take());

	if CACHE && !read {
		state.prepared = outcome.clone();
	}

	if outcome.is_none() && binding.requested.is_none() && !invalidated {
		outcome = state.observed_result.clone();
	}
	let direct = matches!(result, UpdateResult::Done);
	let publish = read
		&& outcome.as_ref().is_some_and(|outcome| {
			binding.requested != Some(outcome.requested)
				|| binding.status != outcome.status
				|| state.backup.as_ref().map(|(l, _)| *l) != outcome.retain
		});
	let deferred = (!direct || publish).then(|| Deferred {
		entity,
		locale: binding.locale,
		snapshot,
		message: binding.message.identity(),
		changed: state.pending,
		text: if direct { None } else { context.into_owned() },
		read,
		applied: direct,
		direct,
		outcome,
		route: Some(route.clone()),
	});

	state.route = Some(route);
	if state.placeholder != binding.placeholder {
		state.placeholder.clone_from(&binding.placeholder);
	}

	if read && matches!(result, UpdateResult::Done) {
		state.pending = false;
	}

	state.pass = current;
	state.locale = binding.locale;
	state.snapshot = snapshot;
	let retired = if state
		.message
		.as_ref()
		.is_some_and(|identity| identity.matches(&binding.message))
	{
		None
	} else {
		state.message.replace(binding.message.identity())
	};

	if matches!(result, UpdateResult::Done) {
		State::confirm(&mut tracking);
	}

	(retired, deferred)
}

/// Execution path chosen without allocating another collection of binding rows.
enum RefreshPlan {
	/// Selection visited every row and found no target that needs an update.
	Idle,
	/// Update only the selected entities retained in the reusable pending buffer.
	Pending,
	/// Inspect and update the full query on the calling thread.
	Sequential,
	/// Run the native parallel query; selection has already stamped clean rows
	/// when `selected` is true, allowing the workers to skip them.
	Parallel { selected: bool },
}

/// Versions captured before callbacks; comparing them also catches writes made
/// by this system, which ordinary `is_changed` excludes on its next run.
#[derive(Default)]
struct SourceVersions {
	active: Option<SnapshotStamp>,
	fixed: Option<u64>,
}

fn refresh_bindings<S: FluentScope, T: LocalizationTarget, const CACHE: bool>(
	mut params: ParamSet<Parameters<S, T>>,
	mut work: Local<Parallel<Work<S>>>,
	mut pending: Local<Vec<Entity>>,
	mut pass: Local<u64>,
	mut versions: Local<SourceVersions>,
	ticks: SystemChangeTick,
	mut commands: Commands,
) {
	// Resource entities can also occur in user Data. End that resource borrow first.
	let (catalog, changed, snapshots, sources_changed, stamp, policy) = {
		let (resource, snapshots) = params.p0();
		let changed = versions.active.is_some() != resource.is_some()
			|| resource.as_ref().is_some_and(|value| value.is_changed());
		let stamp = resource
			.as_ref()
			.map(|resource| SnapshotStamp::from_change_tick(resource.last_changed().get()));
		let fixed = snapshots.as_ref().map(|table| table.version());
		let sources_changed = versions.active != stamp || versions.fixed != fixed;
		versions.active = stamp;
		versions.fixed = fixed;
		let policy = Policy::new::<S>(snapshots.as_deref());
		let selected = snapshots.as_ref().and_then(|table| table.selected.clone());
		let snapshots = snapshots.map(|table| table.ready.clone());
		if S::SEPARATE_VIEW {
			let selected = selected.as_ref();
			let stamp = selected.map(|row| row.stamp);
			let catalog = selected.map(|row| row.value.clone());
			(
				catalog,
				sources_changed,
				snapshots,
				sources_changed,
				stamp,
				policy,
			)
		} else {
			(
				resource.as_deref().map(S::limit),
				changed,
				snapshots,
				sources_changed,
				stamp,
				policy,
			)
		}
	};

	let mut bindings = params.p1();
	// Only a scheduling estimate is needed. Query's native upper bound avoids
	// traversing every row just to decide whether another traversal may parallelize.
	let count = bindings.iter().size_hint().1.unwrap_or(0);
	let previous = *pass;
	*pass = pass.wrapping_add(1);
	let current = *pass;
	let this_run = ticks.this_run().get();

	let frame = Refresh {
		policy: &policy,
		snapshots: &snapshots,
		stamp,
		catalog: &catalog,
		changed,
		sources_changed,
		previous,
		current,
		this_run,
	};

	let deferred = match plan_refresh::<S, T, CACHE>(&mut bindings, &mut pending, &frame, count) {
		RefreshPlan::Idle => return,
		RefreshPlan::Pending => refresh_pending::<S, T, CACHE>(&mut bindings, &mut pending, &frame),
		RefreshPlan::Sequential => refresh_sequential::<S, T, CACHE>(&mut bindings, &frame),
		RefreshPlan::Parallel { selected } => {
			refresh_parallel::<S, T, CACHE>(&mut bindings, &mut work, &frame, selected)
		}
	};

	deferred::queue::<S, T>(&mut commands, deferred, catalog, snapshots);
}

fn plan_refresh<S: FluentScope, T: LocalizationTarget, const CACHE: bool>(
	bindings: &mut Bindings<'_, '_, S, T>,
	pending: &mut Vec<Entity>,
	frame: &Refresh<S>,
	count: usize,
) -> RefreshPlan {
	if !should_parallelize(count, MIN_FORMATTING_BINDINGS.min(MIN_REPAIR_BINDINGS)) {
		return RefreshPlan::Sequential;
	}

	if !frame.changed {
		return select_pending::<S, T, CACHE>(bindings, pending, frame);
	}

	let minimum = if frame.catalog.is_some()
		|| frame
			.snapshots
			.as_ref()
			.is_some_and(|snapshots| !snapshots.is_empty())
	{
		MIN_FORMATTING_BINDINGS
	} else {
		MIN_REPAIR_BINDINGS
	};

	if count < minimum {
		return RefreshPlan::Sequential;
	}

	RefreshPlan::Parallel { selected: false }
}

fn select_pending<S: FluentScope, T: LocalizationTarget, const CACHE: bool>(
	bindings: &mut Bindings<'_, '_, S, T>,
	pending: &mut Vec<Entity>,
	frame: &Refresh<S>,
) -> RefreshPlan {
	pending.clear();
	let mut dirty = 0;
	let mut formatting = 0;
	let mut parallel = false;

	for (entity, binding, data, mut state) in bindings {
		if !needs_update(binding, &data, &mut state, frame) {
			continue;
		}

		dirty += 1;
		formatting += usize::from(frame.invalidated(binding, &state) || !CACHE);

		if parallel {
			continue;
		}

		parallel = formatting >= MIN_FORMATTING_BINDINGS || dirty >= MIN_REPAIR_BINDINGS;

		if parallel {
			pending.clear();
			continue;
		}

		pending.push(entity);
	}

	if dirty == 0 {
		return RefreshPlan::Idle;
	}

	if !parallel {
		return RefreshPlan::Pending;
	}

	RefreshPlan::Parallel { selected: true }
}

fn refresh_pending<S: FluentScope, T: LocalizationTarget, const CACHE: bool>(
	bindings: &mut Bindings<'_, '_, S, T>,
	pending: &mut Vec<Entity>,
	frame: &Refresh<S>,
) -> Vec<Deferred<S>> {
	let mut deferred = Vec::new();

	for entity in pending.drain(..) {
		let Ok((_, binding, data, state)) = bindings.get_mut(entity) else {
			continue;
		};
		let (retired, item) = update::<S, T, CACHE>(entity, binding, data, state, frame);

		drop(retired);
		deferred.extend(item);
	}

	deferred
}

fn refresh_sequential<S: FluentScope, T: LocalizationTarget, const CACHE: bool>(
	bindings: &mut Bindings<'_, '_, S, T>,
	frame: &Refresh<S>,
) -> Vec<Deferred<S>> {
	let mut deferred = Vec::new();

	for (entity, binding, data, mut state) in bindings {
		if !needs_update(binding, &data, &mut state, frame) {
			continue;
		}

		let (retired, item) = update::<S, T, CACHE>(entity, binding, data, state, frame);

		drop(retired);
		deferred.extend(item);
	}

	deferred
}

fn refresh_parallel<S: FluentScope, T: LocalizationTarget, const CACHE: bool>(
	bindings: &mut Bindings<'_, '_, S, T>,
	work: &mut Parallel<Work<S>>,
	frame: &Refresh<S>,
	selected: bool,
) -> Vec<Deferred<S>> {
	bindings.par_iter_mut().for_each_init(
		|| work.borrow_local_mut(),
		|work, (entity, binding, data, mut state)| {
			if selected && state.pass == frame.current {
				return;
			}

			if !needs_update(binding, &data, &mut state, frame) {
				return;
			}

			let (retired, deferred) = update::<S, T, CACHE>(entity, binding, data, state, frame);
			work.retired.extend(retired);
			work.deferred.extend(deferred);
		},
	);

	let mut deferred = Vec::new();

	for work in work.iter_mut() {
		work.retired.clear();
		deferred.append(&mut work.deferred);
	}

	deferred
}
