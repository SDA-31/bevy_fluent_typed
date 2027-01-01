//! Selected locale and scope demand, independent of physical asset handles.

use crate::assets::ModuleAsset;

use crate::bevy::prelude::Handle;
use crate::bevy::{ecs as bevy_ecs, prelude::Resource, tasks::Task};
use crate::leases::LeaseRequests;
use crate::{
	FluentCatalog, FluentScope, Lazy, LoadingMode, Manual, ModuleLease, ModuleStatus, ModuleStore,
};
use std::{
	any::TypeId,
	collections::{BTreeMap, BTreeSet, HashMap},
	marker::PhantomData,
	sync::Arc,
};

type RetryRequests = crate::progress::ObservedSet;

/// One leaf's acquisition state for a specific locale.
/// Byte tasks and asset handles use the same pending accounting; finish_request clears
/// that flag and decrements the controller count only once.
pub(crate) struct RequestedModule<C: FluentCatalog> {
	pub(crate) locale: C::Locale,
	/// A sibling's failure or a later mode change cannot revoke this attempt's notice.
	pub(crate) notify_rejection: bool,
	/// Owned byte-source task; dropping the entry makes its result unreachable.
	pub(crate) task: Option<Task<crate::bytes::Attempt<crate::catalog::Acceptance>>>,
	pub(crate) cursor: usize,
	pub(crate) failures: Arc<[crate::LoaderFailure]>,
	pub(crate) full_result: Option<crate::catalog::Candidate>,
	pub(crate) checked_result: Option<crate::catalog::Candidate>,
	pub(crate) checked_failures: Arc<[crate::LoaderFailure]>,

	pub(crate) handle: Option<Handle<ModuleAsset<C>>>,

	/// Newest accepted loader-entry revision, independent of I/O completion order.
	pub(crate) accepted: Option<u64>,

	/// Identity of this staged file attempt, checked before accepting its asset.
	pub(crate) preparation_request: Option<u64>,

	/// Handle in the private typed namespace, isolated from published file assets.
	pub(crate) preparation_handle: Option<Handle<crate::assets::PreparedModuleAsset<C>>>,

	pub(crate) preparation_attempt: Option<Arc<crate::assets::AssetAttempt>>,

	/// The preparation guard finished without a loader. Give Bevy's next event
	/// drain priority over the metadata-mismatch fallback.
	pub(crate) awaiting_failure_event: bool,
	/// Tracks our request before AssetServer's detached task changes load state.
	pub(crate) pending: bool,
}

impl<C: FluentCatalog> RequestedModule<C> {
	pub(crate) fn new(locale: C::Locale) -> Self {
		Self {
			locale,
			notify_rejection: true,
			task: None,
			cursor: 0,
			failures: Arc::default(),
			full_result: None,
			checked_result: None,
			checked_failures: Arc::default(),

			handle: None,

			accepted: None,

			preparation_request: None,

			preparation_handle: None,

			preparation_attempt: None,

			awaiting_failure_event: false,
			pending: false,
		}
	}
}

/// Select the active language and control which catalog scopes stay loaded.
///
/// Use `ResMut<Localization<texts::Translations>>` to select a language
/// in a Bevy system. For a single translation, read the corresponding
/// scope directly, for example `Res<texts::presentation::Hud>`.
///
/// # Language changes
///
/// - Call [`Self::set_locale`] once when the player selects a language.
///   The switch happens automatically once the required modules are ready.
/// - To control the timing, call [`Self::prepare_locale`], then check
///   [`Self::preparation_status`] in `Update`. Confirm with
///   [`Self::commit_locale`] when the result is [`crate::PreparationStatus::Ready`].
/// - [`Self::locale`] returns the active language. [`Self::prepared_locale`]
///   returns the target. See [`Self::for_locale`] for independent readers.
///
/// # Loading modes
///
/// Use the same mode as [`crate::LocalizationPlugin`]. The default [`Lazy`]
/// tracks attached bindings on every backend and native resource readers
/// on Bevy 0.18–0.20. Earlier backends use registration helpers for direct
/// required parameters. With no consumers, pins or leases, Lazy loads nothing.
///
/// [`crate::Full`] requests all modules. In [`Manual`], the application owns
/// requests. Both Lazy and Manual support explicit pins and independent
/// [`ModuleLease`] values. See [`crate::LocalizationSystems`] for update order.
#[derive(Resource)]
pub struct Localization<C: FluentCatalog, M: LoadingMode = Lazy> {
	pub(crate) rules: crate::commands::ScopeRules<C::Locale>,
	pub(crate) fixed: Vec<super::locales::LocaleSlot<C>>,
	pub(crate) fixed_dirty: bool,
	/// Ready-data publication can change when a fixed owner appears or disappears.
	pub(crate) views_changed: bool,
	pub(crate) store: ModuleStore<C>,
	/// Explicit scope pins; independent of leases and automatically discovered consumers.
	pub(crate) requested: HashMap<TypeId, &'static [&'static str]>,
	pub(crate) entries: BTreeMap<&'static str, RequestedModule<C>>,
	pub(crate) retry: RetryRequests,
	/// Store revision last published as each native scope resource.
	pub(crate) published: HashMap<TypeId, u64>,
	pub(crate) leases: LeaseRequests,
	/// Union of explicit pins, leases and automatically retained leaves.
	pub(crate) desired: Arc<BTreeSet<&'static str>>,
	pub(super) automatic: Arc<BTreeSet<&'static str>>,
	pub(crate) bindings: Vec<super::BindingOwner<C::Locale>>,
	pub(crate) applied: crate::commands::ScopeRules<C::Locale>,
	pub(crate) projected: Option<ModuleStore<C>>,
	pub(crate) reserves: HashMap<&'static str, C::Locale>,
	pub(crate) following_resources: BTreeSet<&'static str>,
	/// Last applied revision of the World-owned consumer demand registry.
	pub(crate) automatic_revision: u64,
	/// Store revision last processed by resource synchronization.
	pub(crate) synchronized: u64,
	pub(crate) requests_changed: bool,
	/// Number of outstanding acquisition entries, not the number of requested leaves.
	pub(crate) pending: usize,
	marker: PhantomData<fn() -> M>,
	/// Private target-locale controller; active resources stay available until commit.
	pub(crate) preparation: Option<Box<Self>>,
	/// This controller stages candidates instead of publishing them directly.
	pub(crate) staged: bool,
	/// On a staged controller, publication has been scheduled manually or automatically.
	pub(crate) commit_requested: bool,
	/// Automatically commit the current target once all desired leaves are ready.
	pub(crate) switch_when_ready: bool,

	/// Target file paths still waiting for old active handles to retire.
	pub(crate) handoff_pending: BTreeSet<&'static str>,
}

impl<C: FluentCatalog, M: LoadingMode> Default for Localization<C, M> {
	fn default() -> Self {
		Self::new(C::default_locale())
	}
}

impl<C: FluentCatalog, M: LoadingMode> Localization<C, M> {
	/// Initialize an empty controller with a selected compiled locale.
	/// No manifest is read and no Fluent resource is constructed here.
	///
	/// # Panics
	/// Panics if the locale is not declared by the provider.
	pub fn new(locale: C::Locale) -> Self {
		let mut state = Self::empty(locale);
		state.fixed = C::locales()
			.iter()
			.copied()
			.map(|selected| {
				let data = (selected != locale)
					.then(|| super::locales::LocaleData::empty(state.store.empty_for(selected)));
				super::locales::LocaleSlot::new(selected, data)
			})
			.collect();
		state.ensure_locale(locale);
		state
	}

	pub(crate) fn empty(locale: C::Locale) -> Self {
		assert!(
			C::accepts_locale(locale),
			"locale must belong to the provider"
		);
		let mut requested = HashMap::new();

		if M::FULL {
			requested.insert(TypeId::of::<C>(), C::module_paths());
		}

		let desired = requested
			.values()
			.flat_map(|paths| paths.iter().copied())
			.collect();

		Self {
			rules: crate::commands::ScopeRules::default(),
			fixed: Vec::new(),
			fixed_dirty: true,
			views_changed: true,
			store: ModuleStore::new(locale),
			requested,
			entries: BTreeMap::new(),
			retry: RetryRequests::new(),
			published: HashMap::new(),
			leases: LeaseRequests::default(),
			desired: Arc::new(desired),
			automatic: Arc::default(),
			bindings: Vec::new(),
			applied: Default::default(),
			projected: None,
			reserves: HashMap::new(),
			following_resources: BTreeSet::new(),
			automatic_revision: u64::MAX,
			synchronized: u64::MAX,
			requests_changed: true,
			pending: 0,
			marker: PhantomData,
			preparation: None,
			staged: false,
			commit_requested: false,
			switch_when_ready: false,

			handoff_pending: BTreeSet::new(),
		}
	}

	/// Active language, retained until a requested locale is ready and published.
	pub fn locale(&self) -> C::Locale {
		self.store.locale
	}

	/// Prepare a locale and automatically publish it when all desired scopes are ready.
	/// Existing resources and text remain on the active locale while preparation runs.
	///
	/// Selecting the active locale cancels a pending switch. The latest target wins.
	/// Repeating a failed target retries it without adding a per-frame retry loop.
	/// Selecting the active locale retries failed desired active leaves, without
	/// pinning scopes or reloading ready leaves. Target failures preserve active
	/// resources and report the target locale through `CatalogUpdate::Rejected`.
	///
	/// Before the first app update, selection chooses only the initial language.
	/// Use [`Self::prepared_locale`] and [`Self::preparation_status`] to inspect
	/// an in-flight switch. Automatic switching skips [`crate::PreparationStatus::Ready`].
	///
	/// # Panics
	/// Panics if the locale is not declared by the provider.
	pub fn set_locale(&mut self, locale: C::Locale) {
		assert!(
			C::accepts_locale(locale),
			"locale must belong to the provider"
		);

		if self.locale() == locale {
			self.cancel_preparation();

			for &path in self.desired.iter() {
				if matches!(self.store.states.get(path), Some(ModuleStatus::Failed(_)))
					|| matches!(
						self.store.view_states.get(path),
						Some(ModuleStatus::Failed(_))
					) {
					self.retry.insert(path);
				}
			}

			return;
		}

		// Before the first publication/acquisition, choose only the initial target.
		// A missing root is insufficient: existing leaf snapshots must stay usable.
		if self.synchronized == u64::MAX
			&& self.store.values.is_empty()
			&& self.published.is_empty()
			&& self.entries.is_empty()
		{
			self.cancel_preparation();
			if let Some(data) = self.take_locale(locale) {
				let previous = super::locales::LocaleData::take(self);
				self.retain_locale(previous);
				data.install(self);
			}
			self.store.locale = locale;
			self.requests_changed = true;
			return;
		}

		self.request_locale(locale, true);
	}

	/// Borrow the root when every selected-language module is ready.
	pub fn catalog(&self) -> Option<&C> {
		self.selected_store().get::<C>().ok()
	}

	/// Navigate known groups and access ready leaves without starting I/O.
	pub fn modules(&self) -> C::Modules<'_> {
		C::view(self.selected_store())
	}

	/// Inspect the latest loading attempt across a scope's required leaves.
	pub fn status<S: crate::Observation<C>>(&self) -> ModuleStatus {
		self.selected_store().status::<S>()
	}

	/// Inspect a scope's active-locale attempts without requesting or loading it.
	/// Includes unrequested schema leaves. Native root `LocalizationProgress`
	/// snapshots instead count the current demand union; group and leaf views count
	/// their fixed schema.
	pub fn progress<S: crate::Observation<C>>(&self) -> crate::LoadingProgress<C::Locale> {
		self.selected_store().progress::<S>()
	}

	/// Inspect a scope in the current preparation without publishing target data.
	/// Returns `None` without preparation. Preparing the active locale mirrors
	/// active attempts; use `preparation_status` to decide whether commit is ready.
	pub fn preparation_progress<S: crate::Observation<C>>(
		&self,
	) -> Option<crate::LoadingProgress<C::Locale>> {
		self.preparation.as_deref().map(|target| {
			if target.locale() == self.locale() {
				self.selected_store().progress::<S>()
			} else {
				target.store.progress::<S>()
			}
		})
	}

	/// Inspect active-locale module details without requesting or retaining a scope.
	/// Collects its result only when called.
	pub fn diagnostics<S: crate::Observation<C>>(&self) -> Vec<crate::ModuleDiagnostic> {
		self.selected_store().diagnostics::<S>()
	}

	/// Inspect target module details without publishing target data.
	/// Returns `None` when no preparation exists.
	pub fn preparation_diagnostics<S: crate::Observation<C>>(
		&self,
	) -> Option<Vec<crate::ModuleDiagnostic>> {
		self.preparation.as_deref().map(|target| {
			if target.locale() == self.locale() {
				self.selected_store().diagnostics::<S>()
			} else {
				target.store.diagnostics::<S>()
			}
		})
	}

	pub(crate) fn primary(&self, id: TypeId) -> Option<C::Locale> {
		self.ancestors(id).find_map(|id| self.rules.primary(id))
	}

	pub(crate) fn fallback(&self, id: TypeId) -> Option<C::Locale> {
		self.ancestors(id)
			.find_map(|id| self.rules.fallback(id))
			.flatten()
	}

	pub(crate) fn ancestors(&self, id: TypeId) -> impl Iterator<Item = TypeId> + '_ {
		std::iter::successors(Some(id), |id| {
			let registration = &self.store.scopes[*self.store.scope_indices.get(id)?];
			registration
				.parent
				.or_else(|| (*id != TypeId::of::<C>()).then(TypeId::of::<C>))
		})
		.take(self.store.scopes.len() + 1)
	}

	pub(crate) fn desired(&self) -> Arc<BTreeSet<&'static str>> {
		self.desired.clone()
	}

	pub(crate) fn has_dropped_leases(&self) -> bool {
		self.leases.has_releases()
	}

	pub(crate) fn release_dropped_leases(&mut self) {
		if self.leases.release_dropped() {
			self.requests_changed = true;
			self.rebuild_desired();
		}
	}

	pub(crate) fn set_automatic(&mut self, paths: Arc<BTreeSet<&'static str>>, revision: u64) {
		self.automatic_revision = revision;

		if self.automatic == paths {
			return;
		}

		self.automatic = paths;
		self.requests_changed = true;
		self.rebuild_desired();
	}

	fn rebuild_desired(&mut self) {
		self.desired = Arc::new(
			self.requested
				.values()
				.copied()
				.chain(self.leases.paths())
				.flat_map(|paths| paths.iter().copied())
				.chain(self.automatic.iter().copied())
				.collect(),
		);
	}
}

impl<C: FluentCatalog, M: LoadingMode> Localization<C, M> {
	fn hold_explicit<S: FluentScope<Catalog = C>>(&mut self) -> ModuleLease<S> {
		let lease = self.leases.hold::<S>();

		self.requests_changed = true;
		Arc::make_mut(&mut self.desired).extend(S::module_paths().iter().copied());
		self.synchronize_preparation_requests();

		lease
	}

	fn load_explicit<S: FluentScope<Catalog = C>>(&mut self) {
		if self
			.requested
			.insert(TypeId::of::<S>(), S::module_paths())
			.is_none()
		{
			self.requests_changed = true;
			Arc::make_mut(&mut self.desired).extend(S::module_paths().iter().copied());
		}

		self.synchronize_preparation_requests();

		for &path in S::module_paths() {
			let pin = self.store.leaves.get(path).and_then(|id| self.primary(*id));
			let failed = |store: &ModuleStore<C>| {
				matches!(store.states.get(path), Some(ModuleStatus::Failed(_)))
					|| matches!(store.view_states.get(path), Some(ModuleStatus::Failed(_)))
			};

			if pin.is_none_or(|locale| locale == self.locale()) && failed(&self.store) {
				self.retry.insert(path);
			}

			if let Some(target) = self.preparation.as_mut()
				&& pin.is_none_or(|locale| locale == target.locale())
				&& failed(&target.store)
			{
				target.retry.insert(path);
			}

			if let Some(locale) = pin
				&& let Some(data) = self
					.fixed
					.iter_mut()
					.find(|slot| slot.locale == locale)
					.and_then(|slot| slot.data.as_mut())
				&& failed(&data.store)
			{
				data.retry.insert(path);
			}
		}
	}

	/// Release this explicit request. Independent leases and overlapping requests remain active.
	/// The plugin releases unneeded resources and strong handles at synchronization.
	fn unload_explicit<S: FluentScope<Catalog = C>>(&mut self) {
		if self.requested.remove(&TypeId::of::<S>()).is_some() {
			self.requests_changed = true;
			self.rebuild_desired();
		}

		self.synchronize_preparation_requests();
	}
}

macro_rules! explicit_requests {
	($($mode:ty),+) => {
		$(impl<C: FluentCatalog> Localization<C, $mode> {
			/// Retain an independent scope request until its token drops.
			/// Manual pins, other leases and automatic consumers remain independent.
			/// Acquiring a lease does not retry failures; use `load` or `ReloadCatalogs`.
			pub fn hold<S: FluentScope<Catalog = C>>(&mut self) -> ModuleLease<S> {
				self.hold_explicit::<S>()
			}

			/// Keep a scope loaded independently of automatic consumers until `unload`.
			/// Repeated calls are idempotent: one `unload` removes the manual pin.
			/// Repeating a failed request retries active and prepared leaves.
			pub fn load<S: FluentScope<Catalog = C>>(&mut self) {
				self.load_explicit::<S>();
			}

			/// Remove only the manual pin; automatic and overlapping owners stay active.
			/// Unneeded resources and handles release at the next synchronization.
			pub fn unload<S: FluentScope<Catalog = C>>(&mut self) {
				self.unload_explicit::<S>();
			}
		})+
	};
}

explicit_requests!(Lazy, Manual);
