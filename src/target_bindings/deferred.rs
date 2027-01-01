use super::{
	failure::OwnedStatus,
	selection::{Language, Outcome, Policy, Route},
	state::State,
};
use crate::bevy::{
	ecs::query::QueryState,
	prelude::{Commands, DetectChangesMut, World},
};
use crate::message::MsgIdentity;
use crate::state::{LocaleSnapshot, LocaleSnapshots, SnapshotStamp};
use crate::{FluentScope, LocalizationTarget, LocalizationUpdate, Localized};
use std::sync::Arc;

/// Structural continuation of an adapter update, validated again before application.
///
/// The weak message identity rejects obsolete work without retaining captures.
/// Application and confirmation are separate passes so later hooks cannot make an
/// earlier row's observed change tick acknowledge an unapplied or overwritten value.
pub(super) struct Deferred<S: FluentScope> {
	pub(super) entity: crate::bevy::prelude::Entity,
	pub(super) message: MsgIdentity<S>,
	pub(super) locale: Option<<S::Catalog as crate::FluentCatalog>::Locale>,
	pub(super) snapshot: Option<SnapshotStamp>,
	/// A prepared value, or None while formatting remains lazy.
	pub(super) text: Option<String>,
	pub(super) changed: bool,
	/// Whether either the query callback or its continuation consumed the value.
	pub(super) read: bool,
	/// Whether this continuation ran, rather than being excluded by a later filter.
	pub(super) applied: bool,
	pub(super) direct: bool,
	pub(super) outcome: Option<Outcome<Language<S>>>,
	pub(super) route: Option<Route<Language<S>>>,
}

pub(super) fn queue<S: FluentScope, T: LocalizationTarget>(
	commands: &mut Commands,
	mut batch: Vec<Deferred<S>>,
	catalog: Option<S::Limited>,
	snapshots: Option<Arc<Vec<LocaleSnapshot<S>>>>,
) {
	if batch.is_empty() {
		return;
	}

	commands.queue(move |world: &mut World| {
		let mut query = world.query_filtered::<T::Data, T::Filter>();

		for item in &mut batch {
			if !item.direct {
				apply_one::<S, T>(world, &mut query, item, &catalog, &snapshots);
			}
		}

		// Earlier rows can be changed by hooks belonging to later rows. Confirm
		// only after all structural callbacks, using the adapter's same Query.
		for item in batch {
			confirm_one::<S, T>(world, &mut query, item);
		}

		// Later application writes must remain distinguishable from this batch.
		world.increment_change_tick();
	});
}

fn apply_one<S: FluentScope, T: LocalizationTarget>(
	world: &mut World,
	query: &mut QueryState<T::Data, T::Filter>,
	item: &mut Deferred<S>,
	catalog: &Option<S::Limited>,
	snapshots: &Option<Arc<Vec<LocaleSnapshot<S>>>>,
) {
	let this_run = world.change_tick().get();

	if query.get(world, item.entity).is_err() {
		return;
	}

	let Some(binding) = world.get::<Localized<T, S>>(item.entity) else {
		return;
	};

	if !current::<S, T>(world, binding, item) {
		return;
	}

	let route = Policy::new::<S>(world.get_resource::<LocaleSnapshots<S>>())
		.route(binding, snapshots.as_deref().map(Vec::as_slice));
	let placeholder = binding.placeholder.clone();
	let Ok(mut entity) = world.get_entity_mut(item.entity) else {
		return;
	};
	let Some(binding) = entity.get::<Localized<T, S>>() else {
		return;
	};

	let message = binding.message.clone();
	let observed = entity
		.get_ref::<State<S, T>>()
		.as_ref()
		.and_then(State::observed);
	let selected = match item.locale {
		None => catalog.as_ref(),
		Some(locale) => snapshots
			.as_ref()
			.and_then(|snapshots| snapshots.iter().find(|snapshot| snapshot.locale == locale))
			.map(|snapshot| &snapshot.value),
	};
	let captured = std::cell::Cell::new(None);
	let render = || {
		let (text, outcome) = route.format(
			&message,
			selected,
			snapshots.as_deref().map(Vec::as_slice),
			&placeholder,
		);
		captured.set(Some(outcome));
		text
	};

	let mut update = if let Some(text) = item.text.take() {
		LocalizationUpdate::owned(item.changed, text)
	} else {
		LocalizationUpdate::lazy(item.changed, &render)
	}
	.observe(observed, this_run);
	T::apply(&mut entity, &mut update);
	item.applied = true;
	item.read |= update.was_read();
	item.text = update.into_owned();

	if let Some(outcome) = captured.take() {
		item.outcome = Some(outcome);
	}
}

fn confirm_one<S: FluentScope, T: LocalizationTarget>(
	world: &mut World,
	query: &mut QueryState<T::Data, T::Filter>,
	item: Deferred<S>,
) {
	let Some(binding) = world.get::<Localized<T, S>>(item.entity) else {
		return;
	};

	if !current::<S, T>(world, binding, &item) {
		return;
	}

	let eligible = query.get(world, item.entity).is_ok();
	let confirmed = item.applied
		&& item.text.as_deref().is_some_and(|text| {
			query
				.get(world, item.entity)
				.is_ok_and(|data| T::matches(data, text))
		});
	let Some(mut state) = world.get_mut::<State<S, T>>(item.entity) else {
		return;
	};

	if !item.applied || !eligible {
		// A filter can exclude this row and return within one batch.
		// Its query visit cannot acknowledge a write that never ran.
		state.bypass_change_detection().pending = true;
		return;
	}

	state.bypass_change_detection().pending &= !item.read;

	if confirmed {
		State::confirm(&mut state);
	}

	if item.read {
		state.bypass_change_detection().prepared = None;
	}

	if item.read
		&& let Some(outcome) = item.outcome
	{
		publish::<S, T>(world, item.entity, outcome);
	}
}

fn publish<S: FluentScope, T: LocalizationTarget>(
	world: &mut World,
	entity: crate::bevy::prelude::Entity,
	outcome: Outcome<Language<S>>,
) {
	let Some(state) = world.get::<State<S, T>>(entity) else {
		return;
	};

	if state.backup.as_ref().map(|(l, _)| *l) != outcome.retain {
		let token = outcome.retain.map(|l| {
			(
				l,
				crate::demand::acquire_binding::<S>(world, Some(l), Some(None)),
			)
		});

		if let Some(mut state) = world.get_mut::<State<S, T>>(entity) {
			state.bypass_change_detection().backup = token;
		}
	}

	let Some(mut state) = world.get_mut::<State<S, T>>(entity) else {
		return;
	};
	let previous = &mut state.bypass_change_detection().observed_result;
	let changed = previous
		.as_ref()
		.is_none_or(|old| old.requested != outcome.requested || old.status != outcome.status);

	if changed {
		*previous = Some(outcome.clone());
	}

	let Some(mut binding) = world.get_mut::<Localized<T, S>>(entity) else {
		return;
	};

	if !changed {
		// A component replacement may clear the observation without changing
		// either the formatter or its result. Preserve the application's tick.
		let binding = binding.bypass_change_detection();
		binding.requested = Some(outcome.requested);
		binding.status = outcome.status;
		return;
	}

	binding.requested = Some(outcome.requested);
	binding.status = outcome.status;

	if let OwnedStatus::Failed { failures } = &binding.status {
		let event = crate::BindingFailed::<S::Catalog> {
			entity,
			target: std::any::TypeId::of::<T>(),
			scope: std::any::TypeId::of::<S>(),
			failures: failures.clone(),
		};
		crate::compatibility::write_failure(world, event);
	}
}

fn current<S: FluentScope, T: LocalizationTarget>(
	world: &World,
	binding: &Localized<T, S>,
	item: &Deferred<S>,
) -> bool {
	if !item.message.matches(&binding.message) || item.locale != binding.locale {
		return false;
	}

	let table = world.get_resource::<LocaleSnapshots<S>>();
	if let Some(previous) = &item.route {
		let route = Policy::new::<S>(table).route(binding, table.map(|t| t.ready.as_slice()));
		if route != *previous
			|| world.get::<State<S, T>>(item.entity).is_none_or(|state| {
				state.placeholder != binding.placeholder || state.route.as_ref() != Some(previous)
			}) {
			return false;
		}
	}

	let stamp = match binding.locale {
		None if S::SEPARATE_VIEW => world
			.get_resource::<crate::state::LocaleSnapshots<S>>()
			.and_then(|table| table.selected.as_ref())
			.map(|row| row.stamp),
		None => world.get_resource_ref::<S>().map(|resource| {
			use crate::bevy::prelude::DetectChanges;
			SnapshotStamp::from_change_tick(resource.last_changed().get())
		}),
		Some(locale) => world
			.get_resource::<crate::state::LocaleSnapshots<S>>()
			.and_then(|table| {
				table
					.ready
					.iter()
					.find(|snapshot| snapshot.locale == locale)
			})
			.map(|snapshot| snapshot.stamp),
	};
	stamp == item.snapshot
}

#[cfg(test)]
#[path = "tests/deferred.rs"]
mod tests;
