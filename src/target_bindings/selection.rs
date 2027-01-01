//! Resolve one checked call and at most one complete retry, without borrowing the World.
use super::failure::OwnedStatus;
use crate::state::{LocaleSnapshot, LocaleSnapshots, SnapshotStamp};
use crate::{
	BindingFailure, FluentCatalog, FluentScope, LocalizationTarget, Localized, ModuleFailure, Msg,
	View,
};
use std::{collections::BTreeMap, sync::Arc};

pub(super) type Language<S> = <<S as FluentScope>::Catalog as FluentCatalog>::Locale;
type Blocker = (&'static str, ModuleFailure);

/// Shared by a whole adapter pass, including its deferred callbacks.
pub(super) struct Policy<L> {
	primary: L,
	fallback: Option<L>,
	blocked: Option<Blocker>,
	failures: Option<Arc<BTreeMap<String, Blocker>>>,
}

impl<L: Copy + Eq + AsRef<str>> Policy<L> {
	pub(super) fn new<S: FluentScope>(table: Option<&LocaleSnapshots<S>>) -> Self
	where
		S::Catalog: FluentCatalog<Locale = L>,
	{
		Self {
			primary: table
				.and_then(|t| t.primary)
				.unwrap_or_else(S::Catalog::default_locale),
			fallback: table.and_then(|t| t.fallback),
			blocked: table.and_then(|t| t.blocked.clone()),
			failures: table.map(|t| t.failures.clone()),
		}
	}

	fn failure(&self, language: L) -> Option<Blocker> {
		self.failures.as_ref()?.get(language.as_ref()).cloned()
	}

	pub(super) fn route<S: FluentScope, T: LocalizationTarget>(
		&self,
		binding: &Localized<T, S>,
		snapshots: Option<&[LocaleSnapshot<S>]>,
	) -> Route<L>
	where
		S::Catalog: FluentCatalog<Locale = L>,
	{
		let primary = binding.locale.unwrap_or(self.primary);
		let fallback = binding
			.fallback
			.unwrap_or(self.fallback)
			.filter(|l| *l != primary);
		let blocked = if binding.locale.is_none() && S::SEPARATE_VIEW {
			self.blocked.clone()
		} else {
			self.failure(primary)
		};
		let retry = fallback.and_then(|l| snapshots?.iter().find(|s| s.locale == l));
		Route {
			primary,
			blocked,
			fallback,
			retry: retry.map(|s| s.stamp),
			failed: fallback.and_then(|l| self.failure(l)),
		}
	}
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Route<L> {
	primary: L,
	blocked: Option<Blocker>,
	fallback: Option<L>,
	retry: Option<SnapshotStamp>,
	failed: Option<Blocker>,
}

#[derive(Clone)]
pub(super) struct Outcome<L> {
	pub(super) requested: L,
	pub(super) status: OwnedStatus<L>,
	pub(super) retain: Option<L>,
}

impl<L: Copy + Eq> Route<L> {
	/// A backup changing cannot invalidate a successful primary call.
	pub(super) fn changed(&self, previous: &Self, using_backup: bool) -> bool {
		self.primary != previous.primary
			|| self.blocked != previous.blocked
			|| self.fallback != previous.fallback
			|| using_backup && (self.retry != previous.retry || self.failed != previous.failed)
	}

	pub(super) fn format<S: FluentScope>(
		&self,
		message: &Msg<S>,
		selected: Option<&S::Limited>,
		snapshots: Option<&[LocaleSnapshot<S>]>,
		placeholder: &str,
	) -> (String, Outcome<L>)
	where
		S::Catalog: FluentCatalog<Locale = L>,
	{
		let mut result = Outcome {
			requested: self.primary,
			status: OwnedStatus::Waiting,
			retain: None,
		};
		let attempt = |locale, value: Option<&S::Limited>, blocked: &Option<Blocker>| {
			if let Some(value) = value {
				return Some(
					message
						.render_view(&View::from_limited(value))
						.map_err(|error| BindingFailure::Message { locale, error }),
				);
			}

			blocked.as_ref().map(|(path, error)| {
				Err(BindingFailure::Module {
					locale,
					path,
					error: error.clone(),
				})
			})
		};
		let cause = match attempt(self.primary, selected, &self.blocked) {
			None => return (placeholder.to_owned(), result),
			Some(Ok(text)) => {
				result.status = OwnedStatus::Ready {
					locale: self.primary,
					fallback_cause: None,
				};
				return (text, result);
			}
			Some(Err(cause)) => cause,
		};

		let Some(locale) = self.fallback else {
			result.status = OwnedStatus::Failed {
				failures: Arc::from([cause]),
			};
			return (placeholder.to_owned(), result);
		};

		result.retain = Some(locale);
		let backup = snapshots.and_then(|rows| rows.iter().find(|s| s.locale == locale));
		match attempt(locale, backup.map(|s| &s.value), &self.failed) {
			None => {}
			Some(Ok(text)) => {
				result.status = OwnedStatus::Ready {
					locale,
					fallback_cause: Some(Arc::new(cause)),
				};
				return (text, result);
			}
			Some(Err(error)) => {
				result.status = OwnedStatus::Failed {
					failures: Arc::from([cause, error]),
				};
			}
		}

		(placeholder.to_owned(), result)
	}
}
