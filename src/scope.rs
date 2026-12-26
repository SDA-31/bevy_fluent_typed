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

	/// Latest attempt status across a scope's leaves; availability is queried with `get`.
	pub fn status<S: FluentScope<Catalog = C>>(&self) -> ModuleStatus {
		let mut result = ModuleStatus::Ready;

		for path in S::module_paths() {
			match self
				.states
				.get(path)
				.cloned()
				.unwrap_or(ModuleStatus::Unloaded)
			{
				failed @ ModuleStatus::Failed(_) => return failed,
				ModuleStatus::Unloaded => return ModuleStatus::Unloaded,
				ModuleStatus::Loading => result = ModuleStatus::Loading,
				ModuleStatus::Ready => {}
			}
		}

		result
	}

	/// Inspect a scope's unique leaves without requesting them or starting I/O.
	/// Unrequested paths are counted as unloaded, and last-good availability is
	/// separate from the latest attempt. This query deduplicates schema paths;
	/// native snapshots are available through `LocalizationProgress`.
	pub fn progress<S: FluentScope<Catalog = C>>(&self) -> crate::LoadingProgress<C::Locale> {
		let paths: BTreeSet<_> = S::module_paths().iter().copied().collect();
		crate::progress::inspect(self, paths.iter().copied())
	}

	/// Inspect sorted per-module statuses and usable snapshots without loading them.
	/// Available with `diagnostics`. The result and failure details are copied only
	/// when explicitly requested; native progress snapshots contain counters only.
	#[cfg(feature = "diagnostics")]
	pub fn diagnostics<S: FluentScope<Catalog = C>>(&self) -> Vec<crate::ModuleDiagnostic> {
		let paths: BTreeSet<_> = S::module_paths().iter().copied().collect();
		crate::progress::inspect_modules(self, paths.iter().copied())
	}

	pub(crate) fn set_status(&mut self, path: &'static str, status: ModuleStatus) {
		if self.progress_version.enabled() && self.states.get(path) != Some(&status) {
			self.progress_version.changed();
		}

		self.states.insert(path, status);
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
	pub(crate) publish_locale: fn(&mut World, C::Locale, Option<&SharedScope>),
	pub(crate) id: TypeId,
	/// Immediate schema parent; missing metadata falls back to the catalog root.
	pub(crate) parent: Option<TypeId>,
	pub(crate) progress: fn() -> crate::progress::Subscription<C>,
	#[cfg(any(feature = "bevy-0-16", feature = "bevy-0-17"))]
	pub(crate) parameter: TypeId,
	pub(crate) paths: &'static [&'static str],
	pub(crate) assemble: fn(&ModuleStore<C>) -> Option<SharedScope>,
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
			publish_locale: crate::state::LocaleSnapshots::<S>::publish,
			id: TypeId::of::<S>(),
			parent: None,
			progress: crate::progress::Subscription::new::<S>,
			#[cfg(any(feature = "bevy-0-16", feature = "bevy-0-17"))]
			parameter: TypeId::of::<Res<'static, S>>(),
			paths: S::module_paths(),
			assemble: |store| S::assemble(store).map(|scope| Arc::new(scope) as SharedScope),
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
