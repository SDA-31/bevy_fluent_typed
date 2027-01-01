//! Demand-driven byte acquisition, independent of asset addresses and TOML.
use super::{Attempt, ByteLoader};
use crate::bevy::{
	ecs as bevy_ecs,
	prelude::*,
	tasks::{IoTaskPool, futures_lite::future},
};
use crate::compatibility::MessageWriter;
use crate::loading::{mark_loading, project, release_state};
use crate::state::Acquisition;
use crate::{CatalogUpdate, FluentCatalog, LoadingMode, Localization, Module};
use std::{collections::HashMap, sync::Arc};

/// One provider's byte loader and compiled leaf descriptors, independent of asset paths.
#[derive(Resource)]
pub(crate) struct ByteSource<C: FluentCatalog> {
	pub(crate) loader: ByteLoader<C>,
	pub(crate) modules: HashMap<&'static str, Arc<Module<C>>>,
}

pub(crate) fn reconcile<C: FluentCatalog, M: LoadingMode>(
	mut localization: ResMut<Localization<C, M>>,
	source: Res<ByteSource<C>>,
	mut updates: MessageWriter<CatalogUpdate<C>>,
) {
	if localization.has_dropped_leases() {
		localization.release_dropped_leases();
	}

	if localization.requests_changed && localization.preparation.is_some() {
		localization.synchronize_preparation_requests();
	}

	if !localization.acquisition_needed(false) {
		return;
	}

	localization.visit_acquisitions(|state| reconcile_state(state, &source, &mut updates));
}

fn reconcile_state<C: FluentCatalog>(
	localization: &mut Acquisition<'_, C>,
	source: &ByteSource<C>,
	updates: &mut MessageWriter<CatalogUpdate<C>>,
) {
	if !*localization.requests_changed
		&& localization.retry.is_empty()
		&& *localization.pending == 0
	{
		return;
	}

	*localization.requests_changed = false;
	release_state(localization);
	let locale = localization.locale();

	for &path in localization.desired().iter() {
		let Some(module) = source.modules.get(path) else {
			continue;
		};
		let pending = localization
			.entries
			.get(path)
			.is_some_and(|entry| entry.pending);
		let retry = localization.retry.contains(path) && !pending;
		let initial = !localization.entries.contains_key(path);

		if initial || retry {
			localization.retry.remove(path);
			mark_loading(localization, path);
			localization
				.entries
				.insert(path, localization.new_request());
		}

		project(localization, path, updates);
		let Some(entry) = localization.entries.get_mut(path) else {
			continue;
		};

		// A previously accepted partial response may satisfy a late binding,
		// even while the full side is still looking for another source.
		if !entry.pending
			&& entry.full_result.is_none()
			&& (entry.checked_result.is_none() || localization.store.full_demand.contains(path))
		{
			let loader = source.loader.clone();
			let module = module.clone();
			let cursor = entry.cursor;
			let failures = entry.failures.to_vec();
			entry.task = Some(IoTaskPool::get().spawn(async move {
				loader
					.attempt(locale, &module, cursor, failures, |partial, bytes| {
						(module.accept)(locale, bytes, partial)
					})
					.await
			}));
			entry.pending = true;
			*localization.pending += 1;
		}

		let Some(entry) = localization.entries.get_mut(path) else {
			continue;
		};
		let Some(task) = entry.task.as_mut() else {
			continue;
		};
		let Some(candidate) = future::block_on(future::poll_once(task)) else {
			continue;
		};

		// Completion belongs to this entry. Removing it on unload or locale change
		// makes an old result unreachable, even if external I/O keeps running.
		debug_assert!(entry.locale == locale);
		let Attempt {
			candidate,
			cursor,
			failures,
		} = candidate;
		let entry = localization.finish_request(path);
		entry.task = None;
		entry.cursor = cursor;
		entry.failures = failures.clone();

		if entry.checked_result.is_none() {
			entry.checked_result = Some(
				candidate
					.as_ref()
					.map(|value| value.limited.clone())
					.map_err(Clone::clone),
			);
			entry.checked_failures = failures;
		}

		match candidate {
			Ok(value) => {
				if let Some(full) = value.full {
					entry.full_result = Some(Ok(full));
				} else {
					let error =
						crate::ModuleFailure::new(crate::ModuleFailureStage::Parse, value.report);
					let mut history = entry.failures.to_vec();
					history.push(crate::LoaderFailure {
						source: cursor,
						error,
					});
					entry.failures = history.into();
					*localization.requests_changed = true;
				}
			}
			Err(error) => entry.full_result = Some(Err(error)),
		}

		project(localization, path, updates);
	}
}
