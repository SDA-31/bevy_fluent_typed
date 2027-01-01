//! Type-level selection for passive queries on one catalog.
use crate::{FluentCatalog, FluentScope, ModuleStatus, ModuleStore, View};

/// Choose which side of a scope to inspect without requesting or retaining it.
///
/// Use the scope type for full resources and [`View<S>`](View) for checked
/// messages. Providers supporting complete snapshots only share both results.
/// A view can be observed but cannot be used as a resource pin or lease.
///
/// ```compile_fail,E0277
/// use bevy_fluent_typed::{FluentCatalog, Localization, View};
/// fn pin<C: FluentCatalog>(state: &mut Localization<C>) {
///     state.load::<View<C>>();
/// }
/// ```
///
/// ```compile_fail,E0277
/// use bevy_fluent_typed::{FluentCatalog, Localization, View};
/// fn lease<C: FluentCatalog>(state: &mut Localization<C>) {
///     let _lease = state.hold::<View<C>>();
/// }
/// ```
pub trait Observation<C: FluentCatalog> {
	/// Whether to inspect the checked messages consumed by bindings.
	const VIEW: bool;

	/// Logical leaves of this scope in schema order.
	fn paths() -> &'static [&'static str];
}

impl<C: FluentCatalog, S: FluentScope<Catalog = C>> Observation<C> for S {
	const VIEW: bool = false;

	fn paths() -> &'static [&'static str] {
		S::module_paths()
	}
}

impl<C: FluentCatalog, S: FluentScope<Catalog = C>> Observation<C> for View<'_, S> {
	const VIEW: bool = true;

	fn paths() -> &'static [&'static str] {
		S::module_paths()
	}
}

/// A latest attempt and any usable snapshot, which may predate it.
pub(crate) struct Attempt<'a> {
	pub(crate) status: &'a ModuleStatus,
	pub(crate) usable: bool,
}

impl<C: FluentCatalog> ModuleStore<C> {
	pub(crate) fn attempt(&self, path: &str, view: bool) -> Attempt<'_> {
		let (states, values) = if view && C::SEPARATE_VIEW {
			(&self.view_states, &self.limited)
		} else {
			(&self.states, &self.values)
		};

		Attempt {
			status: states.get(path).unwrap_or(&ModuleStatus::Unloaded),
			usable: self
				.leaves
				.get(path)
				.is_some_and(|id| values.contains_key(id)),
		}
	}
}
