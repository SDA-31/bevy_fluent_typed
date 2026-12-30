//! Reconcile logical requests with the selected language's concrete assets.
#[cfg(feature = "manifest")]
use crate::assets::{ModuleAsset, PreparedModuleAsset};
use crate::bevy::prelude::ResMut;
#[cfg(feature = "manifest")]
use crate::bevy::prelude::{Asset, AssetServer, Assets, Handle, Res, Resource};
#[cfg(feature = "manifest")]
use crate::bevy::{
	asset::{AssetEvent, AssetLoadFailedEvent, AssetPath},
	ecs as bevy_ecs,
};
use crate::compatibility::{MessageReader, MessageWriter};
use crate::state::Acquisition;
use crate::{
	CatalogUpdate, FluentCatalog, LoadingMode, Localization, ModuleStatus, ReloadCatalogs,
};
#[cfg(feature = "manifest")]
use crate::{LocalizationManifest, Module, ModuleFailure, ModuleFailureStage, addresses};
#[cfg(feature = "manifest")]
use std::{collections::HashMap, marker::PhantomData, path::Path};

/// Provider-specific manifest, checked schema index and preparation attempt registry.
/// A source-contract error is published through normal leaf failure handling.
#[cfg(feature = "manifest")]
#[derive(Resource)]
pub(crate) struct CatalogSource<C: FluentCatalog> {
	pub(crate) manifest: LocalizationManifest,
	pub(crate) attempts: crate::assets::PreparationAttempts<C>,
	pub(crate) modules: HashMap<&'static str, Module<C>>,
	pub(crate) error: Option<&'static str>,
	pub(crate) marker: PhantomData<fn() -> C>,
}

pub(crate) fn reload_catalogs<C: FluentCatalog, M: LoadingMode>(
	mut requests: MessageReader<ReloadCatalogs<C>>,
	mut localization: ResMut<Localization<C, M>>,
) {
	if requests.read().count() == 0 {
		return;
	}

	localization.visit_acquisitions(|state| state.retry.extend(state.desired().iter().copied()));
}

/// Asset snapshots and event cursors used by one provider's reconciliation system.
/// Events identify real changes; pending reads are polled without waiting for an event flush.
#[cfg(feature = "manifest")]
#[derive(crate::bevy::ecs::system::SystemParam)]
pub(crate) struct CatalogAssets<'w, 's, C: FluentCatalog> {
	server: Res<'w, AssetServer>,
	loaded: Res<'w, Assets<ModuleAsset<C>>>,
	prepared: Res<'w, Assets<PreparedModuleAsset<C>>>,
	changes: MessageReader<'w, 's, AssetEvent<ModuleAsset<C>>>,
	prepared_changes: MessageReader<'w, 's, AssetEvent<PreparedModuleAsset<C>>>,
}

#[cfg(feature = "manifest")]
pub(crate) fn reconcile<C: FluentCatalog, M: LoadingMode>(
	mut localization: ResMut<Localization<C, M>>,
	source: Res<CatalogSource<C>>,
	mut assets: CatalogAssets<C>,
	mut updates: MessageWriter<CatalogUpdate<C>>,
) {
	if localization.has_dropped_leases() {
		localization.release_dropped_leases();
	}

	if localization.requests_changed && localization.preparation.is_some() {
		localization.synchronize_preparation_requests();
	}

	// Older Bevy versions mark Assets changed while tracking handles on idle
	// frames. Events identify real changes; pending reads are also polled so a
	// completion can publish before Bevy flushes its asset-event queue.
	let assets_changed = assets.changes.read().count() + assets.prepared_changes.read().count() > 0;

	if !localization.acquisition_needed(assets_changed) {
		return;
	}

	localization.visit_acquisitions(|state| {
		reconcile_state(
			state,
			&source,
			&assets.server,
			&assets.loaded,
			&assets.prepared,
			assets_changed,
			&mut updates,
		)
	});
}

#[cfg(feature = "manifest")]
fn reconcile_state<C: FluentCatalog>(
	localization: &mut Acquisition<'_, C>,
	source: &CatalogSource<C>,
	server: &AssetServer,
	assets: &Assets<ModuleAsset<C>>,
	prepared_assets: &Assets<PreparedModuleAsset<C>>,
	assets_changed: bool,
	updates: &mut MessageWriter<CatalogUpdate<C>>,
) {
	if !*localization.requests_changed
		&& localization.retry.is_empty()
		&& *localization.pending == 0
		&& !assets_changed
	{
		return;
	}

	if *localization.requests_changed {
		*localization.requests_changed = false;
	}

	release_state(localization);
	let desired = localization.desired();

	for path in desired.iter() {
		let Some(module) = source.modules.get(path) else {
			continue;
		};
		let path = module.path;
		let pending = localization
			.entries
			.get(path)
			.is_some_and(|entry| entry.pending);
		let retry = localization.retry.contains(path) && !pending;
		let initial = !localization.entries.contains_key(path);

		if retry {
			localization.retry.remove(path);
		}

		if (initial || retry)
			&& matches!(
				begin_request(localization, source, server, module, updates),
				RequestStep::NextModule
			) {
			continue;
		}

		poll_asset(localization, assets, prepared_assets, path, updates);
	}

	if localization.staged {
		crate::preparation::refresh_acquisition_handoff(localization, source, server);
	}
}

/// Whether starting a leaf request permits polling its asset in the same pass.
#[cfg(feature = "manifest")]
enum RequestStep {
	/// A file request can be polled for completion.
	Poll,
	/// Embedded/error publication finished, or an old staged handle must retire.
	NextModule,
}

#[cfg(feature = "manifest")]
fn begin_request<C: FluentCatalog>(
	localization: &mut Acquisition<'_, C>,
	source: &CatalogSource<C>,
	server: &AssetServer,
	module: &Module<C>,
	updates: &mut MessageWriter<CatalogUpdate<C>>,
) -> RequestStep {
	let path = module.path;
	let locale = localization.locale();
	localization.store.set_status(path, ModuleStatus::Loading);

	if let Some(error) = source.error {
		localization
			.entries
			.insert(path, localization.new_request());
		let failure = ModuleFailure::new(ModuleFailureStage::Source, error);
		publish(localization, path, Err(failure), updates);
		return RequestStep::NextModule;
	}

	if source.manifest.embedded_modules().is_some() {
		localization
			.entries
			.insert(path, localization.new_request());
		let candidate = source
			.manifest
			.read(locale.as_ref(), path)
			.map_err(|error| ModuleFailure::new(ModuleFailureStage::Load, error))
			.and_then(|bytes| (module.parse)(locale, bytes.into_owned()));
		publish(localization, path, candidate, updates);
		return RequestStep::NextModule;
	}

	match start_file_request(localization, source, server, path) {
		Ok(step) => step,
		Err(error) => {
			localization
				.entries
				.insert(path, localization.new_request());
			publish(localization, path, Err(error), updates);
			RequestStep::NextModule
		}
	}
}

#[cfg(feature = "manifest")]
fn start_file_request<C: FluentCatalog>(
	localization: &mut Acquisition<'_, C>,
	source: &CatalogSource<C>,
	server: &AssetServer,
	path: &'static str,
) -> Result<RequestStep, ModuleFailure> {
	let address = asset_address(&source.manifest, localization.locale().as_ref(), path)?;
	let mut entry = localization.new_request();

	// Settings are immutable for a living Bevy path handle. Retire the old
	// target before allocating an identity for its replacement attempt.
	if localization.staged {
		localization.entries.remove(path);

		if server
			.get_path_ids(address.clone())
			.iter()
			.any(|id| id.type_id() == std::any::TypeId::of::<PreparedModuleAsset<C>>())
		{
			*localization.requests_changed = true;
			return Ok(RequestStep::NextModule);
		}

		let request = crate::preparation::next_asset_request();
		let (handle, attempt) =
			crate::preparation::load_asset::<C>(server, address.clone(), request, &source.attempts);
		entry.preparation_handle = Some(checked_handle(&address, handle)?);
		entry.preparation_request = Some(request);
		entry.preparation_attempt = Some(attempt);
	} else {
		let previous = localization.entries.get(path);
		entry.accepted = previous.and_then(|entry| entry.accepted);
		entry.handle = previous.and_then(|entry| entry.handle.clone());

		if entry.handle.is_some() {
			// Reuse the active handle; reload requests are serialized per leaf.
			server.reload(address);
		} else {
			entry.handle = Some(checked_handle(&address, server.load(&address))?);
		}
	}

	entry.pending = true;
	*localization.pending += 1;
	localization.entries.insert(path, entry);
	Ok(RequestStep::Poll)
}

// Bevy returns a strong handle for an accepted request. When it rejects
// the address, it returns a default handle and sends no failure event.
#[cfg(feature = "manifest")]
fn checked_handle<A: Asset>(
	address: &AssetPath<'_>,
	handle: Handle<A>,
) -> Result<Handle<A>, ModuleFailure> {
	if !handle.is_strong() {
		return Err(ModuleFailure::new(
			ModuleFailureStage::Address,
			format!(
				"Bevy rejected asset address `{address}`. Check the manifest origin relative to the asset source root."
			),
		));
	}

	Ok(handle)
}

#[cfg(feature = "manifest")]
fn poll_asset<C: FluentCatalog>(
	localization: &mut Acquisition<'_, C>,
	assets: &Assets<ModuleAsset<C>>,
	prepared_assets: &Assets<PreparedModuleAsset<C>>,
	path: &'static str,
	updates: &mut MessageWriter<CatalogUpdate<C>>,
) {
	let locale = localization.locale();
	let Some(entry) = localization.entries.get_mut(path) else {
		return;
	};
	let staged_entry = entry.preparation_handle.is_some();
	let asset = if staged_entry {
		entry
			.preparation_handle
			.as_ref()
			.and_then(|handle| prepared_assets.get(handle))
			.map(|asset| (&asset.asset, Some(asset.request)))
	} else {
		entry
			.handle
			.as_ref()
			.and_then(|handle| assets.get(handle))
			.map(|asset| (asset, None))
	};
	let Some((asset, request)) = asset else {
		if staged_entry
			&& entry.pending
			&& entry
				.preparation_attempt
				.as_ref()
				.is_some_and(|attempt| attempt.finished_without_loader())
		{
			entry.awaiting_failure_event = true;
		}

		return;
	};

	// Revisions order loader invocations, not completion. External overlapping
	// reads delayed before AssetLoader::load have no public Bevy request identity.
	if (staged_entry && entry.preparation_request != request)
		|| asset.locale != locale
		|| asset.path != path
		|| entry
			.accepted
			.is_some_and(|revision| asset.revision <= revision)
	{
		return;
	}

	let entry = localization.finish_request(path);
	entry.accepted = Some(asset.revision);
	publish(localization, path, asset.candidate.clone(), updates);
}

pub(crate) fn release_state<C: FluentCatalog>(localization: &mut Acquisition<'_, C>) {
	let desired = localization.desired();
	let removed: std::collections::BTreeSet<_> = localization
		.entries
		.keys()
		.chain(localization.store.states.keys())
		.chain(localization.retry.iter())
		.copied()
		.filter(|path| !desired.contains(path))
		.collect();

	#[cfg(feature = "manifest")]
	localization
		.handoff_pending
		.retain(|path| desired.contains(path));

	for path in removed {
		if localization
			.entries
			.remove(path)
			.is_some_and(|entry| entry.pending)
		{
			*localization.pending -= 1;
		}

		localization.retry.remove(path);
		localization.store.states.remove(path);
		localization.store.progress_version.changed();

		if let Some(id) = localization.store.leaves.get(path).copied() {
			localization.store.values.remove(&id);
			localization.store.revision += 1;
		}
	}
}

pub(crate) fn publish<C: FluentCatalog>(
	localization: &mut Acquisition<'_, C>,
	path: &'static str,
	candidate: crate::catalog::Candidate,
	updates: &mut MessageWriter<CatalogUpdate<C>>,
) {
	let locale = localization.locale();

	match candidate {
		Ok(value) => {
			localization.store.insert_leaf(path, value);

			if localization.staged {
				return;
			}

			updates.write(CatalogUpdate::Loaded {
				locale,
				path: path.into(),
			});
		}
		Err(error) => {
			localization
				.store
				.set_status(path, ModuleStatus::Failed(error.clone()));

			if !localization.entries[path].notify_rejection {
				return;
			}

			updates.write(CatalogUpdate::Rejected {
				locale: Some(locale),
				path: path.into(),
				error,
			});
		}
	}
}

#[cfg(feature = "manifest")]
pub(crate) fn report_failures<C: FluentCatalog, M: LoadingMode>(
	mut events: MessageReader<AssetLoadFailedEvent<ModuleAsset<C>>>,
	mut prepared_events: MessageReader<AssetLoadFailedEvent<PreparedModuleAsset<C>>>,
	mut localization: ResMut<Localization<C, M>>,
	mut updates: MessageWriter<CatalogUpdate<C>>,
) {
	if localization.has_dropped_leases() {
		localization.release_dropped_leases();
	}

	if localization.requests_changed && localization.preparation.is_some() {
		localization.synchronize_preparation_requests();
	}

	for event in events.read() {
		localization.visit_acquisitions(|state| report_failure(state, event, &mut updates));
	}

	for event in prepared_events.read() {
		localization.visit_acquisitions(|state| {
			let desired = state.desired();
			let path = state.entries.iter().find_map(|(path, entry)| {
				entry
					.preparation_handle
					.as_ref()
					.filter(|handle| {
						(entry.pending || entry.accepted.is_some())
							&& desired.contains(path)
							&& handle.id() == event.id
					})
					.map(|_| *path)
			});
			let Some(path) = path else {
				return;
			};
			state.finish_request(path);
			let failure = ModuleFailure::new(ModuleFailureStage::Load, event.error.clone());
			publish(state, path, Err(failure), &mut updates);
		});
	}

	// The task guard can finish between Bevy's event drain and either poll.
	// A genuine read failure is sent before the guard drops. Only synthesize
	// a loader mismatch after the next drain has handled those failures.
	if !localization.acquisition_needed(false) {
		return;
	}

	localization.visit_acquisitions(|state| {
		if *state.pending == 0 {
			return;
		}

		for &path in state.desired().iter() {
			let Some(entry) = state.entries.get(path) else {
				continue;
			};

			if !entry.pending || !entry.awaiting_failure_event {
				continue;
			}

			state.finish_request(path);
			let message = "locale preparation completed without the expected catalog loader; \
				check source acquisition and asset metadata";
			let failure = ModuleFailure::new(ModuleFailureStage::Load, message);
			publish(state, path, Err(failure), &mut updates);
		}
	});
}

#[cfg(feature = "manifest")]
fn report_failure<C: FluentCatalog>(
	localization: &mut Acquisition<'_, C>,
	event: &AssetLoadFailedEvent<ModuleAsset<C>>,
	updates: &mut MessageWriter<CatalogUpdate<C>>,
) {
	let desired = localization.desired();
	let path = localization.entries.iter().find_map(|(path, entry)| {
		entry
			.handle
			.as_ref()
			.filter(|handle| desired.contains(path) && handle.id() == event.id)
			.map(|_| *path)
	});

	if let Some(path) = path {
		localization.finish_request(path);
		let failure = ModuleFailure::new(ModuleFailureStage::Load, event.error.clone());
		publish(localization, path, Err(failure), updates);
	}
}

#[cfg(feature = "manifest")]
pub(crate) fn asset_address(
	manifest: &LocalizationManifest,
	locale: &str,
	module: &str,
) -> Result<AssetPath<'static>, ModuleFailure> {
	fn invalid(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> ModuleFailure {
		ModuleFailure::new(ModuleFailureStage::Address, error)
	}

	addresses::validate_locale(locale).map_err(invalid)?;
	addresses::validate_module(module).map_err(invalid)?;
	addresses::validate_directory(&manifest.config().languages_directory).map_err(invalid)?;
	let origin = manifest
		.file_path()
		.and_then(Path::to_str)
		.ok_or_else(|| invalid("file source requires a UTF-8 manifest origin"))?;
	let origin = AssetPath::try_parse(origin).map_err(invalid)?;

	if origin.label().is_some() {
		return Err(invalid("manifest origin cannot contain an asset label"));
	}

	let path = origin
		.path()
		.parent()
		.unwrap_or_else(|| Path::new(""))
		.join(&manifest.config().languages_directory)
		.join(locale)
		.join(module);
	Ok(AssetPath::from(path).with_source(origin.source().clone_owned()))
}
