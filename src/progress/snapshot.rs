//! Loading counts without collecting per-module details or requesting data.
use crate::observation::Attempt;
use crate::{FluentCatalog, ModuleStatus, ModuleStore, Observation};
use std::collections::BTreeSet;

/// Latest attempts and usable snapshots across unique logical module paths.
///
/// `ready + loading + failed + unloaded == total`. Availability is independent:
/// a loading or failed same-locale reload may retain a usable last-good snapshot.
/// Counts describe modules, not byte or elapsed-time progress. Per-scope queries
/// include unrequested leaves, as do native group/leaf views. A native root view
/// counts current physical demand instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadingProgress<L> {
	/// Selected locale represented by this snapshot.
	pub locale: L,
	/// Number of unique logical modules being inspected.
	pub total: usize,
	/// Modules whose latest attempt succeeded.
	pub ready: usize,
	/// Modules whose latest attempt is loading.
	pub loading: usize,
	/// Modules whose latest attempt failed.
	pub failed: usize,
	/// Modules without a recorded attempt for this locale.
	pub unloaded: usize,
	/// Modules with a usable same-locale snapshot, including last-good data.
	pub available: usize,
}

impl<L> LoadingProgress<L> {
	fn empty(locale: L, total: usize) -> Self {
		Self {
			locale,
			total,
			ready: 0,
			loading: 0,
			failed: 0,
			unloaded: 0,
			available: 0,
		}
	}

	fn record(&mut self, attempt: Attempt<'_>) {
		match attempt.status {
			ModuleStatus::Ready => self.ready += 1,
			ModuleStatus::Loading => self.loading += 1,
			ModuleStatus::Failed(_) => self.failed += 1,
			ModuleStatus::Unloaded => self.unloaded += 1,
		}

		self.available += usize::from(attempt.usable);
	}
}

/// Passive scope queries always cover the whole schema, even for a new locale.
pub(crate) fn inspect<C: FluentCatalog, S: Observation<C>>(
	store: Option<&ModuleStore<C>>,
	locale: C::Locale,
) -> LoadingProgress<C::Locale> {
	let paths: BTreeSet<_> = S::paths().iter().copied().collect();
	let mut progress = LoadingProgress::empty(locale, paths.len());

	let Some(store) = store else {
		progress.unloaded = progress.total;
		return progress;
	};

	for path in paths {
		progress.record(store.attempt(path, S::VIEW));
	}

	progress
}

/// Native subscriptions count a path once across all its consumers.
pub(super) fn aggregate<C: FluentCatalog>(
	store: &ModuleStore<C>,
	paths: &BTreeSet<&'static str>,
) -> LoadingProgress<C::Locale> {
	let mut progress = LoadingProgress::empty(store.locale, paths.len());

	for path in paths {
		let view = C::SEPARATE_VIEW && store.view_demand.contains(path);
		let mut attempt = store.attempt(path, view);

		if view && store.full_demand.contains(path) {
			let full = store.attempt(path, false);
			attempt.usable &= full.usable;
			// A terminal error on one side does not finish the other side's I/O.
			attempt.status = match (attempt.status, full.status) {
				(ModuleStatus::Loading, _) | (_, ModuleStatus::Loading) => &ModuleStatus::Loading,
				(failed @ ModuleStatus::Failed(_), _) | (_, failed @ ModuleStatus::Failed(_)) => {
					failed
				}
				(ModuleStatus::Unloaded, _) | (_, ModuleStatus::Unloaded) => {
					&ModuleStatus::Unloaded
				}
				(ModuleStatus::Ready, ModuleStatus::Ready) => &ModuleStatus::Ready,
			};
		}

		progress.record(attempt);
	}

	progress
}
