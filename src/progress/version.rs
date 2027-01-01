//! Borrowed controller versions and owned cache stamps shared by typed views.
use super::tracking::StoreVersion;
use crate::{FluentCatalog, LoadingMode, Localization};
use std::{collections::BTreeSet, sync::Arc};

/// Borrowed active/target controller state used to test cached progress stamps.
pub(super) struct Version<'a, L> {
	active: StoreView<'a, L>,
	preparation: Option<StoreView<'a, L>>,
}

/// Borrowed identity, demand and attempt state for one side of a locale transition.
struct StoreView<'a, L> {
	store: &'a StoreVersion,
	locale: L,
	desired: &'a Arc<BTreeSet<&'static str>>,
	data_revision: u64,
	selected_revision: u64,
	pending: usize,
	retry: u64,
	handoff: bool,
	automatic: bool,
	scheduled: bool,
}

impl<'a, L: Copy + Eq> Version<'a, L> {
	pub(super) fn new<C: FluentCatalog<Locale = L>, M: LoadingMode>(
		state: &'a Localization<C, M>,
	) -> Self {
		Self {
			active: StoreView::new(state),
			preparation: state.preparation.as_deref().map(StoreView::new),
		}
	}
}

impl<'a, L: Copy + Eq> StoreView<'a, L> {
	fn new<C: FluentCatalog<Locale = L>, M: LoadingMode>(state: &'a Localization<C, M>) -> Self {
		let handoff = !state.handoff_pending.is_empty();

		Self {
			store: &state.store.progress_version,
			locale: state.locale(),
			desired: state.progress_desired(),
			data_revision: state.store.revision,
			selected_revision: state.selected_store().revision,
			pending: state.pending,
			retry: state.retry.revision,
			handoff,
			automatic: state.switch_when_ready,
			scheduled: state.commit_requested,
		}
	}
}

/// Owned comparison stamp retained by one progress view between publications.
pub(super) struct Stamp<L> {
	active: StoreStamp<L>,
	preparation: Option<StoreStamp<L>>,
}

/// Owned store/demand identities and scalar attempt state, allowing comparisons
/// without rescanning module statuses or copying the desired-path set.
struct StoreStamp<L> {
	identity: Arc<()>,
	revision: u64,
	locale: L,
	desired: Arc<BTreeSet<&'static str>>,
	data_revision: u64,
	selected_revision: u64,
	pending: usize,
	retry: u64,
	handoff: bool,
	automatic: bool,
	scheduled: bool,
}

impl<L: Copy + Eq> Stamp<L> {
	pub(super) fn new(version: &Version<'_, L>) -> Self {
		Self {
			active: StoreStamp::new(&version.active),
			preparation: version.preparation.as_ref().map(StoreStamp::new),
		}
	}

	pub(super) fn same_mode(&self, other: &Self) -> bool {
		self.preparation.as_ref().map(|target| target.automatic)
			== other.preparation.as_ref().map(|target| target.automatic)
	}

	pub(super) fn matches(&self, version: &Version<'_, L>) -> bool {
		self.active.matches(&version.active)
			&& match (&self.preparation, &version.preparation) {
				(Some(stamp), Some(target)) => stamp.matches(target),
				(None, None) => true,
				_ => false,
			}
	}
}

impl<L: Copy + Eq> StoreStamp<L> {
	fn new(view: &StoreView<'_, L>) -> Self {
		Self {
			identity: view
				.store
				.identity
				.as_ref()
				.expect("tracker enabled this store")
				.clone(),
			revision: view.store.revision,
			locale: view.locale,
			desired: view.desired.clone(),
			data_revision: view.data_revision,
			selected_revision: view.selected_revision,
			pending: view.pending,
			retry: view.retry,
			handoff: view.handoff,
			automatic: view.automatic,
			scheduled: view.scheduled,
		}
	}

	fn matches(&self, view: &StoreView<'_, L>) -> bool {
		view.store
			.identity
			.as_ref()
			.is_some_and(|identity| Arc::ptr_eq(&self.identity, identity))
			&& self.revision == view.store.revision
			&& self.locale == view.locale
			&& Arc::ptr_eq(&self.desired, view.desired)
			&& self.data_revision == view.data_revision
			&& self.selected_revision == view.selected_revision
			&& self.pending == view.pending
			&& self.retry == view.retry
			&& self.handoff == view.handoff
			&& self.automatic == view.automatic
			&& self.scheduled == view.scheduled
	}
}
