//! Resolve language policy for each owner before combining physical reads.
use crate::{FluentCatalog, LoadingMode, Localization, ModuleStatus, ModuleStore};
use std::{any::TypeId, collections::BTreeSet};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct BindingOwner<L> {
	pub(crate) scope: TypeId,
	pub(crate) paths: &'static [&'static str],
	pub(crate) locale: Option<L>,
	pub(crate) fallback: Option<Option<L>>,
}

/// The working set for one physical language, including independent owners
/// that must survive a change in the role of this language.
pub(super) struct Reads<L> {
	pub(super) locale: L,
	pub(super) full: BTreeSet<&'static str>,
	pub(super) view: BTreeSet<&'static str>,
	pub(super) retained: BTreeSet<&'static str>,
}

impl<L: Copy + Eq> Reads<L> {
	fn add(reads: &mut Vec<Self>, locale: L, path: &'static str, view: bool, retained: bool) {
		let slot = if let Some(index) = reads.iter().position(|slot| slot.locale == locale) {
			&mut reads[index]
		} else {
			reads.push(Self {
				locale,
				full: BTreeSet::new(),
				view: BTreeSet::new(),
				retained: BTreeSet::new(),
			});
			reads.last_mut().expect("inserted language")
		};

		if view {
			slot.view.insert(path);
		} else {
			slot.full.insert(path);
		}

		if retained {
			slot.retained.insert(path);
		}
	}
}

impl<C: FluentCatalog, M: LoadingMode> Localization<C, M> {
	pub(crate) fn selected_store(&self) -> &ModuleStore<C> {
		self.projected.as_ref().unwrap_or(&self.store)
	}

	pub(crate) fn published_primary(&self, id: TypeId) -> Option<C::Locale> {
		self.ancestors(id).find_map(|id| self.applied.primary(id))
	}

	pub(crate) fn resource_paths(&self) -> BTreeSet<&'static str> {
		self.requested
			.values()
			.copied()
			.chain(self.leases.paths())
			.flatten()
			.copied()
			.chain(self.following_resources.iter().copied())
			.chain(self.desired.difference(&self.automatic).copied())
			.collect()
	}

	pub(crate) fn follows(&self, path: &str) -> bool {
		self.store
			.leaves
			.get(path)
			.is_none_or(|id| self.primary(*id).is_none())
	}

	pub(crate) fn following_paths(&self) -> std::sync::Arc<BTreeSet<&'static str>> {
		if self.rules.revision == 0 {
			return self.desired();
		}

		std::sync::Arc::new(
			self.desired
				.iter()
				.copied()
				.filter(|path| self.follows(path))
				.collect(),
		)
	}

	pub(crate) fn binding_enabled(&self, binding: &BindingOwner<C::Locale>) -> bool {
		M::AUTOMATIC || M::FULL || binding.paths.iter().all(|path| self.desired.contains(path))
	}

	pub(crate) fn blocked(&self, locale: C::Locale, path: &str, view: bool) -> bool {
		self.locale_store(locale).is_some_and(|store| {
			let attempt = store.attempt(path, view);
			matches!(attempt.status, ModuleStatus::Failed(_)) && !attempt.usable
		})
	}

	pub(crate) fn reserve(
		&self,
		binding: &BindingOwner<C::Locale>,
		base: C::Locale,
	) -> Option<C::Locale> {
		let primary = binding
			.locale
			.or_else(|| self.primary(binding.scope))
			.unwrap_or(base);
		binding
			.fallback
			.unwrap_or_else(|| self.fallback(binding.scope))
			.filter(|locale| *locale != primary)
	}

	pub(crate) fn full_reserve(&self, primary: C::Locale, path: &str) -> Option<C::Locale> {
		let id = self.store.leaves.get(path)?;
		let other = self.fallback(*id).filter(|other| *other != primary)?;
		let attempt = self.locale_store(primary)?.attempt(path, false);

		if attempt.usable {
			return None;
		}

		match attempt.status {
			ModuleStatus::Failed(_) => Some(other),
			ModuleStatus::Loading if self.reserves.get(path) == Some(&other) => Some(other),
			_ => None,
		}
	}

	fn require_full(&self, reads: &mut Vec<Reads<C::Locale>>, path: &'static str, base: C::Locale) {
		let Some(&id) = self.store.leaves.get(path) else {
			return;
		};
		let pin = self.primary(id);
		let locale = pin.unwrap_or(base);
		Reads::add(reads, locale, path, false, pin.is_some());

		if let Some(fallback) = self.full_reserve(locale, path) {
			Reads::add(reads, fallback, path, false, true);
		}

		// While a new scope choice is pending, retain its previous usable data.
		if base == self.locale() && self.applied.revision != self.rules.revision {
			let old = self.published_primary(id).unwrap_or(base);

			if old != locale && self.selected_store().attempt(path, false).usable {
				Reads::add(reads, old, path, false, true);
			}
		}
	}

	fn require_binding(
		&self,
		reads: &mut Vec<Reads<C::Locale>>,
		binding: &BindingOwner<C::Locale>,
		base: C::Locale,
	) {
		let mut blocked = false;

		for &path in binding.paths {
			let Some(&id) = self.store.leaves.get(path) else {
				continue;
			};
			let pin = binding.locale.or_else(|| self.primary(id));
			let locale = pin.unwrap_or(base);
			Reads::add(reads, locale, path, C::SEPARATE_VIEW, pin.is_some());
			blocked |= self.blocked(locale, path, true);

			if base == self.locale()
				&& binding.locale.is_none()
				&& self.applied.revision != self.rules.revision
			{
				let old = self.published_primary(id).unwrap_or(base);

				if old != locale && self.selected_store().attempt(path, true).usable {
					Reads::add(reads, old, path, C::SEPARATE_VIEW, true);
				}
			}
		}

		if blocked && let Some(fallback) = self.reserve(binding, base) {
			for &path in binding.paths {
				Reads::add(reads, fallback, path, C::SEPARATE_VIEW, true);
			}
		}
	}

	pub(super) fn reads(&self) -> Vec<Reads<C::Locale>> {
		let mut reads = Vec::new();

		for path in self.resource_paths() {
			self.require_full(&mut reads, path, self.locale());

			if let Some(target) = self.prepared_locale().filter(|_| self.follows(path)) {
				self.require_full(&mut reads, path, target);
			}
		}

		for binding in &self.bindings {
			if !self.binding_enabled(binding) {
				continue;
			}

			self.require_binding(&mut reads, binding, self.locale());

			if binding.locale.is_none()
				&& let Some(target) = self.prepared_locale()
				&& binding.paths.iter().any(|path| self.follows(path))
			{
				self.require_binding(&mut reads, binding, target);
			}
		}

		reads
	}
}
