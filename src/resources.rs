//! Assemble complete scopes from ready leaves and synchronize only changed resources.
mod projection;

use crate::bevy::prelude::{Mut, World};
use crate::scope::ReadyScope;
use crate::{FluentCatalog, LoadingMode, Localization, ScopeRegistration};

pub(crate) fn synchronize<C: FluentCatalog, M: LoadingMode>(world: &mut World) {
	// Bevy 0.19 reinserts a scoped resource with the current change tick even
	// when its Mut was never written. Avoid entering the scope on idle frames.
	if !needs_sync::<C, M>(world) && !has_additional_changes::<C, M>(world) {
		return;
	}

	world.resource_scope(|world, mut localization: Mut<Localization<C, M>>| {
		assemble_additional(&mut localization);
		assemble_store(&mut localization.store);
		projection::rebuild(&mut localization);
		let scopes = localization.store.scopes.clone();

		for scope in scopes.iter().rev() {
			synchronize_scope(world, &mut localization, scope);
		}

		for scope in scopes.iter() {
			publish_snapshots(world, &localization, scope);
		}

		localization.synchronized = localization.store.revision;
		localization.views_changed = false;
	});
}

fn synchronize_scope<C: FluentCatalog, M: LoadingMode>(
	world: &mut World,
	localization: &mut Localization<C, M>,
	scope: &ScopeRegistration<C>,
) {
	let Some(value) = localization.selected_store().values.get(&scope.id) else {
		// A provider with no input files can supply its own Bevy resource.
		// Synchronization only retires such a scope if we published it.
		if localization.published.remove(&scope.id).is_some() || !scope.paths.is_empty() {
			(scope.remove)(world);
		}

		return;
	};
	let revision = value.revision;

	if localization.published.get(&scope.id) != Some(&revision) || !(scope.exists)(world) {
		(scope.publish)(&value.value, world);
		localization.published.insert(scope.id, revision);
	}
}

fn needs_sync<C: FluentCatalog, M: LoadingMode>(world: &World) -> bool {
	let localization = world.resource::<Localization<C, M>>();

	if localization.views_changed || localization.synchronized != localization.store.revision {
		return true;
	}

	// Resource removal by the host still restores the published snapshot. Idle
	// frames inspect only published scopes, without rebuilding leaf signatures.
	localization.published.keys().any(|id| {
		let scope = &localization.store.scopes[localization.store.scope_indices[id]];
		!(scope.exists)(world)
	})
}

/// Build ready scopes without publishing them as native resources.
pub(crate) fn assemble_store<C: FluentCatalog>(store: &mut crate::ModuleStore<C>) {
	let scopes = store.scopes.clone();

	for scope in scopes.iter().rev() {
		assemble_scope(store, scope);
		assemble_view(store, scope);
	}
}

fn assemble_view<C: FluentCatalog>(
	store: &mut crate::ModuleStore<C>,
	scope: &ScopeRegistration<C>,
) {
	if !C::SEPARATE_VIEW || store.leaves.values().any(|id| *id == scope.id) {
		return;
	}

	let signature: Option<Vec<_>> = scope
		.paths
		.iter()
		.map(|path| Some((*path, store.limited.get(store.leaves.get(path)?)?.revision)))
		.collect();
	let Some(signature) = signature else {
		store.limited.remove(&scope.id);
		return;
	};

	if store
		.limited
		.get(&scope.id)
		.is_some_and(|old| old.signature == signature)
	{
		return;
	}

	let Some(value) = (scope.assemble_limited)(store) else {
		return;
	};
	store.revision += 1;
	store.limited.insert(
		scope.id,
		ReadyScope {
			value,
			signature,
			revision: store.revision,
		},
	);
}

fn assemble_scope<C: FluentCatalog>(
	store: &mut crate::ModuleStore<C>,
	scope: &ScopeRegistration<C>,
) -> bool {
	let Some(signature) = store.signature(scope.paths) else {
		store.values.remove(&scope.id);
		return true;
	};

	if store
		.values
		.get(&scope.id)
		.is_some_and(|value| value.signature == signature)
	{
		return true;
	}

	let Some(value) = (scope.assemble)(store) else {
		return false;
	};
	store.revision += 1;
	let revision = store.revision;
	store.values.insert(
		scope.id,
		ReadyScope {
			value,
			signature,
			revision,
		},
	);
	true
}

fn has_additional_changes<C: FluentCatalog, M: LoadingMode>(world: &World) -> bool {
	let state = world.resource::<Localization<C, M>>();
	state
		.preparation
		.as_ref()
		.is_some_and(|target| target.synchronized != target.store.revision)
		|| state.fixed.iter().any(|slot| {
			slot.data
				.as_ref()
				.is_some_and(|data| data.synchronized != data.store.revision)
		})
}

/// Assemble additional languages without projecting them into native resources.
fn assemble_additional<C: FluentCatalog, M: LoadingMode>(localization: &mut Localization<C, M>) {
	if let Some(target) = localization.preparation.as_mut()
		&& target.synchronized != target.store.revision
	{
		assemble_store(&mut target.store);
		target.synchronized = target.store.revision;
	}

	for slot in &mut localization.fixed {
		let Some(data) = &mut slot.data else {
			continue;
		};

		if data.synchronized == data.store.revision {
			continue;
		}

		assemble_store(&mut data.store);
		data.synchronized = data.store.revision;
	}
}

fn failures<C: FluentCatalog>(
	store: &crate::ModuleStore<C>,
	scope: &ScopeRegistration<C>,
) -> Vec<(&'static str, crate::ModuleFailure)> {
	scope
		.paths
		.iter()
		.filter_map(|&path| {
			let attempt = store.attempt(path, true);
			let crate::ModuleStatus::Failed(error) = attempt.status else {
				return None;
			};

			(!attempt.usable).then(|| (path, error.clone()))
		})
		.collect()
}

/// Fixed selections use exact rows. Ordinary bindings see the projected group.
fn publish_snapshots<C: FluentCatalog, M: LoadingMode>(
	world: &mut World,
	state: &Localization<C, M>,
	scope: &ScopeRegistration<C>,
) {
	let primary = state
		.published_primary(scope.id)
		.unwrap_or_else(|| state.locale());
	let mut errors = std::collections::BTreeMap::new();

	for slot in &state.fixed {
		let Some(store) = state.locale_store(slot.locale) else {
			continue;
		};
		let blocked = failures(store, scope);

		if !blocked.is_empty() {
			errors.insert(slot.locale.as_ref().to_owned(), blocked);
		}

		let value = if C::SEPARATE_VIEW {
			store.limited.get(&scope.id)
		} else if !slot.fixed.is_empty() || !slot.retained.is_empty() {
			store.values.get(&scope.id)
		} else {
			None
		};

		(scope.publish_locale)(world, slot.locale, value.map(|ready| &ready.value));
	}

	if C::SEPARATE_VIEW {
		let store = state.selected_store();
		(scope.publish_selected)(
			world,
			primary,
			store.limited.get(&scope.id).map(|value| &value.value),
			failures(store, scope),
		);
	}

	(scope.configure_locale)(world, primary, state.fallback(scope.id), errors);
}
