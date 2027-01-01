//! Assemble complete scopes from ready leaves and synchronize only changed resources.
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
	assemble_view(&mut localization.store, scope);

	if !assemble_scope(&mut localization.store, scope) {
		return;
	}

	if !localization.store.values.contains_key(&scope.id) {
		localization.published.remove(&scope.id);
		(scope.remove)(world);
		return;
	}

	let Some(value) = localization.store.values.get(&scope.id) else {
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

/// Publish shared references for the target updater; only the active locale uses `Res<S>`.
fn publish_snapshots<C: FluentCatalog, M: LoadingMode>(
	world: &mut World,
	localization: &Localization<C, M>,
	scope: &ScopeRegistration<C>,
) {
	let primary = localization
		.primary(scope.id)
		.unwrap_or_else(|| localization.locale());
	let fallback = localization.fallback(scope.id);
	let mut failures = std::collections::BTreeMap::new();

	for slot in &localization.fixed {
		let Some(store) = localization.locale_store(slot.locale) else {
			continue;
		};
		let values = if C::SEPARATE_VIEW {
			&store.limited
		} else {
			&store.values
		};
		let states = if C::SEPARATE_VIEW {
			&store.view_states
		} else {
			&store.states
		};
		let blocked = scope.paths.iter().find_map(|&path| {
			let crate::ModuleStatus::Failed(error) = states.get(path)? else {
				return None;
			};
			(!values.contains_key(store.leaves.get(path)?)).then(|| (path, error.clone()))
		});

		if let Some(problem) = blocked {
			failures.insert(slot.locale.as_ref().to_owned(), problem);
		}

		if C::SEPARATE_VIEW {
			(scope.publish_locale)(
				world,
				slot.locale,
				values.get(&scope.id).map(|ready| &ready.value),
			);
		}
	}

	(scope.configure_locale)(world, primary, fallback, failures);
	if C::SEPARATE_VIEW {
		return;
	}

	let fixed = |locale| {
		localization
			.fixed
			.iter()
			.any(|slot| slot.locale == locale && !slot.fixed.is_empty())
	};
	let active = localization
		.store
		.values
		.get(&scope.id)
		.filter(|_| fixed(localization.locale()));
	(scope.publish_locale)(
		world,
		localization.locale(),
		active.map(|value| &value.value),
	);

	if let Some(target) = localization
		.preparation
		.as_ref()
		.filter(|target| target.locale() != localization.locale())
	{
		let value = target
			.store
			.values
			.get(&scope.id)
			.filter(|_| fixed(target.locale()));
		(scope.publish_locale)(world, target.locale(), value.map(|value| &value.value));
	}

	for slot in &localization.fixed {
		let Some(data) = &slot.data else {
			continue;
		};
		let value = data
			.store
			.values
			.get(&scope.id)
			.filter(|_| !slot.fixed.is_empty());
		(scope.publish_locale)(world, slot.locale, value.map(|value| &value.value));
	}
}
