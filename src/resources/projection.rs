//! Build the selected tree without replacing any exact language's data.
use super::{assemble_scope, assemble_view};
use crate::scope::ReadyScope;
use crate::{FluentCatalog, LoadingMode, Localization, ModuleStore};
use std::{any::TypeId, sync::Arc};

fn copy_leaf<C: FluentCatalog>(
	projection: &mut ModuleStore<C>,
	path: &'static str,
	id: TypeId,
	value: Option<&ReadyScope>,
	view: bool,
) {
	let values = if view {
		&mut projection.limited
	} else {
		&mut projection.values
	};

	let Some(value) = value else {
		if values.remove(&id).is_some() {
			projection.revision += 1;
		}

		return;
	};

	// Revisions are local to each physical store. Compare snapshot identity
	// before assigning a revision in the selected tree's own sequence.
	if values
		.get(&id)
		.is_some_and(|old| Arc::ptr_eq(&old.value, &value.value))
	{
		return;
	}

	projection.revision += 1;
	values.insert(
		id,
		ReadyScope {
			value: value.value.clone(),
			signature: vec![(path, projection.revision)],
			revision: projection.revision,
		},
	);
}

pub(super) fn rebuild<C: FluentCatalog, M: LoadingMode>(state: &mut Localization<C, M>) {
	if state.rules.revision == 0 {
		return;
	}

	let previous = (state.applied.revision != state.rules.revision).then(|| state.applied.clone());
	state.advance_selection();
	let mut projection = state.projected.take().unwrap_or_else(|| {
		state.published.clear();
		state.store.empty_for(state.locale())
	});
	let mut changed_groups = std::collections::HashSet::new();

	if previous.is_some() || projection.locale != state.locale() {
		for scope in state.store.scopes.iter() {
			let old = state
				.ancestors(scope.id)
				.find_map(|id| previous.as_ref().unwrap_or(&state.applied).primary(id))
				.unwrap_or(projection.locale);
			let new = state
				.published_primary(scope.id)
				.unwrap_or_else(|| state.locale());

			if old != new {
				changed_groups.extend(state.ancestors(scope.id));
			}
		}
	}

	let active = &state.fixed[state.locale_index(state.locale())];
	let mut full = std::collections::BTreeSet::new();
	let mut views = std::collections::BTreeSet::new();
	let mut reserves = std::collections::HashMap::new();

	for (&path, &id) in state.store.leaves.iter() {
		let primary = state
			.published_primary(id)
			.unwrap_or_else(|| state.locale());
		// Exact foreign previews and a label's independent fallback do not
		// by themselves publish a selected native resource.
		let requested = state.desired.contains(path)
			|| (primary == state.locale() && active.fixed.contains(path));
		let source = state.locale_store(primary).filter(|_| requested);
		let fallback = state.full_reserve(primary, path).filter(|_| requested);
		let resource = fallback
			.and_then(|locale| state.locale_store(locale))
			.or(source);
		let ready = resource.and_then(|store| store.values.get(&id));
		let limited = source.and_then(|store| store.limited.get(&id));

		if let Some(other) = fallback
			&& ready.is_some()
		{
			reserves.insert(path, other);
		}

		copy_leaf(&mut projection, path, id, ready, false);
		copy_leaf(&mut projection, path, id, limited, true);

		if let Some(status) = source.and_then(|store| store.states.get(path)) {
			projection.set_status(path, status.clone());
		} else {
			projection.states.remove(path);
		}

		if let Some(status) = source.and_then(|store| store.view_states.get(path)) {
			projection.set_view_status(path, status.clone());
		} else {
			projection.view_states.remove(path);
		}

		if source.is_some_and(|store| store.full_demand.contains(path)) {
			full.insert(path);
		}

		if source.is_some_and(|store| store.view_demand.contains(path)) {
			views.insert(path);
		}
	}

	projection.set_progress_demand(full, views);

	for scope in state.store.scopes.iter().rev() {
		projection.locale = state
			.published_primary(scope.id)
			.unwrap_or_else(|| state.locale());

		if changed_groups.contains(&scope.id)
			&& !state.store.leaves.values().any(|id| *id == scope.id)
		{
			projection.values.remove(&scope.id);
			projection.limited.remove(&scope.id);
		}

		assemble_scope(&mut projection, scope);
		assemble_view(&mut projection, scope);
	}

	projection.locale = state.locale();
	state.projected = Some(projection);
	state.reserves = reserves;
}
