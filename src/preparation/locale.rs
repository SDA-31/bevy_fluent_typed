//! Private locale staging for automatic switching and manual publication control.

use crate::bevy::prelude::{AssetServer, Handle};
use crate::bevy::prelude::{Mut, World};
use crate::state::Acquisition;
use crate::{FluentCatalog, LoadingMode, Localization, ModuleError, ModuleStatus};
use std::fmt;

use std::sync::atomic::{AtomicU64, Ordering};

/// Current phase of a language change. Read it with [`Localization::preparation_status`].
///
/// [`Localization::set_locale`] switches automatically and skips [`Self::Ready`].
/// After [`Localization::prepare_locale`], the status becomes [`Self::Ready`]
/// when the requested modules are ready. Call [`Localization::commit_locale`]
/// to confirm. Several phases can pass between observations.
/// The active language stays available while the target loads.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum PreparationStatus {
	/// No locale preparation exists.
	Idle,
	/// Some currently requested target leaves are pending or scheduled for retry.
	Preparing,
	/// Manual preparation is ready for the application to call `commit_locale`.
	Ready,
	/// Publication is scheduled. Further demand or a reload may delay it.
	CommitPending,
	/// A requested target leaf failed its latest attempt.
	Failed(ModuleError),
}

/// A locale commit could not be scheduled.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum CommitLocaleError {
	/// Call `prepare_locale` before committing.
	NotPrepared,
	/// The target still has pending leaves, retries or file-handle retirement.
	Pending,
	/// An automatic switch or a prior successful confirmation already scheduled publication.
	AlreadyScheduled,
	/// A target leaf failed validation or acquisition.
	Failed(ModuleError),
}

impl fmt::Display for CommitLocaleError {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Self::NotPrepared => formatter.write_str("no locale is being prepared"),
			Self::Pending => formatter.write_str("locale preparation is still pending"),
			Self::AlreadyScheduled => {
				formatter.write_str("locale publication is already scheduled")
			}
			Self::Failed(_) => formatter.write_str("locale preparation failed"),
		}
	}
}

impl std::error::Error for CommitLocaleError {
	fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
		match self {
			Self::Failed(error) => Some(error),
			Self::NotPrepared | Self::Pending | Self::AlreadyScheduled => None,
		}
	}
}

impl<C: FluentCatalog, M: LoadingMode> Localization<C, M> {
	/// Prepare requested scopes in another locale without replacing active resources.
	/// Repeating the target is idempotent and retries failed leaves. A different target
	/// replaces the previous preparation. Preparing the active locale performs no I/O.
	/// This advanced call takes over manual publication control, even for a target
	/// already requested by `set_locale`; automatic switching stops until requested again.
	/// Preparation follows the current consumers and manual pins in Lazy, manual
	/// requests in Manual, or all modules in Full. Inspect failures through
	/// `preparation_status`. Unconfirmed manual attempts are silent. Once confirmed,
	/// new attempts each report a failure through `CatalogUpdate::Rejected`.
	/// Successful leaves replace active resources on commit. Ready target scopes are already
	/// readable through `for_locale` and usable by independent fixed-language consumers.
	/// Active resources remain available throughout.
	///
	/// # Panics
	/// Panics if the locale is not declared by the provider.
	pub fn prepare_locale(&mut self, locale: C::Locale) {
		assert!(
			C::accepts_locale(locale),
			"locale must belong to the provider"
		);

		self.request_locale(locale, false);
	}

	pub(crate) fn request_locale(&mut self, locale: C::Locale, automatic: bool) {
		if let Some(preparation) = self.preparation.as_mut()
			&& preparation.locale() == locale
		{
			// Taking over an automatic selection requires fresh manual confirmation.
			// Repeating either mode preserves an already scheduled publication.
			if preparation.switch_when_ready && !automatic {
				preparation.commit_requested = false;
			}

			preparation.switch_when_ready = automatic;

			for &path in self.desired.iter() {
				if matches!(
					preparation.store.states.get(path),
					Some(ModuleStatus::Failed(_))
				) {
					preparation.retry.insert(path);
				}
			}

			self.update_publication();
			return;
		}

		self.cancel_preparation();
		let data = self.take_locale(locale);
		let mut preparation = Self::empty(locale);

		if let Some(data) = data {
			data.install(&mut preparation);
		}

		preparation.staged = true;
		preparation.requests_changed = true;
		preparation.requested = self.requested.clone();
		preparation.desired = self.desired();
		preparation.switch_when_ready = automatic;
		self.preparation = Some(Box::new(preparation));
		self.update_publication();
	}

	/// Target locale, including while it is still being prepared.
	pub fn prepared_locale(&self) -> Option<C::Locale> {
		self.preparation
			.as_ref()
			.map(|preparation| preparation.locale())
	}

	/// Inspect the pending language change without waiting for I/O.
	///
	/// Call [`prepare_locale()`](Self::prepare_locale) once when the user selects a language.
	/// On each subsequent `Update`, check both the status and your own readiness.
	/// This helper confirms once the menu has closed and the language is ready.
	///
	/// ```
	/// use bevy_fluent_typed::{CommitLocaleError, FluentCatalog};
	/// use bevy_fluent_typed::{Localization, PreparationStatus};
	///
	/// fn confirm_when_closed<C: FluentCatalog>(
	///     state: &mut Localization<C>,
	///     closed: bool,
	/// ) -> Result<(), CommitLocaleError> {
	///     match state.preparation_status() {
	///         PreparationStatus::Ready if closed => state.commit_locale(),
	///         PreparationStatus::Failed(error) => {
	///             Err(CommitLocaleError::Failed(error))
	///         }
	///         _ => Ok(()),
	///     }
	/// }
	/// ```
	///
	/// Stop calling the helper on failure and offer a retry. With no requested modules,
	/// preparation can finish immediately. A successful confirmation schedules
	/// publication. Both publication and cancellation return to
	/// [`PreparationStatus::Idle`], so check [`Self::locale`] for the outcome.
	///
	/// For an automatic switch use [`Self::set_locale`] alone. It skips
	/// [`PreparationStatus::Ready`]. To observe progress through a Bevy
	/// resource, install [`crate::LocalizationProgressPlugin`].
	pub fn preparation_status(&self) -> PreparationStatus {
		let Some(preparation) = self.preparation.as_ref() else {
			return PreparationStatus::Idle;
		};

		match self.target_ready(preparation) {
			Err(error) => PreparationStatus::Failed(error),
			Ok(_) if preparation.commit_requested => PreparationStatus::CommitPending,
			Ok(true) if preparation.switch_when_ready => PreparationStatus::CommitPending,
			Ok(true) => PreparationStatus::Ready,
			Ok(false) => PreparationStatus::Preparing,
		}
	}

	// Only following demand participates. Fixed readers can share the physical
	// store while retaining independent pending or failed modules.
	fn target_ready(&self, preparation: &Self) -> Result<bool, ModuleError> {
		if preparation.locale() == self.locale() {
			return Ok(true);
		}

		let mut pending = preparation
			.entries
			.iter()
			.any(|(path, entry)| self.desired.contains(path) && entry.pending)
			|| preparation
				.retry
				.iter()
				.any(|path| self.desired.contains(path));

		{
			pending |= preparation
				.handoff_pending
				.iter()
				.any(|path| self.desired.contains(path));
		}

		for &path in self.desired.iter() {
			let only_view = preparation.store.view_demand.contains(path)
				&& !preparation.store.full_demand.contains(path);
			let (states, values) = if only_view {
				(&preparation.store.view_states, &preparation.store.limited)
			} else {
				(&preparation.store.states, &preparation.store.values)
			};
			match states.get(path) {
				Some(ModuleStatus::Failed(error)) if !preparation.retry.contains(path) => {
					return Err(ModuleError {
						locale: preparation.locale().as_ref().into(),
						path,
						status: ModuleStatus::Failed(error.clone()),
					});
				}
				Some(ModuleStatus::Ready)
					if preparation
						.store
						.leaves
						.get(path)
						.is_some_and(|id| values.contains_key(id)) => {}
				_ => pending = true,
			}
		}

		Ok(!pending)
	}

	/// Latch the first automatic readiness even when it occurs in PostUpdate,
	/// between publication boundaries, or while removing a pending consumer.
	pub(crate) fn update_publication(&mut self) {
		let Some(target) = self.preparation.as_deref() else {
			return;
		};

		if !target.commit_requested && !target.switch_when_ready {
			return;
		}

		// An already queued retry can hide a failed attempt from the current
		// readiness snapshot. The original confirmation still expires on failure.
		let scheduled = if target.commit_requested {
			!self
				.desired
				.iter()
				.any(|path| matches!(target.store.states.get(path), Some(ModuleStatus::Failed(_))))
		} else {
			matches!(self.target_ready(target), Ok(true))
		};

		self.preparation
			.as_mut()
			.expect("current target")
			.commit_requested = scheduled;
	}

	fn can_publish(&self) -> bool {
		self.preparation.as_deref().is_some_and(|target| {
			target.commit_requested && matches!(self.target_ready(target), Ok(true))
		})
	}

	/// Confirm a ready manual selection. Active catalogs and `locale()` stay
	/// unchanged until the first PreUpdate Publish boundary with all required
	/// modules ready. Demand changes and reloads preserve that confirmation.
	/// A failed required module revokes it. Retry and confirm again after recovery.
	///
	/// # Errors
	/// Returns `NotPrepared`, `Pending`, `Failed` or `AlreadyScheduled` for
	/// the matching phase. An early or repeated call never changes the selection.
	pub fn commit_locale(&mut self) -> Result<(), CommitLocaleError> {
		match self.preparation_status() {
			PreparationStatus::Idle => Err(CommitLocaleError::NotPrepared),
			PreparationStatus::Preparing => Err(CommitLocaleError::Pending),
			PreparationStatus::Failed(error) => Err(CommitLocaleError::Failed(error)),
			PreparationStatus::CommitPending => Err(CommitLocaleError::AlreadyScheduled),
			PreparationStatus::Ready => {
				self.preparation
					.as_mut()
					.expect("ready target")
					.commit_requested = true;
				Ok(())
			}
		}
	}

	/// Cancel manual preparation or pending automatic switching; keep the active locale.
	/// Cancel queued publication and release target snapshots and tasks/handles that
	/// no independent fixed-language owner still needs. Fixed pins, leases and bindings
	/// retain their own demand and snapshots. External acquisition may continue, but
	/// its completion cannot replace the active language.
	pub fn cancel_preparation(&mut self) {
		if let Some(mut target) = self.preparation.take()
			&& target.locale() != self.locale()
		{
			self.retain_locale(crate::state::LocaleData::take(&mut target));
		}
	}

	pub(crate) fn synchronize_preparation_requests(&mut self) {
		let fixed = self
			.prepared_locale()
			.and_then(|locale| self.fixed.iter().find(|slot| slot.locale == locale))
			.map(|slot| slot.fixed.clone());
		let Some(preparation) = self.preparation.as_mut() else {
			return;
		};

		if preparation.desired == self.desired {
			return;
		}

		preparation.requested.clone_from(&self.requested);
		preparation.desired = self.desired.clone();
		preparation.requests_changed = true;
		let mut state = Acquisition::controller(preparation);

		if let Some(fixed) = fixed.filter(|fixed| !fixed.is_empty()) {
			state.desired =
				std::sync::Arc::new(state.desired.iter().chain(fixed.iter()).copied().collect());
		}

		crate::loading::release_state(&mut state);
		self.update_publication();
	}
}

pub(crate) fn commit<C: FluentCatalog, M: LoadingMode>(world: &mut World) {
	if !world.resource::<Localization<C, M>>().can_publish() {
		return;
	}

	world.resource_scope(|world, mut localization: Mut<Localization<C, M>>| {
		if localization
			.prepared_locale()
			.is_some_and(|locale| locale != localization.locale())
			&& let Some(source) = world.get_resource::<crate::loading::CatalogSource<C>>()
			&& let Some(server) = world.get_resource::<AssetServer>()
			&& let Some(preparation) = localization.preparation.as_mut()
		{
			refresh_handoff(preparation, source, server);
		}

		if !localization.can_publish() {
			return;
		}

		let mut preparation = localization
			.preparation
			.take()
			.expect("validated preparation");

		if preparation.locale() == localization.locale() {
			return;
		}

		rebase_revisions(&mut preparation.store, localization.store.revision);

		activate_file_handles(world, &mut preparation);

		let previous = crate::state::LocaleData::take(&mut localization);
		localization.retain_locale(previous);
		localization.store = preparation.store;
		localization.entries = preparation.entries;
		localization.retry = preparation.retry;
		localization.pending = preparation.pending;
		localization.requests_changed = true;

		for &path in localization.desired.iter() {
			let target = if localization.store.view_demand.contains(path) {
				if localization.store.full_demand.contains(path) {
					crate::UpdateTarget::Both
				} else {
					crate::UpdateTarget::View
				}
			} else {
				crate::UpdateTarget::Module
			};
			let update = crate::CatalogUpdate::<C>::Loaded {
				target,
				failures: localization
					.entries
					.get(path)
					.map(|entry| entry.failures.clone())
					.unwrap_or_default(),
				locale: localization.locale(),
				path: path.into(),
			};
			crate::compatibility::write_update(world, update);
		}
	});

	// Keep the controller locale and native scope resources coherent even for
	// another PreUpdate system scheduled immediately after this exclusive step.
	crate::resources::synchronize::<C, M>(world);
}

/// Keep committed signatures distinct from every snapshot of the previous locale.
fn rebase_revisions<C: FluentCatalog>(store: &mut crate::ModuleStore<C>, active_revision: u64) {
	// Target leaf revisions start at zero. Rebase them above every active
	// revision so native resources and deferred binding signatures cannot alias.
	let offset = active_revision + 1;
	store.revision += offset;

	for value in store.values.values_mut().chain(store.limited.values_mut()) {
		value.revision += offset;

		for (_, revision) in &mut value.signature {
			*revision += offset;
		}
	}
}

/// Resume normal file watching without exposing abandoned preparation assets.
fn activate_file_handles<C: FluentCatalog, M: LoadingMode>(
	world: &World,
	preparation: &mut Localization<C, M>,
) {
	let Some(source) = world.get_resource::<crate::loading::CatalogSource<C>>() else {
		return;
	};
	let Some(server) = world.get_resource::<AssetServer>() else {
		return;
	};

	for (&path, entry) in &mut preparation.entries {
		if entry.preparation_handle.is_none() || entry.pending {
			continue;
		}

		let Ok(address) =
			source
				.base
				.address(&source.manifest, preparation.store.locale.as_ref(), path)
		else {
			continue;
		};

		entry.handle = Some(server.load(address));
		entry.notify_rejection = true;
		// Serialize explicit reloads behind this read while consumers keep the
		// committed snapshot. Prepared handles cannot update the active namespace.
		entry.pending = true;
		preparation.pending += 1;
		entry.preparation_handle = None;
		entry.preparation_request = None;
		entry.preparation_attempt = None;
	}
}

static NEXT_ASSET_REQUEST: AtomicU64 = AtomicU64::new(1);

pub(crate) fn next_asset_request() -> u64 {
	NEXT_ASSET_REQUEST.fetch_add(1, Ordering::Relaxed)
}

pub(crate) fn load_asset<C: FluentCatalog>(
	server: &AssetServer,
	address: crate::bevy::asset::AssetPath<'static>,
	request: u64,
	attempts: &crate::assets::PreparationAttempts<C>,
) -> (
	Handle<crate::assets::PreparedModuleAsset<C>>,
	std::sync::Arc<crate::assets::AssetAttempt>,
) {
	let attempt = attempts.register(request);
	let applied = std::sync::Arc::downgrade(&attempt);
	let settings = move |settings: &mut (u64, ())| {
		*settings = (request, ());

		if let Some(applied) = applied.upgrade() {
			applied.settings_applied.store(true, Ordering::Release);
		}
	};
	let guard = crate::assets::PreparationGuard(std::sync::Arc::downgrade(&attempt));
	let handle = crate::compatibility::load_with_settings(server, address, settings, guard);
	(handle, attempt)
}

pub(crate) fn refresh_handoff<C: FluentCatalog, M: LoadingMode>(
	preparation: &mut Localization<C, M>,
	source: &crate::loading::CatalogSource<C>,
	server: &AssetServer,
) {
	refresh_acquisition_handoff(&mut Acquisition::controller(preparation), source, server);
}

pub(crate) fn refresh_acquisition_handoff<C: FluentCatalog>(
	preparation: &mut Acquisition<'_, C>,
	source: &crate::loading::CatalogSource<C>,
	server: &AssetServer,
) {
	preparation.handoff_pending.clear();

	if source.manifest.embedded_modules().is_some() {
		return;
	}

	for &path in preparation.desired.iter() {
		// This locale may already have a valid normal handle owned by a fixed reader.
		if preparation
			.entries
			.get(path)
			.is_some_and(|entry| entry.handle.is_some())
		{
			continue;
		}

		let Ok(address) =
			source
				.base
				.address(&source.manifest, preparation.locale().as_ref(), path)
		else {
			continue;
		};

		// A canceled normal read can still own a path handle before loader entry.
		// Wait for its identity to retire before commit creates a normal handle;
		// otherwise server.load() reconnects that obsolete reader and result.
		if server
			.get_path_ids(address)
			.iter()
			.any(|id| id.type_id() == std::any::TypeId::of::<crate::assets::ModuleAsset<C>>())
		{
			preparation.handoff_pending.insert(path);
		}
	}

	if !preparation.handoff_pending.is_empty() {
		*preparation.requests_changed = true;
	}
}
