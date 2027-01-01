//! Group the caller's current binding observations without retaining history.
use super::{BindingStatus, LocalizationTarget, Localized};
use crate::{FluentCatalog, FluentScope, bevy::prelude::Entity};
use std::any::TypeId;

/// A single fallback or final failure shared by one or more bindings.
#[derive(Debug)]
pub struct BindingGroup<'a, L> {
	/// Type of the output component.
	pub target: TypeId,
	/// Type of the catalog scope.
	pub scope: TypeId,
	/// Original language requested before any fallback.
	pub requested_locale: L,
	/// Current result, including the actual language and the relevant causes.
	pub status: BindingStatus<'a, L>,
	/// Entities in the order supplied by the caller.
	pub entities: Vec<Entity>,
}

/// Current groups in order of first observation, borrowing their failure details.
#[derive(Debug)]
pub struct BindingSummary<'a, L> {
	/// Only final failures and active fallbacks appear here.
	pub groups: Vec<BindingGroup<'a, L>>,
}

/// Summarize a query or any subset of entity and binding pairs.
///
/// Waiting and successful primary bindings contribute no group. Call
/// [`BindingSummary::extend`] to combine other target or scope types with the same
/// locale type. A fresh call reflects recovery and removal without a history scan.
pub fn binding_summary<'a, T: LocalizationTarget, S: FluentScope>(
	bindings: impl IntoIterator<Item = (Entity, &'a Localized<T, S>)>,
) -> BindingSummary<'a, <S::Catalog as FluentCatalog>::Locale> {
	let mut summary = BindingSummary { groups: Vec::new() };
	summary.extend(bindings);
	summary
}

impl<'a, L: Copy + Eq> BindingSummary<'a, L> {
	/// Include additional bindings, preserving their concrete target and scope.
	pub fn extend<T: LocalizationTarget, S: FluentScope>(
		&mut self,
		bindings: impl IntoIterator<Item = (Entity, &'a Localized<T, S>)>,
	) where
		S::Catalog: FluentCatalog<Locale = L>,
	{
		let target = TypeId::of::<T>();
		let scope = TypeId::of::<S>();

		for (entity, binding) in bindings {
			let Some(requested_locale) = binding.requested_locale() else {
				continue;
			};

			let status = binding.status();
			if matches!(
				status,
				BindingStatus::Waiting
					| BindingStatus::Ready {
						fallback_cause: None,
						..
					}
			) {
				continue;
			}

			let group = self.groups.iter_mut().find(|group| {
				group.target == target
					&& group.scope == scope
					&& group.requested_locale == requested_locale
					&& group.status == status
			});

			if let Some(group) = group {
				group.entities.push(entity);
			} else {
				self.groups.push(BindingGroup {
					target,
					scope,
					requested_locale,
					status,
					entities: vec![entity],
				});
			}
		}
	}
}
