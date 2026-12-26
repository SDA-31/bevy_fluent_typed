use super::readiness::{CatalogReadiness, Probe};
use crate::bevy::prelude::World;
use crate::compatibility::scheduling::{SystemAccess, active_resource_read, resource_id};
use crate::passive::PassiveCatalogMarkers;
use std::sync::Arc;

pub(super) fn probes(world: &World, access: &SystemAccess) -> Vec<Arc<Probe>> {
	#[cfg(feature = "bevy-0-20")]
	let access = access.to_filtered_access_set();

	let Some(registry) = world.get_resource::<CatalogReadiness>() else {
		return Vec::new();
	};

	let markers = world.get_resource::<PassiveCatalogMarkers>();
	registry
		.0
		.values()
		.filter(|probe| {
			let Some(id) = resource_id(world, probe.scope) else {
				return false;
			};

			let marker = markers
				.and_then(|markers| markers.0.get(&probe.scope))
				.copied();
			access
				.filtered_accesses()
				.iter()
				.any(|filter| active_resource_read(filter, id, marker))
		})
		.cloned()
		.collect()
}
