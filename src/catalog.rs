//! Provider contracts for independently parsed leaves and complete typed scopes.
use crate::bevy::prelude::Resource;
use crate::{ModuleFailure, ModuleFailureStage, ModuleStore, ScopeRegistration};
use std::{
	any::{Any, TypeId},
	sync::Arc,
};

/// Type-erased immutable scope snapshot; typed descriptors restore its concrete resource type.
pub(crate) type SharedScope = Arc<dyn Any + Send + Sync>;

/// Result carried from parsing or acquisition to publication.
pub(crate) type Candidate = Result<SharedScope, ModuleFailure>;

/// Checked parser for one compiled leaf, retaining validation errors as ordinary failures.
pub(crate) type Parser<C> =
	dyn Fn(<C as FluentCatalog>::Locale, Vec<u8>) -> Candidate + Send + Sync;

/// A checked leaf parser associated with a logical FTL path.
pub struct Module<C: FluentCatalog> {
	/// Path below a language directory, e.g. `ui/menu.ftl`.
	pub path: &'static str,
	pub(crate) scope: TypeId,
	pub(crate) parse: Arc<Parser<C>>,
}

impl<C: FluentCatalog> Module<C> {
	/// Describe a leaf and its checked parser, without loading any source bytes.
	///
	/// The parser receives an owned buffer. File and callback loaders transfer it
	/// directly; shared or embedded input is copied once to keep its source reusable.
	pub fn new<S: FluentScope<Catalog = C>>(
		path: &'static str,
		parse: impl Fn(C::Locale, Vec<u8>) -> Result<S, String> + Send + Sync + 'static,
	) -> Self {
		Self::new_with_error::<S, String>(path, parse)
	}

	/// Describe a checked parser that retains its error for [`ModuleFailure::as_error`].
	/// Use [`Self::new`] for parsers returning strings or closures that always succeed.
	pub fn new_with_error<S: FluentScope<Catalog = C>, E>(
		path: &'static str,
		parse: impl Fn(C::Locale, Vec<u8>) -> Result<S, E> + Send + Sync + 'static,
	) -> Self
	where
		E: Into<Box<dyn std::error::Error + Send + Sync>>,
	{
		Self {
			path,
			scope: TypeId::of::<S>(),
			parse: Arc::new(move |locale, bytes| {
				parse(locale, bytes)
					.map(|value| Arc::new(value) as SharedScope)
					.map_err(|error| ModuleFailure::new(ModuleFailureStage::Parse, error))
			}),
		}
	}
}

/// One generated root, directory group or independently loadable leaf.
///
/// Providers are immutable snapshots. Cloning should share parsed resources;
/// generated scopes use `Arc`. Assembly must not read files or reparse Fluent.
pub trait FluentScope: Resource + Clone {
	/// Root provider owning this scope's locale and module schema.
	type Catalog: FluentCatalog;

	/// All logical leaves required to make this scope complete.
	fn module_paths() -> &'static [&'static str];

	/// Assemble a complete scope from ready children, or return `None`.
	/// Leaf implementations clone their existing value from `modules`.
	fn assemble(modules: &ModuleStore<Self::Catalog>) -> Option<Self>;
}

/// Root provider connecting compiled typed schemas to the Bevy runtime.
///
/// Generation is optional. Handwritten providers implement the same scope and
/// checked-leaf contracts. Sources are supplied separately as readable bytes, an
/// asynchronous loader, or an optional manifest.
pub trait FluentCatalog: FluentScope<Catalog = Self> {
	/// Stable compiled locale code; identifiers must be unique directory names.
	type Locale: Copy + Eq + Send + Sync + AsRef<str> + 'static;

	/// Typed navigation over the schema, including partially loaded trees.
	type Modules<'a>
	where
		Self: 'a;

	/// Languages included at build time, in stable order.
	fn locales() -> &'static [Self::Locale];

	/// Create an empty navigation view for a supported external locale.
	/// The default restricts handwritten providers to their declared languages.
	/// This hook must never perform I/O or retain a scope.
	fn external_view<'a>(_locale: Self::Locale) -> Option<Self::Modules<'a>> {
		None
	}

	/// Whether this provider can represent a locale, independently of installed files.
	fn accepts_locale(locale: Self::Locale) -> bool {
		Self::locales().contains(&locale) || Self::external_view(locale).is_some()
	}

	/// Startup language, present in `locales`.
	fn default_locale() -> Self::Locale;

	/// Locale whose annotations define the compiled schema.
	fn source_locale() -> Self::Locale {
		Self::default_locale()
	}

	/// Checked parsers for all unique logical leaves; no source bytes or I/O.
	fn modules() -> Vec<Module<Self>>;

	/// Root, groups and leaves, ordered with parents before their children.
	fn scopes() -> Vec<ScopeRegistration<Self>>;

	/// Construct the schema-navigation view without triggering loading.
	fn view(modules: &ModuleStore<Self>) -> Self::Modules<'_>;
}
