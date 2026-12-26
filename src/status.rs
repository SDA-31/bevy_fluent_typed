//! Selected-language availability and the latest loading attempt.
use std::{error::Error, fmt, sync::Arc};

/// Operation that failed during a single module request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ModuleFailureStage {
	/// The source configuration does not match the compiled catalog.
	Source,
	/// An asset address could not be validated or constructed.
	Address,
	/// The source could not supply module bytes.
	Load,
	/// The checked parser rejected the module.
	Parse,
}

/// One failed attempt, shared by status snapshots and its rejection notification.
///
/// Clones compare equal. Separate attempts are distinct even if their error
/// messages match. Retaining a failure also retains the original error.
#[derive(Clone)]
pub struct ModuleFailure {
	stage: ModuleFailureStage,
	cause: Arc<dyn Error + Send + Sync>,
}

impl ModuleFailure {
	pub(crate) fn new(
		stage: ModuleFailureStage,
		cause: impl Into<Box<dyn Error + Send + Sync>>,
	) -> Self {
		Self {
			stage,
			cause: Arc::from(cause.into()),
		}
	}

	/// Operation that failed.
	pub fn stage(&self) -> ModuleFailureStage {
		self.stage
	}

	/// Borrow the original error for inspection or downcasting.
	/// String sources preserve their message only.
	pub fn as_error(&self) -> &(dyn Error + Send + Sync + 'static) {
		self.cause.as_ref()
	}
}

impl PartialEq for ModuleFailure {
	fn eq(&self, other: &Self) -> bool {
		Arc::ptr_eq(&self.cause, &other.cause)
	}
}

impl Eq for ModuleFailure {}

impl fmt::Debug for ModuleFailure {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		formatter
			.debug_struct("ModuleFailure")
			.field("stage", &self.stage)
			.finish_non_exhaustive()
	}
}

impl fmt::Display for ModuleFailure {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		fmt::Display::fmt(self.as_error(), formatter)
	}
}

/// Status of a module's latest request for the selected locale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModuleStatus {
	/// No current request needs the module.
	Unloaded,
	/// Loading or retrying. A previous valid same-locale snapshot may still exist.
	Loading,
	/// The latest candidate loaded successfully.
	Ready,
	/// The latest attempt failed; a previous valid same-locale snapshot may remain.
	Failed(ModuleFailure),
}

/// A typed scope is unavailable for the selected locale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleError {
	/// Selected language code.
	pub locale: String,
	/// First required logical leaf that is unavailable.
	pub path: &'static str,
	/// Its current request state.
	pub status: ModuleStatus,
}

impl fmt::Display for ModuleError {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		let ModuleStatus::Failed(failure) = &self.status else {
			return write!(
				formatter,
				"{}/{} is unavailable ({:?})",
				self.locale, self.path, self.status
			);
		};

		let operation = match failure.stage() {
			ModuleFailureStage::Source => "configure the source for",
			ModuleFailureStage::Address => "resolve the address for",
			ModuleFailureStage::Load => "read",
			ModuleFailureStage::Parse => "parse",
		};
		write!(
			formatter,
			"could not {operation} {}/{}",
			self.locale, self.path
		)
	}
}

impl Error for ModuleError {
	fn source(&self) -> Option<&(dyn Error + 'static)> {
		let ModuleStatus::Failed(failure) = &self.status else {
			return None;
		};

		Some(failure.as_error())
	}
}

/// Invalid module key supplied to [`crate::LocalizationPlugin::from_bytes`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ByteSourceError {
	/// The provider does not declare this language.
	UnknownLocale {
		/// Supplied language code.
		locale: String,
		/// Supplied logical module path.
		path: &'static str,
	},
	/// No compiled leaf has this path.
	UnknownPath {
		/// Supplied language code.
		locale: String,
		/// Unknown logical module path.
		path: &'static str,
	},
	/// The same language and path were supplied more than once.
	DuplicateModule {
		/// Repeated language code.
		locale: String,
		/// Repeated logical module path.
		path: &'static str,
	},
}

impl fmt::Display for ByteSourceError {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Self::UnknownLocale { locale, path } => {
				write!(formatter, "unknown locale {locale} for module {path}")
			}
			Self::UnknownPath { locale, path } => {
				write!(formatter, "unknown module path {path} for locale {locale}")
			}
			Self::DuplicateModule { locale, path } => {
				write!(formatter, "duplicate module {locale}/{path}")
			}
		}
	}
}

impl Error for ByteSourceError {}
