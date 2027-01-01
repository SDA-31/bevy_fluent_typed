//! Detailed snapshots collected only by explicit diagnostics queries.
use crate::{FluentCatalog, ModuleStatus, ModuleStore, Observation};
use std::collections::BTreeSet;

/// Latest attempt and snapshot availability for one logical module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleDiagnostic {
	/// Logical FTL path, independent of the byte source or transport.
	pub path: &'static str,
	/// Latest attempt status, retaining original failure details.
	pub status: ModuleStatus,
	/// Whether the selected side still has a usable snapshot.
	pub usable: bool,
}

pub(crate) fn inspect<C: FluentCatalog, S: Observation<C>>(
	store: Option<&ModuleStore<C>>,
) -> Vec<ModuleDiagnostic> {
	let paths: BTreeSet<_> = S::paths().iter().copied().collect();

	paths
		.into_iter()
		.map(|path| {
			let attempt = store.map(|store| store.attempt(path, S::VIEW));

			ModuleDiagnostic {
				path,
				status: attempt
					.as_ref()
					.map_or(ModuleStatus::Unloaded, |attempt| attempt.status.clone()),
				usable: attempt.is_some_and(|attempt| attempt.usable),
			}
		})
		.collect()
}
