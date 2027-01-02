use localization_runtime::LocalizationManifest;

mod fixture {
	use localization_runtime::translations;

	// Caller scope must not override the macro's defining runtime dependency.
	mod bevy_fluent_typed {}

	translations!(
		/// A nested module with restricted visibility and an optional semicolon.
		pub(super) mod texts;
	);

	// Forwarded attributes must apply to the whole generated module.
	translations!(
		#[cfg(any())]
		mod texts
	);
}

#[test]
fn macro_resolves_the_renamed_runtime_and_consumer_build_output() {
	let translated: fixture::texts::Translations = fixture::texts::Translations::from_manifest(
		fixture::texts::Locale::En,
		&fixture::texts::embed_manifest!(),
	)
	.unwrap();
	let hud: &fixture::texts::presentation::Hud = translated.presentation().hud();
	let expected = super::load(crate::texts::Locale::En);

	assert_eq!(
		translated.ui().msg_example_greeting("Ada"),
		expected.ui().msg_example_greeting("Ada")
	);
	assert_eq!(
		hud.msg_prompt().s0,
		expected.presentation().hud().msg_prompt().s0
	);
	assert_eq!(
		fixture::texts::manifest().config(),
		crate::texts::manifest().config()
	);
	assert_eq!(fixture::texts::MODULES, crate::texts::MODULES);
}

#[test]
fn generated_manifest_uses_build_configuration_without_loading_sources() {
	let manifest = fixture::texts::manifest();
	let plain = super::raw::manifest();

	assert_eq!(manifest.config(), plain.config());
	assert_eq!(manifest.file_path(), plain.file_path());
	assert_eq!(manifest.path_origin(), plain.path_origin());

	assert_eq!(
		manifest.path_origin(),
		Some(localization_runtime::PathOrigin::Package)
	);

	assert_eq!(
		manifest.file_path(),
		Some(std::path::Path::new(fixture::texts::MANIFEST_PATH))
	);
	assert_eq!(
		manifest.config().source_language,
		fixture::texts::SOURCE_LANGUAGE
	);
	assert_eq!(
		manifest.config().default_language,
		fixture::texts::DEFAULT_LANGUAGE
	);
	assert_eq!(
		manifest.config().translations_directory,
		std::path::Path::new(fixture::texts::TRANSLATIONS_DIRECTORY)
	);
	assert!(manifest.embedded_modules().is_none());
}

#[test]
fn descriptor_and_schema_diagnostics_share_public_metadata() {
	use crate::texts::{Locale, Ui};
	use localization_runtime::{
		ArgumentInfo, ArgumentKind, ElementInfo, MessageInfo, SchemaError, SchemaMismatch,
		UnexpectedReference,
	};

	let texts = super::load(Locale::En);
	let info: &MessageInfo = texts.ui().dsc_example_greeting().info;
	let arguments: &[ArgumentInfo] = info.arguments;
	let elements: &[ElementInfo] = texts.presentation().hud().dsc_prompt().info.elements;

	assert_eq!(arguments[0].name, "name");
	assert_eq!(arguments[0].kind, ArgumentKind::String);
	assert_eq!(elements[0].name, "icon");

	let error = Ui::validate(b"example-greeting = Hello, { $other }!").unwrap_err();
	let Some(SchemaError::Mismatches(changes)) = error.schema_error() else {
		panic!("{error}");
	};
	let change: &SchemaMismatch = &changes[0];
	let token: &UnexpectedReference = &change.unexpected[0];

	assert!(std::ptr::eq(change.info.unwrap(), info));
	assert_eq!(token.reference, "$other");
}

#[test]
fn providers_publish_typed_module_paths_in_schema_order() {
	use crate::texts::{
		Presentation, Translations,
		presentation::{Hud, Panel},
	};
	use localization_runtime::{FluentCatalog, FluentScope};

	let paths = Translations::module_paths();
	let registered: Vec<_> = Translations::modules()
		.iter()
		.map(|module| module.path)
		.collect();

	assert_eq!(paths, registered);
	assert_eq!(Presentation::module_paths(), &[Hud::PATH, Panel::PATH]);
	assert_eq!(Hud::module_paths(), &[Hud::PATH]);
	// The accessor r#type precedes string even though the filenames sort differently.
	assert!(
		paths
			.windows(2)
			.any(|pair| pair == ["type.ftl", "string.ftl"])
	);
}

#[cfg(feature = "parser")]
#[test]
fn generated_catalog_path_supports_native_file_loading() {
	let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(fixture::texts::MANIFEST_PATH);
	let filesystem = LocalizationManifest::from_file(path).unwrap();
	let bytes = filesystem.read("en", "presentation/hud.ftl").unwrap();
	let hud =
		fixture::texts::presentation::Hud::new(fixture::texts::Locale::En, bytes.into_owned())
			.unwrap();
	assert_eq!(
		hud.msg_title(),
		super::load(crate::texts::Locale::En)
			.presentation()
			.hud()
			.msg_title()
	);
}

#[test]
fn embedded_constants_select_scopes_and_preserve_catalog_aliases() {
	use fixture::texts::presentation::Hud as FlightHud;

	fixture::texts::embed_manifest! {
		const SELECTED = presentation::Hud;
		const GROUP = Presentation;
		const COMPLETE = Translations;
	}

	let selected: LocalizationManifest = SELECTED;
	let complete = fixture::texts::embed_manifest!();
	let entries = complete.embedded_modules().unwrap();
	let expected: Vec<_> = entries
		.iter()
		.copied()
		.filter(|(_, path, _)| *path == "presentation/hud.ftl")
		.collect();
	assert_eq!(selected.embedded_modules().unwrap(), expected);
	assert!(
		selected
			.embedded_modules()
			.unwrap()
			.iter()
			.all(|(_, path, _)| *path == "presentation/hud.ftl")
	);
	let hud = FlightHud::from_manifest(fixture::texts::Locale::En, &selected).unwrap();
	assert_eq!(hud.msg_title(), "Flight HUD");

	let group: LocalizationManifest = GROUP;
	let expected: Vec<_> = entries
		.iter()
		.copied()
		.filter(|(_, path, _)| path.starts_with("presentation/"))
		.collect();
	assert_eq!(group.embedded_modules().unwrap(), expected);
	assert_eq!(COMPLETE.embedded_modules(), complete.embedded_modules());
	assert!(
		group
			.embedded_modules()
			.unwrap()
			.iter()
			.all(|(_, path, _)| path.starts_with("presentation/"))
	);
	let group_hud = FlightHud::from_manifest(fixture::texts::Locale::En, &group).unwrap();
	fixture::texts::presentation::Panel::from_manifest(fixture::texts::Locale::En, &group).unwrap();
	assert_eq!(group_hud.msg_title(), hud.msg_title());
	assert!(group.read("en", "ui.ftl").is_err());
}

// The generated tree stays private; consumers only import the chosen application API.
mod encapsulated {
	localization_runtime::translations!(mod catalogs);

	pub use catalogs::presentation::Hud as Interface;
	pub use catalogs::{Locale, Translations};

	catalogs::embed_manifest! {
		pub const HUD = presentation::Hud;
	}
}

#[test]
fn exported_constant_and_catalog_alias_support_manual_required_resources() {
	use encapsulated::{HUD, Interface, Locale, Translations};
	use localization_runtime::bevy::prelude::*;
	use localization_runtime::{Localization, LocalizationPlugin, Manual};
	use std::sync::{
		Arc,
		atomic::{AtomicUsize, Ordering},
	};

	let invocations = Arc::new(AtomicUsize::new(0));
	let observed = invocations.clone();
	let manifest: LocalizationManifest = HUD;
	assert!(
		manifest
			.embedded_modules()
			.unwrap()
			.iter()
			.all(|(_, path, _)| *path == "presentation/hud.ftl")
	);
	let mut app = App::new();
	app.add_plugins((
		MinimalPlugins,
		AssetPlugin::default(),
		LocalizationPlugin::<Translations, Manual>::new(HUD),
	))
	.add_systems(Update, move |_: Res<Interface>| {
		observed.fetch_add(1, Ordering::Relaxed);
	});
	app.finish();
	app.cleanup();
	app.update();
	assert_eq!(invocations.load(Ordering::Relaxed), 0);
	assert!(!app.world().contains_resource::<Interface>());

	app.world_mut()
		.resource_mut::<Localization<Translations, Manual>>()
		.load::<Interface>();
	app.update();
	assert_eq!(invocations.load(Ordering::Relaxed), 1);
	assert_eq!(
		app.world().resource::<Interface>().msg_title(),
		"Flight HUD"
	);
	assert!(!app.world().contains_resource::<Translations>());

	app.world_mut()
		.resource_mut::<Localization<Translations, Manual>>()
		.set_locale(Locale::Es);
	let before = invocations.load(Ordering::Relaxed);
	let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);

	loop {
		app.update();

		if app
			.world()
			.resource::<Localization<Translations, Manual>>()
			.locale()
			== Locale::Es
			&& app
				.world()
				.get_resource::<Interface>()
				.is_some_and(|hud| hud.locale() == Locale::Es)
		{
			break;
		}

		assert!(
			std::time::Instant::now() < deadline,
			"alias locale switch timed out"
		);
		std::thread::sleep(std::time::Duration::from_millis(1));
	}

	// Observe a required-system invocation after the target publication
	// against the published target before checking its continuing lifetime.
	app.update();
	assert!(invocations.load(Ordering::Relaxed) > before);
	assert_eq!(
		app.world().resource::<Interface>().msg_title(),
		"Panel de vuelo"
	);

	app.world_mut()
		.resource_mut::<Localization<Translations, Manual>>()
		.unload::<Interface>();
	let before = invocations.load(Ordering::Relaxed);
	app.update();
	assert_eq!(invocations.load(Ordering::Relaxed), before);
	assert!(!app.world().contains_resource::<Interface>());

	app.world_mut()
		.resource_mut::<Localization<Translations, Manual>>()
		.load::<Interface>();
	app.update();
	assert_eq!(invocations.load(Ordering::Relaxed), before + 1);
	assert_eq!(
		app.world().resource::<Interface>().msg_title(),
		"Panel de vuelo"
	);
}

#[test]
fn both_delivery_modes_use_the_same_configuration_and_descriptor_owner() {
	use localization_runtime::FluentCatalog;
	let files = fixture::texts::manifest();
	let embedded = fixture::texts::embed_manifest!();
	assert_eq!(embedded.config(), files.config());
	let locale = fixture::texts::Locale::default();
	assert_eq!(locale, fixture::texts::Translations::default_locale());
	let catalog = fixture::texts::Translations::from_manifest(locale, &embedded).unwrap();
	let hud = catalog.presentation().hud();
	assert!(std::ptr::eq(hud.dsc_title().owner(), hud));
	assert_eq!(hud.dsc_title().format(), hud.msg_title());
}
