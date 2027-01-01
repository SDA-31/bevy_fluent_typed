localization_runtime::translations!(pub mod texts);

use localization_runtime::{FluentCatalog, Localization, LocalizationManifest, Msg, View};
use texts::{Locale, Translations};

texts::embed_manifest! {
	const EMBEDDED = Translations;
}

#[path = "catalog/bindings.rs"]
mod bindings;
#[path = "catalog/commands.rs"]
mod commands;
#[path = "catalog/contracts.rs"]
mod contracts;
#[path = "catalog/external.rs"]
mod external;
#[path = "catalog/lazy.rs"]
mod lazy;
#[path = "catalog/macros.rs"]
mod macros;
#[path = "catalog/plurals.rs"]
mod plurals;
#[path = "catalog/reload.rs"]
mod reload;
#[path = "catalog/resources.rs"]
mod resources;

fn modules(locale: Locale) -> Vec<(&'static str, &'static str)> {
	EMBEDDED
		.embedded_modules()
		.unwrap()
		.iter()
		.filter(|(language, _, _)| *language == locale.as_ref())
		.map(|(_, path, bytes)| (*path, std::str::from_utf8(bytes).unwrap()))
		.collect()
}

fn load(locale: Locale) -> Translations {
	Translations::from_manifest(locale, &EMBEDDED).unwrap()
}

fn newline_variants(source: &str) -> [String; 2] {
	let lf = source.replace("\r\n", "\n");
	let crlf = lf.replace('\n', "\r\n");
	[lf, crlf]
}

// Raw upstream output remains independently usable without the Bevy adapter.
#[allow(dead_code, clippy::derivable_impls, clippy::too_many_arguments)]
mod raw {
	use localization_runtime::{__fluent_codegen, fluent_typed};

	include!(concat!(env!("OUT_DIR"), "/translations.rs"));
}

// A same-named caller constant must not collide with upstream's private EN static.
#[allow(dead_code, clippy::derivable_impls, clippy::too_many_arguments)]
mod namespace {
	use localization_runtime as __fluent_runtime;

	include!(concat!(env!("OUT_DIR"), "/bevy_catalog.rs"));

	const EN: &str = "caller-owned symbol";

	#[test]
	fn upstream_locale_symbols_do_not_leak_into_the_include_scope() {
		assert_eq!(EN, "caller-owned symbol");
		assert!(
			Translations::from_manifest(Locale::En, &embed_manifest!())
				.unwrap()
				.ui()
				.msg_example_greeting("Ada")
				.contains("Ada")
		);
		assert!(MODULES.iter().any(|&(locale, _)| locale == "en"));
	}
}

#[test]
fn example_starts_in_english_and_discovers_all_three_languages() {
	assert_eq!(Locale::default(), Locale::En);
	assert_eq!(Translations::default_locale(), Locale::En);
	assert_eq!(Localization::<Translations>::default().locale(), Locale::En);
	assert_eq!(crate::texts::SOURCE_LANGUAGE, "en");
	assert_eq!(crate::texts::DEFAULT_LANGUAGE, "en");

	let languages: Vec<_> = Translations::locales().iter().map(AsRef::as_ref).collect();
	assert_eq!(languages, ["en", "es", "ru"]);
}

#[test]
fn runtime_manifest_can_select_a_different_compiled_startup_language() {
	use localization_runtime::LocalizationPlugin;
	use localization_runtime::bevy::{asset::AssetPlugin, prelude::*};

	let mut config = crate::texts::manifest().config().clone();
	config.default_language = "es".into();
	let manifest = LocalizationManifest::from_config(config, crate::texts::MANIFEST_PATH);
	let mut app = App::new();
	app.add_plugins((
		MinimalPlugins,
		AssetPlugin::default(),
		LocalizationPlugin::<Translations>::new(manifest),
	));

	assert_eq!(Translations::source_locale(), Locale::En);
	assert_eq!(Translations::default_locale(), Locale::En);
	assert_eq!(
		app.world()
			.resource::<Localization<Translations>>()
			.locale(),
		Locale::Es
	);
}

#[test]
fn example_paths_come_from_its_generated_configuration() {
	assert_eq!(
		crate::texts::MANIFEST_PATH,
		"assets/localizations/localization.toml"
	);
	assert_eq!(
		crate::texts::manifest().config().translations_directory,
		std::path::Path::new("translations")
	);
}

#[cfg(feature = "parser")]
#[test]
fn manifest_resolves_configured_and_relocated_directories() {
	for source in newline_variants(crate::texts::MANIFEST_CONFIG) {
		assert_eq!(
			LocalizationManifest::parse(&source, "catalog.toml")
				.unwrap()
				.config()
				.translations_directory,
			std::path::Path::new("translations")
		);

		let adjacent = source.replace("\"translations\"", "\".\"");
		let relocated = LocalizationManifest::parse(&adjacent, "packs/catalog.toml").unwrap();
		assert_eq!(
			relocated.config().translations_directory,
			std::path::Path::new(".")
		);

		let invalid = source.replace("\"translations\"", "\"\"");
		assert!(LocalizationManifest::parse(&invalid, "catalog.toml").is_err());

		let conflicting = format!("{source}\nlanguages-directory = 'translations'\n");
		assert!(LocalizationManifest::parse(&conflicting, "catalog.toml").is_err());
	}
}

#[test]
fn generated_modules_preserve_paths_and_text_for_each_language() {
	for (locale, expected) in [
		(
			Locale::En,
			include_str!("assets/localizations/translations/en/ui.ftl"),
		),
		(
			Locale::Es,
			include_str!("assets/localizations/translations/es/ui.ftl"),
		),
		(
			Locale::Ru,
			include_str!("assets/localizations/translations/ru/ui.ftl"),
		),
	] {
		let modules = modules(locale);

		assert_eq!(modules.len(), 11);
		let ui = modules.iter().find(|(path, _)| *path == "ui.ftl").unwrap();
		// Assembly can terminate an entry with LF even in a CRLF checkout.
		let expected = expected.replace("\r\n", "\n").replace(
			"example-greeting =",
			"# @arg $name (String)\nexample-greeting =",
		);
		assert_eq!(ui.1.replace("\r\n", "\n"), expected);
	}
}

#[test]
fn generated_external_parser_rejects_broken_typed_contracts() {
	for &locale in Translations::locales() {
		for invalid in [
			"",
			"example-greeting = Hello { $unexpected }!\n",
			"example-greeting = Hello {\n",
		] {
			let modules: Vec<_> = modules(locale)
				.into_iter()
				.map(|(path, source)| (path, if path == "ui.ftl" { invalid } else { source }))
				.collect();
			assert!(
				Translations::from_modules(locale, &modules).is_err(),
				"{locale}: {invalid}"
			);
		}
	}
}

#[test]
fn raw_upstream_output_still_loads_without_the_generated_bevy_adapter() {
	let raw = raw::Translations::from_manifest(raw::Locale::En, &texts::embed_manifest!()).unwrap();
	let integrated = load(Locale::En);

	assert_eq!(
		raw.ui().msg_example_greeting("Ada"),
		integrated.ui().msg_example_greeting("Ada")
	);
}

#[test]
fn generated_accessors_and_deferred_arguments_work_for_every_discovered_locale() {
	let name = String::from("Ada");
	let message = Msg::<Translations>::new(move |catalog| catalog.ui().msg_example_greeting(&name));

	for &locale in Translations::locales() {
		let source = modules(locale);
		let external = Translations::from_modules(locale, &source).unwrap();
		let rendered = message.render(&external).unwrap();

		assert_eq!(rendered, message.render(&load(locale)).unwrap());
		assert!(rendered.contains("Ada"));
	}
}

#[test]
fn checked_views_compose_a_group_and_preserve_structured_message_fields() {
	let message = Msg::new(|catalog: &View<'_, Translations>| {
		let hud = catalog.presentation().hud();
		let title = hud.msg_title()?;
		let prompt = hud.msg_prompt()?;

		Ok(format!("{title} · {}[A]{}", prompt.s0, prompt.s1))
	});
	let spanish = load(Locale::Es);
	let hud = spanish.presentation().hud();
	let prompt = hud.msg_prompt();

	assert_eq!(
		message.render(&spanish).unwrap(),
		format!("{} · {}[A]{}", hud.msg_title(), prompt.s0, prompt.s1)
	);
}

#[test]
fn spanish_embedded_and_external_catalogs_preserve_their_own_translations() {
	let sources: Vec<_> = modules(Locale::Es);
	let external = Translations::from_modules(Locale::Es, &sources).unwrap();

	for translations in [load(Locale::Es), external] {
		assert_eq!(translations.locale(), Locale::Es);
		assert_eq!(translations.catalog().msg_title(), "Catálogo de productos");
		assert_eq!(
			translations.presentation().hud().msg_title(),
			"Panel de vuelo"
		);
		assert_eq!(
			translations.presentation().panel().msg_title(),
			"Panel de ajustes"
		);
		assert!(
			translations
				.ui()
				.msg_example_greeting("Ada")
				.starts_with("¡Hola,")
		);
		assert!(
			translations
				.ui()
				.msg_example_greeting("Ada")
				.contains("Ada")
		);
		assert!(
			translations
				.presentation()
				.hud()
				.msg_prompt()
				.s0
				.contains("Pulsa")
		);
	}
}
