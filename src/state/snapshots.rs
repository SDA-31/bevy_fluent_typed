//! Mode-independent ready snapshots used by the existing target updater.
use crate::bevy::{
	ecs as bevy_ecs,
	prelude::{Resource, World},
};
use crate::catalog::SharedScope;
use crate::{FluentCatalog, FluentScope};
use std::{collections::BTreeMap, num::NonZeroU64, sync::Arc};

/// Nonzero ready identity lets absent snapshots use no extra per-binding word.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct SnapshotStamp(NonZeroU64);

impl SnapshotStamp {
	/// Preserve every Bevy tick, including zero, while reserving zero for absence.
	pub(crate) fn from_change_tick(tick: u32) -> Self {
		Self(NonZeroU64::new(u64::from(tick) + 1).expect("shifted u32 tick is nonzero"))
	}
}

/// One immutable ready scope; identity changes only when its source snapshot changes.
#[derive(Clone)]
pub(crate) struct LocaleSnapshot<S: FluentScope> {
	pub(crate) locale: <S::Catalog as FluentCatalog>::Locale,
	pub(crate) value: S::Limited,
	pub(crate) stamp: SnapshotStamp,
	source: SharedScope,
}

type Failed = (&'static str, crate::ModuleFailure);

/// Keep the first blocker while its attempt is still current.
fn blocking(previous: Option<&Failed>, failures: Vec<Failed>) -> Option<Failed> {
	if let Some(previous) = previous.filter(|error| failures.contains(error)) {
		return Some(previous.clone());
	}

	failures.into_iter().next()
}

/// Read-only snapshot table independent of the provider's loading mode.
#[derive(Resource)]
pub(crate) struct LocaleSnapshots<S: FluentScope> {
	pub(crate) ready: Arc<Vec<LocaleSnapshot<S>>>,
	next: u64,
	pub(crate) primary: Option<<S::Catalog as FluentCatalog>::Locale>,
	pub(crate) fallback: Option<<S::Catalog as FluentCatalog>::Locale>,
	pub(crate) failures: Arc<BTreeMap<String, Failed>>,
	pub(crate) selected: Option<LocaleSnapshot<S>>,
	pub(crate) blocked: Option<Failed>,
}

impl<S: FluentScope> Default for LocaleSnapshots<S> {
	fn default() -> Self {
		Self {
			ready: Arc::default(),
			next: 0,
			primary: None,
			fallback: None,
			failures: Default::default(),
			selected: None,
			blocked: None,
		}
	}
}

impl<S: FluentScope> LocaleSnapshots<S> {
	/// Publication identity for the whole table, including removed entries.
	pub(crate) fn version(&self) -> u64 {
		self.next
	}

	pub(crate) fn configure(
		world: &mut World,
		primary: <S::Catalog as FluentCatalog>::Locale,
		fallback: Option<<S::Catalog as FluentCatalog>::Locale>,
		failures: BTreeMap<String, Vec<Failed>>,
	) {
		if !world.contains_resource::<Self>() {
			world.insert_resource(Self::default());
		}
		let mut table = world.resource_mut::<Self>();

		let failures = failures
			.into_iter()
			.filter_map(|(locale, attempts)| {
				blocking(table.failures.get(&locale), attempts).map(|error| (locale, error))
			})
			.collect::<BTreeMap<_, _>>();

		if table.primary != Some(primary)
			|| table.fallback != fallback
			|| *table.failures != failures
		{
			table.primary = Some(primary);
			table.fallback = fallback;
			table.failures = Arc::new(failures);
			table.next = table.next.wrapping_add(1).max(1);
		}
	}

	/// A following group can contain children pinned to other languages.
	pub(crate) fn publish_selected(
		world: &mut World,
		locale: <S::Catalog as FluentCatalog>::Locale,
		value: Option<&SharedScope>,
		failures: Vec<Failed>,
	) {
		let mut table = world.get_resource_or_insert_with(Self::default);
		let previous = table
			.blocked
			.as_ref()
			.filter(|_| table.primary == Some(locale));
		let blocked = blocking(previous, failures);
		let same = match (&table.selected, value) {
			(Some(old), Some(value)) => old.locale == locale && Arc::ptr_eq(&old.source, value),
			(None, None) => true,
			_ => false,
		};

		if same && blocked == table.blocked {
			return;
		}

		table.next = table.next.wrapping_add(1).max(1);
		table.blocked = blocked;
		table.selected = value.map(|source| LocaleSnapshot {
			locale,
			value: source
				.downcast_ref::<S::Limited>()
				.expect("selected checked scope")
				.clone(),
			stamp: SnapshotStamp(NonZeroU64::new(table.next).expect("publication is nonzero")),
			source: source.clone(),
		});
	}

	pub(crate) fn publish(
		world: &mut World,
		locale: <S::Catalog as FluentCatalog>::Locale,
		value: Option<&SharedScope>,
	) {
		let current = world.get_resource::<Self>().and_then(|table| {
			table
				.ready
				.iter()
				.find(|snapshot| snapshot.locale == locale)
		});
		let same = match (current, value) {
			(Some(current), Some(value)) => Arc::ptr_eq(&current.source, value),
			(None, None) => true,
			_ => false,
		};

		if same {
			return;
		}

		if !world.contains_resource::<Self>() {
			world.insert_resource(Self::default());
		}

		let mut table = world.resource_mut::<Self>();
		// Keep zero available for Option<SnapshotStamp>'s absent representation.
		table.next = table.next.wrapping_add(1).max(1);
		let stamp = SnapshotStamp(NonZeroU64::new(table.next).expect("publication is nonzero"));
		let rows = Arc::make_mut(&mut table.ready);
		rows.retain(|snapshot| snapshot.locale != locale);

		if let Some(value) = value {
			rows.push(LocaleSnapshot {
				locale,
				value: value
					.downcast_ref::<S::Limited>()
					.cloned()
					.unwrap_or_else(|| {
						value
							.downcast_ref::<S>()
							.expect("typed scope snapshot")
							.limit()
					}),
				stamp,
				source: value.clone(),
			});
		}
	}
}

#[cfg(test)]
#[path = "tests/snapshots.rs"]
mod tests;
