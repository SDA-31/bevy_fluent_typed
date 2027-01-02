//! Public mode selection and scheduling for independently loaded scopes.
#[cfg(not(feature = "bevy-0-16"))]
use crate::bevy::asset::AssetTrackingSystems;
#[cfg(feature = "bevy-0-16")]
use crate::bevy::asset::TrackAssets as AssetTrackingSystems;

use crate::bevy::prelude::AssetApp;
use crate::bevy::{
	ecs as bevy_ecs,
	prelude::{App, IntoScheduleConfigs, Plugin, PostUpdate, PreUpdate, SystemSet},
};
use crate::{
	ByteSourceError, FluentCatalog, FluentScope, Lazy, LoaderRegistrationError, LoadingMode,
	Localization, ModuleLoaderFn,
	bytes::{self, ByteLoader, ByteSource},
	cache_policy::{CachePolicy, ProviderCachePolicy},
	compatibility, demand,
	loading::reload_catalogs,
	registration::{self, RegistrationSite},
	resources,
};

use crate::{
	LocalizationManifest, Manual,
	assets::{
		ModuleAsset, ModuleLoader, PreparationAttempts, PreparedModuleAsset, PreparedModuleLoader,
	},
	loading::{CatalogSource, reconcile, report_failures},
};
use std::{
	any::{TypeId, type_name},
	collections::{HashMap, HashSet},
	fmt,
	marker::PhantomData,
	panic::Location,
	sync::Arc,
};

/// Ordering boundaries for localization consumers.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LocalizationSystems {
	/// PreUpdate: handle requests/completions and publish ready resources.
	Publish,
	/// PostUpdate: refresh text after publication and before engine text layout.
	Refresh,
	/// Opt-in progress tracking after publication in PreUpdate and refresh in PostUpdate.
	Progress,
}

/// PostUpdate boundary for semantic targets, separate from the native text refresh.
/// Runs after `LocalizationSystems::Refresh` and UI post-layout on every backend.
/// On Bevy 0.19/0.20 it also precedes accessibility export.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LocalizationAccessibilitySet;

/// Configured acquisition source; constructing it performs no I/O.
enum Source<C: FluentCatalog> {
	Manifest(LocalizationManifest),
	Bytes(ByteLoader<C>),
}

/// Install typed catalog resources and update translated components in a Bevy app.
///
/// # Choose a source
///
/// Pass `texts::manifest()` for files or `texts::embed_manifest!()` for
/// embedded translations to [`Self::new`]. Neither path parses TOML.
/// Install `AssetPlugin` first. Both forms use the manifest's default language.
///
/// With `MinimalPlugins`, [`Self::from_bytes`] retains application-owned bytes
/// and [`Self::from_loader`] fetches them on demand. These sources start with
/// [`FluentCatalog::default_locale`]. An existing [`Localization`] resource for
/// this catalog and loading mode takes precedence over the source default.
/// Constructing the plugin performs no I/O.
///
/// # Choose a mode
///
/// - [`Lazy`] loads the scopes used by inserted [`crate::Localized`] bindings
///   and catalog readers. You can also retain a scope explicitly.
/// - [`crate::Full`] requests every module in the selected language.
/// - [`crate::Manual`] waits for the application to request scopes.
///
/// Register one plugin per root catalog type. Multiple sources for the
/// same root conflict, even when they contain disjoint modules. Call
/// [`Self::validate_registration`] to detect a conflict before `add_plugins`
/// would panic. The error identifies both plugins, their call sites and
/// the affected modules.
///
/// # System readiness
///
/// On Bevy 0.18–0.20, register a system with `add_systems` and take
/// `Res<Hud>` to wait for the HUD. Deferred startup runs independent steps
/// once while the reader, its dependents and later startup phases wait.
/// Frame updates continue. Guard systems that depend on other resources
/// created by unfinished startup work.
///
/// `LocalizationStartupPlugin` selects the startup policy before the first
/// app update. Add it before or after this plugin. Without an explicit
/// policy the shared coordinator defaults to `Deferred`. Choose `Native`
/// for stock Bevy startup. Register custom schedules before an app update
/// and let that update discover them before running them manually.
/// Later updates discover new systems. Already initialized systems keep
/// their existing behavior.
///
#[cfg_attr(
	any(feature = "bevy-0-16", feature = "bevy-0-17"),
	doc = "Use [`crate::LocalizationAppExt`] for direct catalog parameters on Bevy 0.16.1 and 0.17.
With native registration on these versions, the application manages loading and readiness."
)]
///
/// On Bevy 0.18–0.20, `Option<Res<Hud>>` normally waits for the HUD just like
/// `Res<Hud>`. In [`Lazy`] both request the HUD. In [`crate::Manual`] the
/// application must request it first. With `StartupStrategy::Native`, startup
/// systems neither request nor wait for catalogs. An optional read can return
/// `None` on its only run. Recurring systems keep their usual behavior.
///
/// To observe a catalog without loading it, use `Option<PassiveCatalog<Hud>>`
/// or inspect the world. See [`crate::PassiveCatalog`] for details.
pub struct LocalizationPlugin<C: FluentCatalog, M: LoadingMode = Lazy> {
	source: Source<C>,
	cache_policy: CachePolicy,
	created_at: &'static Location<'static>,
	marker: PhantomData<fn() -> (C, M)>,
}

impl<C: FluentCatalog, M: LoadingMode> fmt::Debug for LocalizationPlugin<C, M> {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		let source = match &self.source {
			Source::Manifest(_) => "manifest",
			Source::Bytes(_) => "bytes",
		};

		formatter
			.debug_struct("LocalizationPlugin")
			.field("catalog", &type_name::<C>())
			.field("mode", &type_name::<M>())
			.field("source", &source)
			.field("cache_policy", &self.cache_policy)
			.finish_non_exhaustive()
	}
}

impl<C: FluentCatalog, M: LoadingMode> LocalizationPlugin<C, M> {
	/// Check whether another plugin already owns this root catalog type.
	///
	/// This uses only schema metadata. It does not inspect sources, read bytes,
	/// compare languages, initialize resources or install systems. Every plugin
	/// claims its complete root, including leaves absent from its source.
	/// Distinct root Rust types remain independent namespaces.
	///
	/// This is a non-mutating check, not a reservation: adding another plugin
	/// afterward can change the result. Ordinary Bevy `add_plugins` repeats the
	/// same check automatically and panics with the formatted error on conflict.
	///
	/// # Errors
	/// Returns [`crate::LocalizationRegistrationError`] when this root is already
	/// registered, including when loading modes differ.
	pub fn validate_registration(
		&self,
		app: &App,
	) -> Result<(), crate::LocalizationRegistrationError> {
		registration::validate::<C>(app, self.registration_site())
	}

	fn registration_site(&self) -> RegistrationSite {
		RegistrationSite {
			plugin: type_name::<Self>(),
			created_at: self.created_at,
		}
	}

	/// Select formatted-output caching for every scope owned by this provider.
	///
	/// The default [`CachePolicy::Rendered`] repairs targets without formatting
	/// again. [`CachePolicy::None`] retains tracking metadata but no output String.
	/// Built-in text and semantic targets format when needed. Custom adapters
	/// request text lazily; under None, apply-only adapters format each refresh
	/// when they read text.
	/// Loading mode and other providers are unaffected. Select before adding the plugin.
	#[must_use = "add the returned plugin to the app to apply this cache policy"]
	pub fn with_cache_policy(mut self, policy: CachePolicy) -> Self {
		self.cache_policy = policy;
		self
	}

	/// Use a file or embedded manifest with the selected loading mode.
	///
	/// To embed all languages, pass the embedded source to the plugin.
	///
	/// ```ignore
	/// let source = texts::embed_manifest!();
	/// let plugin = LocalizationPlugin::<texts::Translations>::new(source);
	/// ```
	///
	/// For files, pass `texts::manifest()` to resolve the package translation
	/// directory relative to Bevy's asset root. For a different installation
	/// layout, processed assets or a named source, supply an explicit
	/// path with [`LocalizationManifest::from_config`]. To fetch bytes on
	/// demand without a manifest, use [`Self::from_loader`].
	#[track_caller]
	pub fn new(manifest: LocalizationManifest) -> Self {
		Self {
			source: Source::Manifest(manifest),
			cache_policy: CachePolicy::default(),
			created_at: Location::caller(),
			marker: PhantomData,
		}
	}

	/// Retain readable module bytes, parsing only modules requested by the loading mode.
	/// Default Lazy waits for inserted bindings or required-resource consumers.
	/// Each tuple contains a supported locale, a logical leaf path (e.g. `Hud::PATH`)
	/// and owned bytes. The provider's default locale is selected initially.
	/// Missing modules fail when requested. Retained buffers survive `unload`;
	/// use [`Self::from_loader`] to retrieve and release source buffers on demand.
	///
	/// # Errors
	/// Rejects unknown locales, unknown leaf paths and duplicate `(locale, path)` keys.
	#[track_caller]
	pub fn from_bytes<B>(
		modules: impl IntoIterator<Item = (C::Locale, &'static str, B)>,
	) -> Result<Self, ByteSourceError>
	where
		B: Into<Arc<[u8]>>,
	{
		Self::retained_bytes(modules, false)
	}

	/// Keep a byte set and allow partial acceptance for this source only.
	///
	/// # Errors
	/// Uses the same locale, path and duplicate checks as [`Self::from_bytes`].
	#[track_caller]
	pub fn from_bytes_partial<B>(
		modules: impl IntoIterator<Item = (C::Locale, &'static str, B)>,
	) -> Result<Self, ByteSourceError>
	where
		B: Into<Arc<[u8]>>,
	{
		Self::retained_bytes(modules, true)
	}

	#[track_caller]
	fn retained_bytes<B>(
		modules: impl IntoIterator<Item = (C::Locale, &'static str, B)>,
		partial: bool,
	) -> Result<Self, ByteSourceError>
	where
		B: Into<Arc<[u8]>>,
	{
		let known: HashSet<_> = C::modules().into_iter().map(|module| module.path).collect();
		let mut sources = HashMap::new();

		for (locale, path, bytes) in modules {
			let code = locale.as_ref();

			if !C::accepts_locale(locale) {
				return Err(ByteSourceError::UnknownLocale {
					locale: code.to_owned(),
					path,
				});
			}

			if !known.contains(path) {
				return Err(ByteSourceError::UnknownPath {
					locale: code.to_owned(),
					path,
				});
			}

			if sources
				.insert((code.to_owned(), path), bytes.into())
				.is_some()
			{
				return Err(ByteSourceError::DuplicateModule {
					locale: code.to_owned(),
					path,
				});
			}
		}

		let load = move |locale: C::Locale, path: &'static str| {
			let bytes = sources
				.get(&(locale.as_ref().to_owned(), path))
				.map(|bytes: &Arc<[u8]>| bytes.as_ref().to_vec())
				.ok_or_else(|| format!("missing module {}/{path}", locale.as_ref()));
			std::future::ready(bytes)
		};

		if partial {
			Ok(Self::from_loader(bytes::partial(load)))
		} else {
			Ok(Self::from_loader(load))
		}
	}

	/// Retrieve readable bytes asynchronously for each requested locale and leaf.
	/// Works with generated or handwritten providers, without a runtime manifest.
	/// The provider's default locale is selected initially; a preinserted
	/// [`Localization<C, M>`] may select another supported locale.
	///
	/// The callback and checked parser run on Bevy's I/O task pool. Results convert
	/// through `Into<Vec<u8>>`: `Vec<u8>` and `String` transfer their allocation;
	/// slices are copied. The checked parser receives that owned buffer.
	/// Callback futures must be nonblocking: single-threaded backends may poll
	/// them on the main thread. An async function does not make blocking I/O safe.
	/// Futures requiring a specific executor must be integrated by the application.
	///
	/// Errors are retained for [`crate::ModuleFailure::as_error`]. Strings keep
	/// their text. Convert display-only diagnostics to strings in the callback.
	///
	/// Unload and locale changes discard obsolete results. External I/O may continue;
	/// older Bevy wasm task pools do not cancel the underlying future on task drop.
	/// Requests are serialized per active leaf, retries coalesce, and a failed
	/// reload retains the last good same-locale snapshot. Each pass tries the registered loaders
	/// in order. The first accepted module ends the search. Without explicit
	/// fallbacks only this source is tried. Use [`crate::partial`] to request
	/// partial acceptance for this loader. Handwritten providers own their parser checks.
	#[track_caller]
	pub fn from_loader(load: impl ModuleLoaderFn<C::Locale>) -> Self {
		Self {
			source: Source::Bytes(ByteLoader::new(load)),
			cache_policy: CachePolicy::default(),
			created_at: Location::caller(),
			marker: PhantomData,
		}
	}

	/// Append a source tried after earlier applicable sources have failed.
	///
	/// # Errors
	/// A manifest source does not support byte fallbacks.
	pub fn with_fallback_loader(
		mut self,
		load: impl ModuleLoaderFn<C::Locale>,
	) -> Result<Self, LoaderRegistrationError> {
		let Source::Bytes(loader) = &mut self.source else {
			return Err(LoaderRegistrationError::Manifest);
		};

		loader.push(None, load);
		Ok(self)
	}

	/// Append a source for one leaf of this catalog. Other paths skip it.
	///
	/// A scope of a different catalog is rejected at compile time.
	///
	/// ```compile_fail,E0271
	/// use bevy_fluent_typed::{FluentCatalog, FluentScope, LocalizationPlugin};
	///
	/// fn wrong_catalog<C: FluentCatalog, S: FluentScope>(plugin: LocalizationPlugin<C>) {
	///     let _ = plugin.with_fallback_loader_for::<S>(|_, _| async { Ok::<_, String>(Vec::<u8>::new()) });
	/// }
	/// ```
	///
	/// # Errors
	/// Rejects a manifest source or a scope without its own module parser.
	pub fn with_fallback_loader_for<S: FluentScope<Catalog = C>>(
		mut self,
		load: impl ModuleLoaderFn<C::Locale>,
	) -> Result<Self, LoaderRegistrationError> {
		let Source::Bytes(loader) = &mut self.source else {
			return Err(LoaderRegistrationError::Manifest);
		};
		let scope = TypeId::of::<S>();

		if !C::modules().iter().any(|module| module.scope == scope) {
			return Err(LoaderRegistrationError::NoParser {
				scope: type_name::<S>(),
			});
		}

		loader.push(Some(scope), load);
		Ok(self)
	}
}

impl<C: FluentCatalog> LocalizationPlugin<C, Lazy> {
	/// Short form of `LocalizationPlugin::<C, Manual>::new(manifest)`.
	#[track_caller]
	pub fn new_manual(manifest: LocalizationManifest) -> LocalizationPlugin<C, Manual> {
		LocalizationPlugin::new(manifest)
	}
}

impl<C: FluentCatalog, M: LoadingMode> Plugin for LocalizationPlugin<C, M> {
	fn build(&self, app: &mut App) {
		if let Err(error) = self.validate_registration(app) {
			panic!("{error}");
		}

		let startup = match &self.source {
			Source::Manifest(manifest) => C::locales()
				.iter()
				.copied()
				.find(|locale| locale.as_ref() == manifest.config().default_language),
			Source::Bytes(_) => Some(C::default_locale()),
		};

		if !app.world().contains_resource::<Localization<C, M>>() {
			app.insert_resource(Localization::<C, M>::new(
				startup.unwrap_or_else(C::default_locale),
			));
		}

		app.init_resource::<Localization<C, M>>();
		app.insert_resource(ProviderCachePolicy::<C>::new(self.cache_policy));
		#[cfg(any(feature = "bevy-0-18", feature = "bevy-0-19", feature = "bevy-0-20"))]
		{
			if !app.is_plugin_added::<crate::LocalizationStartupPlugin>() {
				app.add_plugins(crate::LocalizationStartupPlugin::fallback());
			}
		}
		compatibility::register_notifications::<C>(app);
		crate::progress::register::<C, M>(app, self.registration_site());

		for scope in C::scopes() {
			#[cfg(any(feature = "bevy-0-16", feature = "bevy-0-17"))]
			crate::legacy_systems::CatalogReadiness::register::<C, M>(app.world_mut(), &scope);
			#[cfg(any(feature = "bevy-0-18", feature = "bevy-0-19", feature = "bevy-0-20"))]
			crate::scheduling::CatalogReadiness::register::<C, M>(app.world_mut(), &scope);
			(scope.bindings)(app, M::AUTOMATIC);
		}

		match &self.source {
			Source::Bytes(loader) => configure_bytes::<C, M>(app, loader),

			Source::Manifest(manifest) => configure_manifest::<C, M>(app, manifest, startup),
		}
	}

	fn is_unique(&self) -> bool {
		// Report structural conflicts ourselves instead of Bevy's name-only error.
		false
	}
}

fn configure_bytes<C: FluentCatalog, M: LoadingMode>(app: &mut App, loader: &ByteLoader<C>) {
	app.insert_resource(ByteSource::<C> {
		loader: loader.clone(),
		modules: C::modules()
			.into_iter()
			.map(|module| (module.path, Arc::new(module)))
			.collect(),
	})
	.add_systems(
		PreUpdate,
		(
			demand::synchronize::<C, M>,
			reload_catalogs::<C, M>,
			bytes::reconcile::<C, M>,
			crate::preparation::commit::<C, M>,
			resources::synchronize::<C, M>,
		)
			.chain()
			.in_set(LocalizationSystems::Publish),
	)
	.add_systems(
		PostUpdate,
		(
			demand::synchronize::<C, M>,
			bytes::reconcile::<C, M>,
			resources::synchronize::<C, M>,
		)
			.chain()
			.before(LocalizationSystems::Refresh),
	);
}

fn configure_manifest<C: FluentCatalog, M: LoadingMode>(
	app: &mut App,
	manifest: &LocalizationManifest,
	startup: Option<C::Locale>,
) {
	let error = if manifest.config().source_language != C::source_locale().as_ref() {
		Some("manifest source-language differs from the compiled schema")
	} else if startup.is_none() {
		Some("manifest default-language is not a compiled locale")
	} else {
		None
	};

	let base = crate::addresses::AssetBase::resolve(app, manifest);
	let loader = ModuleLoader::<C>::new(manifest, &base);
	let prepared = ModuleLoader::<C>::new(manifest, &base);
	let attempts = PreparationAttempts::<C>::default();
	app.insert_resource(CatalogSource::<C> {
		attempts: attempts.clone(),
		manifest: manifest.clone(),
		base,
		modules: C::modules()
			.into_iter()
			.map(|module| (module.path, module))
			.collect(),
		error,
		marker: PhantomData,
	})
	.init_asset::<ModuleAsset<C>>()
	.init_asset::<PreparedModuleAsset<C>>()
	.register_asset_loader(loader)
	.register_asset_loader(PreparedModuleLoader {
		loader: prepared,
		attempts,
	});

	app.add_systems(
		PreUpdate,
		(
			demand::synchronize::<C, M>,
			reload_catalogs::<C, M>,
			report_failures::<C, M>.after(AssetTrackingSystems),
			reconcile::<C, M>,
			crate::preparation::commit::<C, M>,
			resources::synchronize::<C, M>,
		)
			.chain()
			.in_set(LocalizationSystems::Publish),
	)
	.add_systems(
		PostUpdate,
		(
			demand::synchronize::<C, M>,
			reconcile::<C, M>,
			resources::synchronize::<C, M>,
		)
			.chain()
			.before(LocalizationSystems::Refresh),
	);
}
