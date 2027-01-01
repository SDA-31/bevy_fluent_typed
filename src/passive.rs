//! Explicitly passive native resource borrowing.
use crate::FluentScope;
#[cfg(feature = "bevy-0-17")]
use crate::bevy::ecs as bevy_ecs;
use crate::bevy::prelude::Res;
#[cfg(not(feature = "bevy-0-16"))]
use std::ops::Deref;

// Bevy 0.16 supports Option<Res<T>>, but not Option over arbitrary system
// parameters. Projecting through this private module's blanket impl enforces
// FluentScope even where Rust would ignore a bound on a type alias.
/// Constrain the type accepted by the Bevy 0.16 passive resource alias.
#[cfg(feature = "bevy-0-16")]
pub trait ScopeResource: FluentScope {
	/// The original resource type, without a second published snapshot.
	type Scope: FluentScope;
}

#[cfg(feature = "bevy-0-16")]
impl<T: FluentScope> ScopeResource for T {
	type Scope = Self;
}

/// Read the same resource as Bevy's `Res` without owning a request.
///
/// Use `Option<PassiveCatalog<Scope>>` in ordinary systems. On Bevy 0.16 the
/// alias preserves the exact identity of `Res`. Omitting `Option` requires
/// the resource to exist, and the explicit localization helpers will request
/// that required parameter in Lazy.
#[cfg(feature = "bevy-0-16")]
pub type PassiveCatalog<'w, T> = Res<'w, <T as ScopeResource>::Scope>;

/// Borrow an available catalog without requesting or retaining its module.
///
/// Use `Option<PassiveCatalog<Scope>>` to receive `None` immediately when
/// unavailable. Like native `Res`, the borrow lasts only for the current system
/// invocation. On Bevy 0.18–0.20, a plain `Option<Res<Scope>>` has the same
/// scheduler metadata as required `Res`. Both request the scope in [`crate::Lazy`].
/// In [`crate::Manual`] both wait for the application to load it.
/// With `StartupStrategy::Native`, startup systems skip automatic requests
/// and waits, so `Option<Res<Scope>>` can return `None` at startup.
/// On Bevy 0.16.1 and 0.17 an optional resource parameter is passive.
/// Only localization scopes implementing [`FluentScope`] can be borrowed.
/// After matching `Some(catalog)`, dereferencing exposes the scope's own methods.
///
/// Ordinary Bevy resources are not localization scopes:
///
/// ```compile_fail
/// use bevy_fluent_typed::{PassiveCatalog, bevy::{ecs as bevy_ecs, prelude::*}};
///
/// #[derive(Resource, Clone)]
/// struct Settings;
///
/// fn observe(_: Option<PassiveCatalog<Settings>>) {}
/// ```
#[cfg(not(feature = "bevy-0-16"))]
#[cfg_attr(feature = "bevy-0-17", derive(bevy_ecs::system::SystemParam))]
pub struct PassiveCatalog<'w, T: FluentScope>(Res<'w, T>);

#[cfg(not(feature = "bevy-0-16"))]
impl<T: FluentScope> Deref for PassiveCatalog<'_, T> {
	type Target = T;

	fn deref(&self) -> &T {
		&self.0
	}
}

#[cfg(not(feature = "bevy-0-16"))]
impl<'w, T: FluentScope> PassiveCatalog<'w, T> {
	/// Obtain the borrowed value with the world's lifetime.
	pub fn into_inner(self) -> &'w T {
		self.0.into_inner()
	}
}

#[cfg(any(feature = "bevy-0-18", feature = "bevy-0-19", feature = "bevy-0-20"))]
pub(crate) use automatic::PassiveCatalogMarkers;

#[cfg(any(feature = "bevy-0-18", feature = "bevy-0-19", feature = "bevy-0-20"))]
mod automatic {
	use super::PassiveCatalog;
	use crate::FluentScope;
	use crate::bevy::{
		ecs::{
			self as bevy_ecs,
			change_detection::Tick,
			component::ComponentId,
			system::{ReadOnlySystemParam, SystemMeta, SystemParam, SystemParamValidationError},
			world::unsafe_world_cell::UnsafeWorldCell,
		},
		prelude::*,
	};
	use crate::compatibility::scheduling::{SystemAccess, register_passive_read};
	use std::{any::TypeId, collections::HashMap, marker::PhantomData};

	/// Registered access marker distinguishing a passive scope borrow from active Res demand.
	/// It contributes scheduler metadata and is not inserted on application entities.
	#[derive(Component)]
	struct PassiveCatalogMarker<T: FluentScope>(PhantomData<fn() -> T>);

	/// Scope-to-marker index used when classifying native system access metadata.
	#[derive(Resource, Default)]
	pub(crate) struct PassiveCatalogMarkers(pub(crate) HashMap<TypeId, ComponentId>);

	// SAFETY: The access retains native Res's resource filter and adds only a raw
	// read permission for a private marker. It does not add a phantom With filter
	// that could hide real conflicts. Native Res performs the checked fetch.
	unsafe impl<T: FluentScope> SystemParam for PassiveCatalog<'_, T> {
		type State = (ComponentId, ComponentId);
		type Item<'w, 's> = PassiveCatalog<'w, T>;

		fn init_state(world: &mut World) -> Self::State {
			let resource = Res::<T>::init_state(world);
			let marker = world.register_component::<PassiveCatalogMarker<T>>();
			world.init_resource::<PassiveCatalogMarkers>();
			world
				.resource_mut::<PassiveCatalogMarkers>()
				.0
				.insert(TypeId::of::<T>(), marker);
			(resource, marker)
		}

		fn init_access(
			state: &Self::State,
			_: &mut SystemMeta,
			access: &mut SystemAccess,
			_: &mut World,
		) {
			register_passive_read(access, state.0, state.1);
		}

		#[cfg(feature = "bevy-0-18")]
		unsafe fn validate_param(
			state: &mut Self::State,
			meta: &SystemMeta,
			world: UnsafeWorldCell,
		) -> Result<(), SystemParamValidationError> {
			// SAFETY: Res receives its original state and registered read permission.
			unsafe { Res::<T>::validate_param(&mut state.0, meta, world) }
		}

		#[cfg(feature = "bevy-0-18")]
		unsafe fn get_param<'w, 's>(
			state: &'s mut Self::State,
			meta: &SystemMeta,
			world: UnsafeWorldCell<'w>,
			tick: Tick,
		) -> Self::Item<'w, 's> {
			// SAFETY: Res receives its original state and registered read permission.
			PassiveCatalog(unsafe { Res::<T>::get_param(&mut state.0, meta, world, tick) })
		}

		#[cfg(not(feature = "bevy-0-18"))]
		unsafe fn get_param<'w, 's>(
			state: &'s mut Self::State,
			meta: &SystemMeta,
			world: UnsafeWorldCell<'w>,
			tick: Tick,
		) -> Result<Self::Item<'w, 's>, SystemParamValidationError> {
			// SAFETY: Native Res receives its original state and the access recorded above.
			unsafe { Res::<T>::get_param(&mut state.0, meta, world, tick) }.map(PassiveCatalog)
		}
	}

	// SAFETY: Delegated Res fetches are shared reads only.
	unsafe impl<T: FluentScope> ReadOnlySystemParam for PassiveCatalog<'_, T> {}
}
