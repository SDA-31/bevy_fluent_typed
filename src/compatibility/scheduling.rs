//! Scheduler access metadata and execution contracts across Bevy 0.18–0.20.
use crate::bevy::ecs::{
	component::ComponentId,
	query::FilteredAccess,
	schedule::BoxedCondition,
	system::{RunSystemError, System},
	world::{World, unsafe_world_cell::UnsafeWorldCell},
};
use std::any::TypeId;

#[cfg(feature = "bevy-0-20")]
use crate::bevy::ecs::component::IS_RESOURCE;
#[cfg(any(feature = "bevy-0-18", feature = "bevy-0-19"))]
pub(crate) use crate::bevy::ecs::query::FilteredAccessSet as SystemAccess;
#[cfg(feature = "bevy-0-19")]
use crate::bevy::ecs::resource::IS_RESOURCE;
#[cfg(feature = "bevy-0-20")]
pub(crate) use crate::bevy::ecs::system::SystemAccess;

#[cfg(feature = "bevy-0-18")]
use crate::bevy::ecs::schedule::{SystemKey, graph::Dag};
#[cfg(feature = "bevy-0-18")]
pub(crate) type FlattenedDependencies<'a> = &'a mut Dag<SystemKey>;
#[cfg(not(feature = "bevy-0-18"))]
pub(crate) use crate::bevy::ecs::schedule::FlattenedDependencies;

pub(crate) fn system_type<S: System + ?Sized>(system: &S) -> TypeId {
	#[cfg(feature = "bevy-0-18")]
	{
		system.type_id()
	}

	#[cfg(not(feature = "bevy-0-18"))]
	{
		system.system_type()
	}
}

pub(crate) fn resource_id(world: &World, scope: TypeId) -> Option<ComponentId> {
	#[cfg(feature = "bevy-0-18")]
	{
		world.components().get_resource_id(scope)
	}

	#[cfg(not(feature = "bevy-0-18"))]
	{
		world.components().get_id(scope)
	}
}

/// Classify one native access entry at a time. A marker on a second borrow must
/// never cancel an active read of the same scope in this system.
pub(crate) fn active_resource_read(
	filter: &FilteredAccess,
	resource: ComponentId,
	marker: Option<ComponentId>,
) -> bool {
	#[cfg(feature = "bevy-0-18")]
	{
		filter.access().resource_reads().any(|id| id == resource)
			&& marker.is_none_or(|id| !filter.access().has_component_read(id))
	}

	#[cfg(not(feature = "bevy-0-18"))]
	{
		filter.access().has_read(resource)
			&& filter
				.filter_sets()
				.iter()
				.all(|clause| clause.with().contains(IS_RESOURCE))
			&& marker.is_none_or(|id| !filter.access().has_read(id))
	}
}

/// Record the native resource borrow and an extra raw marker read. The marker
/// must not constrain the query filter, which could hide a mutable conflict.
pub(crate) fn register_passive_read(
	access: &mut SystemAccess,
	resource: ComponentId,
	marker: ComponentId,
) {
	let mut filter = FilteredAccess::default();

	#[cfg(feature = "bevy-0-18")]
	{
		filter.add_resource_read(resource);
		filter.access_mut().add_component_read(marker);
	}

	#[cfg(not(feature = "bevy-0-18"))]
	{
		filter.add_read(resource);
		filter.and_with(IS_RESOURCE);
		filter.access_mut().add_read(marker);
	}

	#[cfg(feature = "bevy-0-20")]
	assert!(
		access.try_add(filter).is_ok(),
		"PassiveCatalog conflicts with a mutable resource parameter"
	);
	#[cfg(not(feature = "bevy-0-20"))]
	{
		assert!(
			access.get_conflicts_single(&filter).is_empty(),
			"PassiveCatalog conflicts with a mutable resource parameter"
		);
		access.add(filter);
	}
}

/// Validate a predicate only when its ordering and catalog requirements allow it to run.
///
/// # Safety
/// The caller must have initialized the condition in this world and have the
/// read access returned by its initialization for both validation and execution.
pub(crate) unsafe fn run_condition(
	condition: &mut BoxedCondition,
	world: UnsafeWorldCell,
) -> Result<bool, RunSystemError> {
	#[cfg(feature = "bevy-0-18")]
	// SAFETY: Both calls use the same condition, unchanged world and registered access.
	unsafe {
		condition.validate_param_unsafe(world)?;
	}

	// SAFETY: The caller supplies the full initialized access of this read-only condition.
	unsafe { condition.run_unsafe((), world) }
}
