//! Preserve the unsuccessful attempts behind a binding's current output.
use crate::bevy::{ecs as bevy_ecs, prelude::Entity};
use crate::{
	ExcludedMessage, Exclusion, FluentCatalog, FormatError, ModuleFailure, ModuleLoadError,
	SchemaError, fluent_typed::L10nError,
};
use std::{any::TypeId, error::Error, fmt, mem::discriminant, sync::Arc};

/// The final error for one language attempted by a binding.
#[non_exhaustive]
pub enum BindingFailure<L> {
	/// The binding's formatter returned an error after handling any intermediate calls.
	Message {
		/// Language passed to the formatter.
		locale: L,
		/// Original error, including exclusions detected at load time.
		error: FormatError,
	},
	/// A required module was unavailable before the formatter could run.
	Module {
		/// Language being loaded.
		locale: L,
		/// Logical FTL path of the blocking module.
		path: &'static str,
		/// The same failed attempt reported by the module.
		error: ModuleFailure,
	},
}

impl ModuleFailure {
	/// Find a Fluent failure in a provider's error chain, including generated load errors.
	/// A provider returning only a string retains its text through [`Self::as_error`].
	pub fn l10n_error(&self) -> Option<&L10nError> {
		let mut cause: &(dyn Error + 'static) = self.as_error();

		loop {
			if let Some(error) = cause.downcast_ref::<L10nError>() {
				return Some(error);
			}

			if let Some(error) = cause.downcast_ref::<ModuleLoadError>() {
				return error.l10n_error();
			}

			if let Some(error) = cause.downcast_ref::<FormatError>() {
				return error.l10n_error();
			}

			cause = cause.source()?;
		}
	}
}

impl<L> BindingFailure<L> {
	/// Language of this attempt.
	pub fn locale(&self) -> L
	where
		L: Copy,
	{
		match self {
			Self::Message { locale, .. } | Self::Module { locale, .. } => *locale,
		}
	}

	/// Borrow the original exclusion, Fluent failure or provider error for downcasting.
	pub fn as_error(&self) -> &(dyn Error + 'static) {
		match self {
			Self::Message { error, .. } => error.source().unwrap_or(error),
			Self::Module { error, .. } => error.as_error(),
		}
	}

	/// Borrow a Fluent error from the call or its validation and loading chain.
	pub fn l10n_error(&self) -> Option<&L10nError> {
		match self {
			Self::Message { error, .. } => error.l10n_error(),
			Self::Module { error, .. } => error.l10n_error(),
		}
	}
}

impl<L: fmt::Debug> fmt::Debug for BindingFailure<L> {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			// Debug for an upstream decoding error can contain the entire input buffer.
			Self::Message { locale, error } => f
				.debug_struct("Message")
				.field("locale", locale)
				.field("error", &format_args!("{error}"))
				.finish(),
			Self::Module {
				locale,
				path,
				error,
			} => f
				.debug_struct("Module")
				.field("locale", locale)
				.field("path", path)
				.field("error", error)
				.finish(),
		}
	}
}

impl<L: AsRef<str>> fmt::Display for BindingFailure<L> {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Self::Message { locale, error } => write!(f, "{}: {error}", locale.as_ref()),
			Self::Module {
				locale,
				path,
				error,
			} => write!(
				f,
				"{}/{path} ({:?}): {error}",
				locale.as_ref(),
				error.stage()
			),
		}
	}
}

impl<L: fmt::Debug + AsRef<str>> Error for BindingFailure<L> {
	fn source(&self) -> Option<&(dyn Error + 'static)> {
		Some(self.as_error())
	}
}

impl<L: PartialEq> PartialEq for BindingFailure<L> {
	fn eq(&self, other: &Self) -> bool {
		match (self, other) {
			(
				Self::Message { locale, error },
				Self::Message {
					locale: other,
					error: cause,
				},
			) => locale == other && same_call(error, cause),
			(
				Self::Module {
					locale,
					path,
					error,
				},
				Self::Module {
					locale: other,
					path: file,
					error: cause,
				},
			) => locale == other && path == file && error == cause,
			_ => false,
		}
	}
}

impl<L: Eq> Eq for BindingFailure<L> {}

fn same_call(left: &FormatError, right: &FormatError) -> bool {
	match (left, right) {
		(FormatError::Excluded(a), FormatError::Excluded(b)) => same_exclusion(a, b),
		(FormatError::Fluent(a), FormatError::Fluent(b)) => same_fluent(a, b),
		_ => discriminant(left) == discriminant(right),
	}
}

fn same_fluent(left: &L10nError, right: &L10nError) -> bool {
	use L10nError as E;

	match (left, right) {
		(E::MessageNotFound { id: a }, E::MessageNotFound { id: b })
		| (E::MessageHasNoValue { id: a }, E::MessageHasNoValue { id: b }) => a == b,
		(
			E::AttributeNotFound { id, attribute },
			E::AttributeNotFound {
				id: key,
				attribute: attr,
			},
		) => id == key && attribute == attr,
		(
			E::Format {
				id,
				attribute,
				errors,
			},
			E::Format {
				id: key,
				attribute: attr,
				errors: reasons,
			},
		) => id == key && attribute == attr && errors == reasons,
		(E::Validation { violations: a }, E::Validation { violations: b }) => a == b,
		_ => discriminant(left) == discriminant(right),
	}
}

// An exclusion may come from a reloaded file with different line positions,
// different unrelated errors, or the same causes in a different order.
fn same_exclusion(left: &ExcludedMessage, right: &ExcludedMessage) -> bool {
	if left.path != right.path
		|| left.key != right.key
		|| left.attribute != right.attribute
		|| left.issues().len() != right.issues().len()
	{
		return false;
	}

	if left
		.issues()
		.zip(right.issues())
		.all(|(a, b)| same_issue(a, b))
	{
		return true;
	}

	let mut unmatched: Vec<_> = right.issues().collect();

	for issue in left.issues() {
		let Some(index) = unmatched.iter().position(|other| same_issue(issue, other)) else {
			return false;
		};

		unmatched.swap_remove(index);
	}

	true
}

fn same_issue(left: &Exclusion, right: &Exclusion) -> bool {
	if left.key != right.key {
		return false;
	}

	match (&left.cause, &right.cause) {
		(ModuleLoadError::Upstream(a), ModuleLoadError::Upstream(b)) => same_fluent(a, b),
		(ModuleLoadError::Schema(a), ModuleLoadError::Schema(b)) => same_schema(a, b),
		_ => discriminant(&left.cause) == discriminant(&right.cause),
	}
}

fn same_schema(left: &SchemaError, right: &SchemaError) -> bool {
	match (left, right) {
		(SchemaError::Argument { problem: a, .. }, SchemaError::Argument { problem: b, .. }) => {
			a == b
		}
		(SchemaError::Mismatches(a), SchemaError::Mismatches(b)) => {
			a.len() == b.len()
				&& a.iter().zip(b).all(|(x, y)| {
					x.key == y.key
						&& x.missing_key == y.missing_key
						&& x.missing == y.missing
						&& x.unexpected
							.iter()
							.map(|item| &item.reference)
							.eq(y.unexpected.iter().map(|item| &item.reference))
				})
		}
		_ => left == right,
	}
}

/// The last published result of a binding. Failure details borrow the component.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingStatus<'a, L> {
	/// Waiting for the primary or fallback translation.
	Waiting,
	/// A successful call, including a successful empty string.
	Ready {
		/// Language that produced the result.
		locale: L,
		/// The primary failure when the fallback supplied the result.
		/// Use [`BindingFailure::locale`] to identify the failed language.
		fallback_cause: Option<&'a BindingFailure<L>>,
	},
	/// Every allowed language failed.
	Failed {
		/// One failure per language, in attempt order.
		failures: &'a [BindingFailure<L>],
	},
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) enum OwnedStatus<L> {
	#[default]
	Waiting,
	Ready {
		locale: L,
		fallback_cause: Option<Arc<BindingFailure<L>>>,
	},
	Failed {
		failures: Arc<[BindingFailure<L>]>,
	},
}

impl<L: Copy> OwnedStatus<L> {
	pub(crate) fn status(&self) -> BindingStatus<'_, L> {
		match self {
			Self::Waiting => BindingStatus::Waiting,
			Self::Ready {
				locale,
				fallback_cause,
			} => BindingStatus::Ready {
				locale: *locale,
				fallback_cause: fallback_cause.as_deref(),
			},
			Self::Failed { failures } => BindingStatus::Failed { failures },
		}
	}
}

/// First final failure or changed reasons for one binding on this entity.
#[cfg_attr(feature = "bevy-0-16", derive(crate::bevy::prelude::Event))]
#[cfg_attr(not(feature = "bevy-0-16"), derive(crate::bevy::prelude::Message))]
#[derive(Clone)]
pub struct BindingFailed<C: FluentCatalog> {
	/// Entity owning the binding.
	pub entity: Entity,
	/// Type of the output component.
	pub target: TypeId,
	/// Catalog scope requested by the binding.
	pub scope: TypeId,
	/// The attempts in [`BindingStatus::Failed`], in order. Call
	/// [`BindingFailure::l10n_error`] to inspect an underlying Fluent error.
	pub failures: Arc<[BindingFailure<C::Locale>]>,
}

/// Read binding failures through the selected Bevy backend's buffered event or message API.
pub type BindingFailedReader<'w, 's, C> =
	crate::compatibility::MessageReader<'w, 's, BindingFailed<C>>;

#[cfg(test)]
#[path = "tests/failures.rs"]
mod tests;
