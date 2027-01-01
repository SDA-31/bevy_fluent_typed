bevy_fluent_typed::translations!(mod texts);

#[path = "support/application.rs"]
mod application;
#[path = "../src/formatting.rs"]
mod formatting;

use application::{example_app, labels};
use bevy_fluent_typed::bevy::prelude::*;
use bevy_fluent_typed::{CachePolicy, Localization, LocalizationPlugin, ModuleStatus, View};
use icu_decimal::{input::Decimal, options::GroupingStrategy};
use icu_experimental::dimension::percent::formatter::PercentFormatter;
use icu_locale_core::locale;
use std::time::{Duration, Instant};
use texts::{Locale, Translations, presentation::Hud};
use writeable::Writeable;

fn switch(app: &mut App, locale: texts::Locale) {
	app.world_mut()
		.resource_mut::<Localization<texts::Translations>>()
		.set_locale(locale);
	let deadline = Instant::now() + Duration::from_secs(10);

	loop {
		app.update();

		let language = app.world().resource::<Localization<Translations>>();

		if language.locale() == locale && language.status::<View<Hud>>() == ModuleStatus::Ready {
			return;
		}

		assert!(
			Instant::now() < deadline,
			"formatter locale switch timed out"
		);
		std::thread::sleep(Duration::from_millis(1));
	}
}

fn plain(text: &str) -> String {
	// Compare content without removing the locale's significant separators/signs.
	text.replace(['\u{2068}', '\u{2069}'], "")
}

fn replace_damage(app: &mut App, value: &str) {
	let entity = app.world().resource::<formatting::Labels>().damage;
	let binding = formatting::damage_text(
		value.parse().unwrap(),
		app.world().resource::<formatting::NumberFormats>(),
	);
	app.world_mut().entity_mut(entity).insert(binding);
	app.update();
}

fn replace_chance(app: &mut App, value: &str) {
	let entity = app.world().resource::<formatting::Labels>().chance;
	let binding = formatting::chance_text(
		value.parse().unwrap(),
		app.world().resource::<formatting::NumberFormats>(),
	);
	app.world_mut().entity_mut(entity).insert(binding);
	app.update();
}

#[test]
fn embedded_labels_follow_the_catalog_locale() {
	check_labels(example_app().unwrap());
}

#[test]
fn a_new_language_uses_its_own_decimal_and_percent_formatters_after_rebinding() {
	let turkish: Locale = "tr".parse().unwrap();
	let source = "damage = Hasar: { $value }\nchance = Şans: { $value }\n";
	let plugin =
		LocalizationPlugin::<Translations>::from_bytes([(turkish, Hud::PATH, source.as_bytes())])
			.unwrap();
	let mut app = App::new();

	app.insert_resource(Localization::<Translations>::new(turkish))
		.insert_resource(formatting::NumberFormats::try_new(GroupingStrategy::Auto).unwrap())
		.add_plugins((MinimalPlugins, plugin))
		.add_systems(Startup, formatting::spawn_labels);
	app.finish();
	app.cleanup();
	switch(&mut app, turkish);

	// No service has been installed for this external language yet.
	assert_eq!(labels(&app), ("", ""));
	let services =
		formatting::NumberFormats::for_locales([turkish], GroupingStrategy::Auto).unwrap();
	app.insert_resource(services);
	replace_damage(&mut app, "12345.60");
	replace_chance(&mut app, "0.125");

	assert_eq!(plain(labels(&app).0), "Hasar: 12.345,60");
	assert_eq!(plain(labels(&app).1), "Şans: %12,5");
}

#[test]
fn an_incomplete_pack_retries_only_the_failed_label_with_the_current_amount() {
	let turkish: Locale = "tr".parse().unwrap();
	let hud = "chance = Şans: { $value }\n";
	let english = include_bytes!("../assets/localizations/en/presentation/hud.ftl");

	for policy in [CachePolicy::Rendered, CachePolicy::None] {
		let plugin = LocalizationPlugin::<Translations>::from_bytes_partial([
			(turkish, Hud::PATH, hud.as_bytes()),
			(Locale::En, Hud::PATH, english.as_slice()),
		])
		.unwrap()
		.with_cache_policy(policy);
		let formats =
			formatting::NumberFormats::for_locales([turkish, Locale::En], GroupingStrategy::Auto)
				.unwrap();
		let mut app = App::new();

		app.insert_resource(Localization::<Translations>::new(turkish))
			.add_plugins((MinimalPlugins, plugin));
		let bind = |amount: &str| {
			formatting::damage_text(amount.parse().unwrap(), &formats)
				.with_fallback_locale(Locale::En)
				.with_placeholder("—")
		};

		let damage = app.world_mut().spawn((Text::default(), bind("10.50"))).id();
		let chance = app
			.world_mut()
			.spawn((
				Text2d::default(),
				formatting::chance_text("0.125".parse().unwrap(), &formats)
					.with_fallback_locale(Locale::En),
			))
			.id();
		app.insert_resource(formatting::Labels { damage, chance });
		app.finish();
		app.cleanup();
		let deadline = Instant::now() + Duration::from_secs(10);

		loop {
			app.update();

			if plain(labels(&app).0) == "Damage: 10.50" {
				break;
			}

			assert_eq!(plain(labels(&app).0), "—");
			assert!(Instant::now() < deadline, "fallback HUD timed out");
			std::thread::yield_now();
		}

		assert_eq!(plain(labels(&app).1), "Şans: %12,5");
		app.world_mut().entity_mut(damage).insert(bind("0.00"));
		app.update();

		assert_eq!(plain(labels(&app).0), "Damage: 0.00");
		assert_eq!(plain(labels(&app).1), "Şans: %12,5");
		assert_eq!(
			app.world()
				.resource::<Localization<Translations>>()
				.locale(),
			turkish
		);
		assert!(!app.world().contains_resource::<Hud>());
	}
}

#[test]
fn external_labels_follow_the_catalog_locale_without_toml() {
	// Install only the complete modules, outside the authored tree.
	let root =
		std::path::Path::new(env!("OUT_DIR")).join(format!("installed-{}", std::process::id()));
	for locale in texts::Locale::iter() {
		let path = std::path::Path::new(locale.as_ref()).join("presentation/hud.ftl");
		let destination = root.join(&path);
		std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
		std::fs::copy(
			std::path::Path::new(env!("OUT_DIR"))
				.join("prepared")
				.join(path),
			destination,
		)
		.unwrap();
	}
	let origin = root.join("localization.toml");
	assert!(!origin.exists());
	let manifest = bevy_fluent_typed::LocalizationManifest::from_config(
		texts::manifest().config().clone(),
		"localization.toml",
	);
	check_labels(
		application::with_source(
			manifest,
			bevy_fluent_typed::bevy::asset::AssetPlugin {
				file_path: root.to_str().unwrap().to_owned(),
				watch_for_changes_override: Some(false),
				..default()
			},
		)
		.unwrap(),
	);
}

fn check_labels(mut app: App) {
	assert_eq!(
		app.world()
			.resource::<Localization<texts::Translations>>()
			.locale(),
		texts::Locale::default()
	);
	switch(&mut app, texts::Locale::default());
	let ids = app.world().resource::<formatting::Labels>();
	let original = (ids.damage, ids.chance);
	assert_eq!(texts::Locale::default(), texts::Locale::En);

	for (locale, damage, chance) in [
		(texts::Locale::En, "Damage: 12,345.60", "Chance: 12.5%"),
		(
			texts::Locale::Es,
			"Daño: 12.345,60",
			"Probabilidad: 12,5\u{a0}%",
		),
		(
			texts::Locale::Ru,
			"Урон: 12\u{a0}345,60",
			"Шанс: 12,5\u{a0}%",
		),
		(texts::Locale::En, "Damage: 12,345.60", "Chance: 12.5%"),
	] {
		switch(&mut app, locale);
		let actual = labels(&app);
		assert_eq!(plain(actual.0), damage);
		assert_eq!(plain(actual.1), chance);
		let ids = app.world().resource::<formatting::Labels>();
		assert_eq!((ids.damage, ids.chance), original);
	}
}

#[test]
fn arabic_uses_arabic_indic_digits_and_preserves_fluent_isolation() {
	let mut app = example_app().unwrap();
	switch(&mut app, texts::Locale::Ar);
	let (damage, chance) = labels(&app);
	assert_eq!(plain(damage), "الضرر: ١٢٬٣٤٥٫٦٠");
	// The pinned ICU data uses ASCII % with left-to-right marks for this locale.
	assert_eq!(plain(chance), "الاحتمال: ١٢٫٥\u{200e}%\u{200e}");
	assert!(!chance.contains("0.125"));

	for text in [damage, chance] {
		assert!(text.contains('\u{2068}'));
		assert!(text.contains('\u{2069}'));
	}
}

#[test]
fn decimal_inputs_keep_large_integer_precision_visible_zeros_and_sign() {
	let mut app = example_app().unwrap();

	for (input, expected) in [
		("9007199254740993.01", "Damage: 9,007,199,254,740,993.01"),
		("-1234.50", "Damage: -1,234.50"),
		("1.0", "Damage: 1.0"),
		("0.00", "Damage: 0.00"),
	] {
		replace_damage(&mut app, input);
		assert_eq!(plain(labels(&app).0), expected);
	}

	switch(&mut app, texts::Locale::Ar);
	assert_eq!(plain(labels(&app).0), "الضرر: ٠٫٠٠");
}

#[test]
fn percentages_scale_ratios_exactly_once() {
	let mut app = example_app().unwrap();

	for (input, expected) in [
		("0", "Chance: 0%"),
		("0.01", "Chance: 1%"),
		("0.125", "Chance: 12.5%"),
		("1", "Chance: 100%"),
		("1.25", "Chance: 125%"),
		("-0.125", "Chance: -12.5%"),
	] {
		replace_chance(&mut app, input);
		assert_eq!(plain(labels(&app).1), expected);
	}
}

#[test]
fn percent_symbol_placement_is_owned_by_icu_not_a_rust_suffix() {
	let formatter = PercentFormatter::try_new(locale!("tr").into(), Default::default()).unwrap();
	let value: Decimal = "12.5".parse().unwrap();
	assert_eq!(formatter.format(&value).write_to_string(), "%12,5");
}

#[test]
fn changing_formatter_settings_requires_rebinding_captured_services() {
	let mut app = example_app().unwrap();
	app.insert_resource(formatting::NumberFormats::try_new(GroupingStrategy::Never).unwrap());
	app.update();
	assert_eq!(plain(labels(&app).0), "Damage: 12,345.60");

	// A locale update rerenders the old binding, but its captured Arc stays old.
	switch(&mut app, texts::Locale::Ru);
	assert_eq!(plain(labels(&app).0), "Урон: 12\u{a0}345,60");
	replace_damage(&mut app, "12345.60");
	assert_eq!(plain(labels(&app).0), "Урон: 12345,60");
	switch(&mut app, texts::Locale::En);
	assert_eq!(plain(labels(&app).0), "Damage: 12345.60");
}
