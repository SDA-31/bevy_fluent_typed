#![cfg_attr(feature = "runtime", doc = include_str!("../docs/quickstart.md"))]
#![cfg_attr(
	feature = "runtime",
	doc = r#"
# Runtime API

- Start with [`LocalizationPlugin`]. Choose [`Lazy`] for automatic loading,
  [`Full`] to retain the whole catalog or [`Manual`] for explicit requests.
- Attach [`Localized`] to a text entity or reuse a [`Msg`] across bindings.
  Generated formatters borrow a [`View`] and return a [`Result`].
  [`Localized::with_locale`] pins one binding to a specific language.
  [`Localized::with_fallback_locale`] retries the whole formatter once.
- Use [`Localized::status`] to see which language supplied a label.
  [`binding_summary`] groups current failures and successful retries.
  [`BindingFailedReader`] reports new or changed final failures.
- Call [`Localization::set_locale`] to switch automatically. To wait for an
  animation, [prepare the language](Localization::prepare_locale) and
  [confirm the switch](Localization::commit_locale) when both are ready.
- Track loading with [`LocalizationProgressPlugin`] or inspect a failed
  request with [`ModuleFailure`]. A generated label can use a partial
  file before a complete resource is available. Compare the two with
  [`Localization::status`] on `View<Menu>` and `Menu` respectively.
- Read `descriptor.info` as a [`MessageInfo`] to inspect [`ArgumentInfo`]
  and [`ElementInfo`]. A [`SchemaMismatch`] can point to the same metadata.
- Pass `texts::manifest()` for installed files or `texts::embed_manifest!()`
  for bundled files. Both use the compiled configuration. Enable `manifest`
  if your application also parses TOML at runtime.
"#
)]
#![cfg_attr(
	feature = "runtime",
	doc = "- See [`translations!`] for the generated module and embedding options."
)]
#![cfg_attr(
	feature = "build",
	doc = r#"
# Build API

Generate Bevy resources and typed accessors from Fluent files. In
`[build-dependencies]`, disable defaults and enable only `build`.
Cargo can then run the generator without compiling Bevy for the build script.

| In your build script | Use |
| --- | --- |
| Report errors to Cargo | Return [`build()`] from `main`. |
| Change settings for a single build | Pass [`CatalogBuildOptions`] to [`build_with_options()`]. |
| Generate a Rust source file | Set [`CatalogBuildOptions::with_output_file_path`]. |
| Package translations | Pass [`FtlOutputOptions`] to [`CatalogBuildOptions::with_ftl_output`]. |
| Handle errors yourself | Call [`try_build()`] and inspect [`BuildError`] or its [`CatalogReport`]. |
| Specify the package and output directories | Read [`Settings::from_manifest`] and call [`generate()`]. |

See [`build_with_options()`] for a build script that writes an FTL bundle.
Use [`try_build_with_options()`] to handle generation errors yourself.
"#
)]
// Keep the guide examples in doctests without appending entire guides to the crate page.
#![cfg_attr(all(feature = "runtime", doctest), doc = include_str!("../docs/runtime.md"))]
#![cfg_attr(all(feature = "runtime", doctest), doc = include_str!("../docs/asset-sources.md"))]
#![cfg_attr(all(feature = "runtime", doctest), doc = include_str!("../docs/formatting.md"))]
#![cfg_attr(all(feature = "runtime", doctest), doc = include_str!("../docs/bsn.md"))]
#![cfg_attr(all(feature = "runtime", doctest), doc = include_str!("../docs/bindings.md"))]
#![cfg_attr(all(feature = "build", doctest), doc = include_str!("../docs/build.md"))]
#![warn(missing_docs)]

#[cfg(all(
	not(any(
		feature = "bevy-0-16",
		feature = "bevy-0-17",
		feature = "bevy-0-18",
		feature = "bevy-0-19",
		feature = "bevy-0-20"
	)),
	any(not(feature = "build"), feature = "runtime", feature = "watch")
))]
compile_error!(
	"select one Bevy backend: bevy-0-16, bevy-0-17, bevy-0-18, bevy-0-19 or bevy-0-20 (default)"
);

#[cfg(any(
	all(
		feature = "bevy-0-16",
		any(feature = "bevy-0-17", feature = "bevy-0-18", feature = "bevy-0-19")
	),
	all(feature = "bevy-0-17", feature = "bevy-0-18"),
	all(feature = "bevy-0-17", feature = "bevy-0-19"),
	all(feature = "bevy-0-18", feature = "bevy-0-19"),
	all(
		feature = "bevy-0-20",
		any(
			feature = "bevy-0-16",
			feature = "bevy-0-17",
			feature = "bevy-0-18",
			feature = "bevy-0-19"
		)
	),
))]
compile_error!(
	"Bevy backends are mutually exclusive; disable default features to select another backend"
);

#[cfg(feature = "runtime")]
mod addresses;
#[cfg(feature = "runtime")]
mod assets;
#[cfg(feature = "runtime")]
mod bindings;
#[cfg(feature = "runtime")]
mod bytes;
#[cfg(feature = "runtime")]
mod cache_policy;
#[cfg(feature = "runtime")]
mod catalog;
#[cfg(feature = "runtime")]
mod commands;
#[cfg(feature = "runtime")]
mod compatibility;
#[cfg(feature = "runtime")]
mod demand;
#[cfg(feature = "build")]
mod generation;
#[cfg(feature = "runtime")]
mod leases;
#[cfg(any(feature = "bevy-0-16", feature = "bevy-0-17"))]
mod legacy_systems;
#[cfg(feature = "runtime")]
mod loading;
#[cfg(feature = "runtime")]
mod message;
#[cfg(feature = "runtime")]
mod mode;
#[cfg(feature = "runtime")]
mod observation;
#[cfg(feature = "runtime")]
mod passive;
#[cfg(feature = "runtime")]
mod plugin;
#[cfg(feature = "runtime")]
mod preparation;
#[cfg(feature = "runtime")]
mod progress;
#[cfg(feature = "runtime")]
mod registration;
#[cfg(feature = "runtime")]
mod resources;
#[cfg(any(feature = "bevy-0-18", feature = "bevy-0-19", feature = "bevy-0-20"))]
mod scheduling;
#[cfg(feature = "runtime")]
mod scope;
#[cfg(feature = "runtime")]
mod state;
#[cfg(feature = "runtime")]
mod status;
#[cfg(feature = "runtime")]
mod target_bindings;

#[cfg(feature = "runtime")]
mod macros;

/// Explicit build-script generation and configuration, without an engine backend.
#[cfg(feature = "build")]
pub use generation::{build, build_with_options, generate, try_build, try_build_with_options};

/// Generator settings and diagnostics for explicit build frontends.
#[cfg(feature = "build")]
pub use fluent_typed_codegen::{
	BuildError, CatalogBuildOptions, CatalogReport, FtlOutputOptions, IoOperation, ModuleMismatch,
	NameError, NameOwner, Settings, SyntaxNode, UpstreamShapeError,
};

/// Metadata shared by generated descriptors and catalog diagnostics.
#[cfg(any(feature = "runtime", feature = "build"))]
pub use fluent_typed_codegen::{
	ArgumentInfo, ArgumentKind, ElementInfo, Exclusion, MessageInfo, ModuleLoadError,
	PartialReport, SchemaError, SchemaMismatch, UnexpectedReference,
};

/// Matching Fluent syntax and runtime types for parser and formatting errors.
#[cfg(any(feature = "runtime", feature = "build"))]
pub use fluent_typed_codegen::{fluent_syntax, fluent_typed};

#[cfg(feature = "runtime")]
pub use bytes::{LoaderFailure, LoaderRegistrationError, ModuleLoaderFn, partial};
#[cfg(feature = "runtime")]
pub use cache_policy::CachePolicy;
#[cfg(feature = "runtime")]
pub use catalog::{FluentCatalog, FluentScope, Module};
#[cfg(feature = "runtime")]
#[doc(hidden)]
pub use commands::CommandSpelling as __CommandSpelling;
#[cfg(feature = "runtime")]
pub use commands::{ScopeCommand, ScopeCommands};
#[cfg(any(feature = "runtime", feature = "build"))]
#[doc(hidden)]
pub use fluent_typed_codegen as __fluent_codegen;

/// File and embedded source contracts shared by build tools and applications.
#[cfg(any(feature = "runtime", feature = "build"))]
pub use fluent_typed_codegen::{
	CatalogConfig, ConfigError, ConfigField, FieldError, LocalizationManifest, ManifestError,
	PathError, PathOrigin,
};
#[cfg(feature = "runtime")]
pub use fluent_typed_codegen::{ExcludedMessage, FormatError};
#[cfg(feature = "runtime")]
pub use leases::ModuleLease;
#[cfg(any(feature = "bevy-0-16", feature = "bevy-0-17"))]
pub use legacy_systems::{IntoLocalizedSystems, LocalizationAppExt, localized};
#[cfg(feature = "runtime")]
#[allow(
	deprecated,
	reason = "Re-export the compatibility alias for existing consumers"
)]
pub use message::Message;
#[cfg(feature = "runtime")]
pub use message::{CatalogUpdate, CatalogUpdateReader, Msg, ReloadCatalogs, UpdateTarget, View};
#[cfg(feature = "runtime")]
pub use mode::{Full, Lazy, LoadingMode, Manual};
#[cfg(feature = "runtime")]
pub use observation::Observation;
#[cfg(feature = "runtime")]
pub use passive::PassiveCatalog;
#[cfg(feature = "runtime")]
pub use plugin::{LocalizationAccessibilitySet, LocalizationPlugin, LocalizationSystems};
#[cfg(feature = "runtime")]
pub use preparation::{CommitLocaleError, PreparationStatus};
#[cfg(feature = "runtime")]
pub use progress::ModuleDiagnostic;
#[cfg(feature = "runtime")]
pub use progress::{LoadingProgress, LocalizationProgress, LocalizationProgressPlugin};
#[cfg(feature = "runtime")]
pub use registration::LocalizationRegistrationError;
#[cfg(any(feature = "bevy-0-18", feature = "bevy-0-19", feature = "bevy-0-20"))]
pub use scheduling::{LocalizationStartupPlugin, StartupStrategy};
#[cfg(feature = "runtime")]
pub use scope::{ModuleStore, ScopeRegistration};
#[cfg(feature = "runtime")]
pub use state::{LocaleAccess, LocaleAccessMut, Localization};
#[cfg(feature = "runtime")]
pub use status::{ByteSourceError, ModuleError, ModuleFailure, ModuleFailureStage, ModuleStatus};
#[cfg(feature = "runtime")]
pub use target_bindings::{
	BindingFailed, BindingFailedReader, BindingFailure, BindingGroup, BindingStatus,
	BindingSummary, LocalizationTarget, LocalizationUpdate, Localized, TargetItem, TargetReadItem,
	TargetUpdatePhase, UpdateResult, binding_summary,
};

/// The selected Bevy backend, also used by generated resource implementations.
#[cfg(feature = "bevy-0-20")]
#[doc(hidden)]
pub use bevy_0_20 as bevy;

#[cfg(all(feature = "bevy-0-19", not(feature = "bevy-0-20")))]
#[doc(hidden)]
pub use bevy_0_19 as bevy;

#[cfg(all(
	feature = "bevy-0-18",
	not(any(feature = "bevy-0-19", feature = "bevy-0-20"))
))]
#[doc(hidden)]
pub use bevy_0_18 as bevy;

#[cfg(all(
	feature = "bevy-0-17",
	not(any(feature = "bevy-0-18", feature = "bevy-0-19", feature = "bevy-0-20"))
))]
#[doc(hidden)]
pub use bevy_0_17 as bevy;

#[cfg(all(
	feature = "bevy-0-16",
	not(any(
		feature = "bevy-0-17",
		feature = "bevy-0-18",
		feature = "bevy-0-19",
		feature = "bevy-0-20"
	))
))]
#[doc(hidden)]
pub use bevy_0_16 as bevy;

#[cfg(all(test, feature = "runtime"))]
mod tests;
