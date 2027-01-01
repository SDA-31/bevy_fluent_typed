//! Readiness is a property of each owner, even when two owners share a read.
use crate::state::BindingOwner;
use crate::{FluentCatalog, LoadingMode, Localization, ModuleError, ModuleStatus};

impl<C: FluentCatalog, M: LoadingMode> Localization<C, M> {
	fn checked_attempt(
		&self,
		locale: C::Locale,
		path: &'static str,
		view: bool,
		honor_retry: bool,
	) -> Result<bool, ModuleError> {
		let Some(store) = self.locale_store(locale) else {
			return Ok(false);
		};
		let attempt = store.attempt(path, view);
		let target = self
			.preparation
			.as_ref()
			.filter(|target| target.locale() == locale);

		if let Some(target) = target {
			if honor_retry && target.retry.contains(path) {
				return Ok(false);
			}

			if target.handoff_pending.contains(path) {
				return Ok(false);
			}
		}

		match attempt.status {
			ModuleStatus::Failed(_) => Err(ModuleError {
				locale: locale.as_ref().into(),
				path,
				status: attempt.status.clone(),
			}),
			ModuleStatus::Ready => Ok(attempt.usable),
			_ => Ok(false),
		}
	}

	fn full_ready(
		&self,
		locale: C::Locale,
		path: &'static str,
		honor_retry: bool,
	) -> Result<bool, ModuleError> {
		let result = self.checked_attempt(locale, path, false, honor_retry);

		if result.is_err()
			&& self.blocked(locale, path, false)
			&& let Some(&id) = self.store.leaves.get(path)
			&& let Some(other) = self.fallback(id).filter(|other| *other != locale)
		{
			return self.checked_attempt(other, path, false, honor_retry);
		}

		result
	}

	fn binding_ready(
		&self,
		binding: &BindingOwner<C::Locale>,
		base: C::Locale,
		transition: bool,
		honor_retry: bool,
	) -> Result<bool, ModuleError> {
		let mut ready = true;

		for &path in binding.paths {
			if transition && !self.follows(path) {
				continue;
			}

			let pin = self.store.leaves.get(path).and_then(|id| self.primary(*id));
			let locale = pin.unwrap_or(base);

			match self.checked_attempt(locale, path, true, honor_retry) {
				Ok(done) => ready &= done,
				Err(error) => {
					let Some(other) = self
						.reserve(binding, base)
						.filter(|_| self.blocked(locale, path, true))
					else {
						return Err(error);
					};

					// A label on a group repeats its entire computation in one language.
					let mut complete = true;
					for &leaf in binding.paths {
						complete &= self.checked_attempt(other, leaf, true, honor_retry)?;
					}

					return Ok(complete);
				}
			}
		}

		Ok(ready)
	}

	pub(super) fn target_ready(
		&self,
		target: &Self,
		honor_retry: bool,
	) -> Result<bool, ModuleError> {
		if target.locale() == self.locale() {
			return Ok(true);
		}

		let mut ready = true;

		for path in self.resource_paths() {
			if self.follows(path) {
				ready &= self.full_ready(target.locale(), path, honor_retry)?;
			}
		}

		for binding in &self.bindings {
			if binding.locale.is_none() && self.binding_enabled(binding) {
				ready &= self.binding_ready(binding, target.locale(), true, honor_retry)?;
			}
		}

		Ok(ready)
	}

	/// Hold a published branch while its new independent language is loading.
	pub(crate) fn advance_selection(&mut self) {
		if self.applied.revision == self.rules.revision {
			return;
		}

		let moving = |path: &str| {
			self.store.leaves.get(path).is_some_and(|id| {
				self.primary(*id).unwrap_or_else(|| self.locale())
					!= self.published_primary(*id).unwrap_or_else(|| self.locale())
			})
		};

		for path in self.resource_paths() {
			if !moving(path) || !self.selected_store().attempt(path, false).usable {
				continue;
			}

			let locale = self
				.primary(self.store.leaves[path])
				.unwrap_or_else(|| self.locale());

			if !matches!(self.full_ready(locale, path, true), Ok(true)) {
				return;
			}
		}

		for binding in &self.bindings {
			if binding.locale.is_some() || !self.binding_enabled(binding) {
				continue;
			}

			if binding
				.paths
				.iter()
				.any(|path| moving(path) && self.selected_store().attempt(path, true).usable)
				&& !matches!(
					self.binding_ready(binding, self.locale(), false, true),
					Ok(true)
				) {
				return;
			}
		}

		self.applied.clone_from(&self.rules);
		self.fixed_dirty = true;
	}
}
