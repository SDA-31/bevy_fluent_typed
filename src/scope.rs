//! Immutable scope storage and type-erased publication hooks for generated providers.
#[cfg_attr(
	feature = "bevy-0-20",
	allow(
		deprecated,
		reason = "Private readiness hooks use the narrow resource view retained by Bevy 0.20."
	)
)]
use crate::bevy::ecs::world::{FilteredResources, FilteredResourcesBuilder};
use crate::bevy::prelude::*;
use crate::catalog::SharedScope;
use crate::{FluentCatalog, FluentScope, ModuleError, ModuleStatus, bindings};
use std::{
	any::TypeId,
	collections::{BTreeMap, BTreeSet, HashMap},
	sync::Arc,
};

/// Immutable parsed/assembled snapshot plus its contributing leaf revisions.
/// Its publication revision changes when the ready value is replaced or rebuilt.
pub(crate) struct ReadyScope {
	pub(crate) value: SharedScope,
	pub(crate) signature: Vec<(&'static str, u64)>,
	/// Publication stamp of this snapshot within its owning store.
	pub(crate) revision: u64,
}

/// Read-only access to ready scopes for typed navigation and provider assembly.
pub struct ModuleStore<C: FluentCatalog> {
	pub(crate) locale: C::Locale,
	/// Ready leaf and assembled-group snapshots keyed by nominal Rust type.
	pub(crate) values: HashMap<TypeId, ReadyScope>,
	pub(crate) limited: HashMap<TypeId, ReadyScope>,
	pub(crate) view_states: BTreeMap<&'static str, ModuleStatus>,
	pub(crate) full_demand: BTreeSet<&'static str>,
	pub(crate) view_demand: BTreeSet<&'static str>,
	pub(crate) states: BTreeMap<&'static str, ModuleStatus>,
	pub(crate) leaves: Arc<BTreeMap<&'static str, TypeId>>,
	pub(crate) scopes: Arc<[ScopeRegistration<C>]>,
	/// Index into the immutable schema, avoiding a scan during Idle restoration checks.
	pub(crate) scope_indices: Arc<HashMap<TypeId, usize>>,
	/// Monotonic active publication clock; staged stores are rebased before commit.
	pub(crate) revision: u64,
	/// Separate opt-in bookkeeping for loading-progress observers.
	pub(crate) progress_version: crate::progress::StoreVersion,
}

impl<C: FluentCatalog> ModuleStore<C> {
	pub(crate) fn new(locale: C::Locale) -> Self {
		let scopes: Arc<[ScopeRegistration<C>]> = C::scopes().into();
		let scope_indices: HashMap<_, _> = scopes
			.iter()
			.enumerate()
			.map(|(index, scope)| (scope.id, index))
			.collect();

		Self {
			locale,
			values: HashMap::new(),
			limited: HashMap::new(),
			view_states: BTreeMap::new(),
			full_demand: BTreeSet::new(),
			view_demand: BTreeSet::new(),
			states: BTreeMap::new(),
			leaves: Arc::new(
				C::modules()
					.into_iter()
					.map(|module| (module.path, module.scope))
					.collect(),
			),
			revision: 0,
			progress_version: crate::progress::StoreVersion::default(),
			scopes,
			scope_indices: Arc::new(scope_indices),
		}
	}

	/// Allocate empty locale data while reusing compiled schema metadata.
	pub(crate) fn empty_for(&self, locale: C::Locale) -> Self {
		Self {
			locale,
			values: HashMap::new(),
			limited: HashMap::new(),
			view_states: BTreeMap::new(),
			full_demand: BTreeSet::new(),
			view_demand: BTreeSet::new(),
			states: BTreeMap::new(),
			leaves: self.leaves.clone(),
			scopes: self.scopes.clone(),
			scope_indices: self.scope_indices.clone(),
			revision: 0,
			progress_version: crate::progress::StoreVersion::default(),
		}
	}

	/// Selected locale, including while its modules are still loading.
	pub fn locale(&self) -> C::Locale {
		self.locale
	}

	/// Borrow a checked child without acquiring its full resource.
	#[doc(hidden)]
	pub fn limited<S: FluentScope<Catalog = C>>(&self) -> Option<&S::Limited> {
		self.limited.get(&TypeId::of::<S>())?.value.downcast_ref()
	}

	/// Borrow a complete scope without requesting or loading it.
	///
	/// # Errors
	/// Reports the first unavailable required leaf and its latest loading state.
	pub fn get<S: FluentScope<Catalog = C>>(&self) -> Result<&S, ModuleError> {
		if let Some(value) = self
			.values
			.get(&TypeId::of::<S>())
			.and_then(|value| value.value.downcast_ref())
		{
			return Ok(value);
		}

		let path = S::module_paths()
			.iter()
			.copied()
			.find(|path| {
				self.leaves
					.get(path)
					.is_none_or(|id| !self.values.contains_key(id))
			})
			.unwrap_or_else(|| S::module_paths().first().copied().unwrap_or(""));
		Err(ModuleError {
			locale: self.locale.as_ref().into(),
			path,
			status: self
				.states
				.get(path)
				.cloned()
				.unwrap_or(ModuleStatus::Unloaded),
		})
	}

	/// Latest attempts for a full scope or its checked messages (`View<S>`).
	pub fn status<S: crate::Observation<C>>(&self) -> ModuleStatus {
		let mut result = ModuleStatus::Ready;

		for path in S::paths() {
			match self.attempt(path, S::VIEW).status {
				failed @ ModuleStatus::Failed(_) => return failed.clone(),
				ModuleStatus::Unloaded => return ModuleStatus::Unloaded,
				ModuleStatus::Loading => result = ModuleStatus::Loading,
				ModuleStatus::Ready => {}
			}
		}

		result
	}

	/// Inspect the selected side's entire schema, including unrequested leaves.
	pub fn progress<S: crate::Observation<C>>(&self) -> crate::LoadingProgress<C::Locale> {
		crate::progress::inspect::<C, S>(Some(self), self.locale)
	}

	/// Inspect sorted module statuses and usable snapshots only when requested.
	pub fn diagnostics<S: crate::Observation<C>>(&self) -> Vec<crate::ModuleDiagnostic> {
		crate::progress::inspect_modules::<C, S>(Some(self))
	}

	pub(crate) fn set_view_status(&mut self, path: &'static str, status: ModuleStatus) {
		if self.view_states.get(path) != Some(&status) {
			self.revision += 1;
		}
		self.progress_version
			.record(&mut self.view_states, path, status);
	}

	pub(crate) fn set_progress_demand(
		&mut self,
		full: BTreeSet<&'static str>,
		view: BTreeSet<&'static str>,
	) {
		if self.full_demand != full || self.view_demand != view {
			self.full_demand = full;
			self.view_demand = view;
			self.revision += 1;
			self.progress_version.changed();
		}
	}

	pub(crate) fn set_status(&mut self, path: &'static str, status: ModuleStatus) {
		if self.states.get(path) != Some(&status) {
			self.revision += 1;
		}
		self.progress_version.record(&mut self.states, path, status);
	}

	pub(crate) fn insert_leaf(&mut self, path: &'static str, value: SharedScope) {
		if self.progress_version.enabled() && !self.values.contains_key(&self.leaves[path]) {
			self.progress_version.changed();
		}

		self.revision += 1;
		self.values.insert(
			self.leaves[path],
			ReadyScope {
				value,
				signature: vec![(path, self.revision)],
				revision: self.revision,
			},
		);
		self.set_status(path, ModuleStatus::Ready);
	}

	pub(crate) fn signature(&self, paths: &[&'static str]) -> Option<Vec<(&'static str, u64)>> {
		paths
			.iter()
			.map(|path| {
				self.values
					.get(self.leaves.get(path)?)
					.map(|value| (*path, value.revision))
			})
			.collect()
	}
}

type Failures = Vec<(&'static str, crate::ModuleFailure)>;

type ConfigureLocale<L> = fn(&mut World, L, Option<L>, BTreeMap<String, Failures>);

type PublishSelected<L> = fn(&mut World, L, Option<&SharedScope>, Failures);

/// Type-erased registration for one root, group or leaf resource.
/// Provider integrations construct these with `new`; applications use typed resources.
#[cfg_attr(
	feature = "bevy-0-20",
	allow(
		deprecated,
		reason = "Private readiness hooks use the narrow resource view retained by Bevy 0.20."
	)
)]
pub struct ScopeRegistration<C: FluentCatalog> {
	pub(crate) configure_locale: ConfigureLocale<C::Locale>,
	pub(crate) publish_selected: PublishSelected<C::Locale>,
	pub(crate) publish_locale: fn(&mut World, C::Locale, Option<&SharedScope>),
	pub(crate) id: TypeId,
	/// Immediate schema parent; missing metadata falls back to the catalog root.
	pub(crate) parent: Option<TypeId>,
	pub(crate) progress: fn() -> crate::progress::Subscription<C>,
	#[cfg(any(feature = "bevy-0-16", feature = "bevy-0-17"))]
	pub(crate) parameter: TypeId,
	pub(crate) paths: &'static [&'static str],
	pub(crate) assemble: fn(&ModuleStore<C>) -> Option<SharedScope>,
	pub(crate) assemble_limited: fn(&ModuleStore<C>) -> Option<SharedScope>,
	pub(crate) limit: fn(&SharedScope) -> SharedScope,
	pub(crate) publish: fn(&SharedScope, &mut World),
	pub(crate) remove: fn(&mut World),
	pub(crate) exists: fn(&World) -> bool,
	/// Registers precisely the scope-resource reads used by readiness probes.
	pub(crate) ready_access: fn(&mut FilteredResourcesBuilder),
	/// Checks presence through the same access-checked resource view.
	pub(crate) ready_exists: fn(&FilteredResources) -> bool,
	/// Enables the shared binding dispatcher for this scope and loading mode.
	pub(crate) bindings: fn(&mut App, bool),
	/// Acquires an independent automatic lifetime token for this scope.
	pub(crate) consumer: fn(&mut World) -> Arc<crate::demand::Consumer>,
}

impl<C: FluentCatalog> ScopeRegistration<C> {
	/// Register one scope's assembly, resources and deferred text bindings.
	pub fn new<S: FluentScope<Catalog = C>>() -> Self {
		Self {
			configure_locale: crate::state::LocaleSnapshots::<S>::configure,
			publish_selected: crate::state::LocaleSnapshots::<S>::publish_selected,
			publish_locale: crate::state::LocaleSnapshots::<S>::publish,
			id: TypeId::of::<S>(),
			parent: None,
			progress: crate::progress::Subscription::new::<S>,
			#[cfg(any(feature = "bevy-0-16", feature = "bevy-0-17"))]
			parameter: TypeId::of::<Res<'static, S>>(),
			paths: S::module_paths(),
			assemble: |store| S::assemble(store).map(|scope| Arc::new(scope) as SharedScope),
			assemble_limited: |store| {
				S::assemble_limited(store).map(|scope| Arc::new(scope) as SharedScope)
			},
			limit: |scope| Arc::new(scope.downcast_ref::<S>().expect("registered scope").limit()),
			publish: |scope, world| {
				world.insert_resource(
					scope
						.downcast_ref::<S>()
						.expect("provider scope type")
						.clone(),
				);
			},
			remove: |world| {
				world.remove_resource::<S>();
			},
			exists: |world| world.contains_resource::<S>(),
			ready_access: |builder| {
				builder.add_read::<S>();
			},
			ready_exists: |resources| resources.get::<S>().is_ok(),
			bindings: bindings::register::<S>,
			consumer: crate::demand::acquire::<S>,
		}
	}

	/// Declare a scope's immediate parent for recursive progress observation.
	///
	/// Generated providers emit this automatically. Handwritten descriptors without
	/// a parent are treated as direct children of the catalog root.
	#[must_use = "use the returned scope registration to retain this parent"]
	pub fn with_parent<P: FluentScope<Catalog = C>>(mut self) -> Self {
		self.parent = Some(TypeId::of::<P>());
		self
	}
}
