//! Checked calls on either kind of accepted catalog.
use crate::FluentScope;
use std::ops::Deref;

/// Borrow a catalog for one formatting attempt.
///
/// Generated scopes expose the same message arguments here as on the full
/// resource. Every message returns a result, including structured messages.
/// A partial file can therefore serve individual labels without exposing
/// unchecked methods for missing or incompatible translations.
pub struct View<'a, S: FluentScope> {
	calls: S::Checked<'a>,
}

impl<'a, S: FluentScope> View<'a, S> {
	/// Borrow a complete scope without requesting any translations.
	pub fn new(scope: &'a S) -> Self {
		Self {
			calls: scope.checked(),
		}
	}

	/// Borrow the checked side of a loader response.
	pub fn from_limited(scope: &'a S::Limited) -> Self {
		Self {
			calls: S::checked_limited(scope),
		}
	}
}

impl<'a, S: FluentScope> Deref for View<'a, S> {
	type Target = S::Checked<'a>;

	fn deref(&self) -> &Self::Target {
		&self.calls
	}
}
