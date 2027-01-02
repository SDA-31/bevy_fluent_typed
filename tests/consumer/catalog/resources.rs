use crate::{Locale, Translations, texts};
use localization_runtime::bevy::{ecs as bevy_ecs, prelude::*};
use localization_runtime::{FluentCatalog, Localization, LocalizationPlugin, LocalizationSystems};
use std::time::{Duration, Instant};

#[derive(Resource, Default)]
struct Observations(Vec<(String, bool)>);

fn observe(hud: Res<texts::presentation::Hud>, mut observations: ResMut<Observations>) {
	observations.0.push((hud.msg_title(), hud.is_changed()));
}

fn app() -> App {
	let mut app = App::new();
	app.add_plugins((MinimalPlugins, AssetPlugin::default()))
		.insert_resource(Localization::<Translations, localization_runtime::Full>::new(Locale::En))
		.init_resource::<Observations>()
		.add_plugins(
			LocalizationPlugin::<Translations, localization_runtime::Full>::new(super::EMBEDDED),
		);
	app.finish();
	app.cleanup();
	app.update();
	app
}

#[test]
fn bundled_modules_match_embedding_and_load_as_bevy_resources() {
	use localization_runtime::Full;
	use texts::presentation::Hud;

	const BUNDLE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/all.ftl"));

	for &(language, path) in texts::MODULES {
		let locale = language.parse::<Locale>().unwrap();
		let module = locale.ftl_bytes(path, BUNDLE).unwrap();
		assert_eq!(
			module,
			super::EMBEDDED.read(language, path).unwrap().as_ref()
		);
	}

	let plugin =
		LocalizationPlugin::<Translations, Full>::from_loader(|locale: Locale, path| async move {
			locale.ftl_bytes(path, BUNDLE).ok_or("missing module")
		});

	let mut app = App::new();
	app.add_plugins((MinimalPlugins, plugin));
	app.finish();
	app.cleanup();

	for &locale in Translations::locales() {
		app.world_mut()
			.resource_mut::<Localization<Translations, Full>>()
			.set_locale(locale);
		wait_for_locale(&mut app, locale);

		let hud = app.world().resource::<Hud>();
		let embedded = Hud::from_manifest(locale, &super::EMBEDDED).unwrap();
		assert_eq!(hud.locale(), locale);
		assert_eq!(hud.msg_title(), embedded.msg_title());
	}
}

#[test]
fn group_chain_and_direct_resources_share_data_after_update_and_after_switch() {
	let mut app = app();
	app.add_systems(Update, observe);

	for &locale in Translations::locales() {
		if locale != Locale::En {
			app.world_mut()
				.resource_mut::<Localization<Translations, localization_runtime::Full>>()
				.set_locale(locale);
			wait_for_locale(&mut app, locale);
		}

		let root: &Translations = app.world().resource();
		let presentation: &texts::Presentation = app.world().resource();
		let direct: &texts::presentation::Hud = app.world().resource();
		let nested: &texts::presentation::Hud = root.presentation().hud();
		let catalog: &texts::Catalog = app.world().resource();
		assert_eq!(root.locale(), locale);
		assert_eq!(catalog.msg_title(), root.catalog().msg_title());
		assert_eq!(direct.msg_title(), presentation.hud().msg_title());
		assert!(
			std::ptr::eq(&**direct, &**nested),
			"parsed bundles should be shared, not cloned"
		);
	}

	app.update();
	assert!(!app.world().resource::<Observations>().0.last().unwrap().1);
	let unchanged_locale = app
		.world()
		.resource::<Localization<Translations, localization_runtime::Full>>()
		.locale();

	app.world_mut()
		.resource_mut::<Localization<Translations, localization_runtime::Full>>()
		.set_locale(unchanged_locale);
	app.update();
	assert!(!app.world().resource::<Observations>().0.last().unwrap().1);
}

#[test]
fn an_update_language_change_keeps_consumers_coherent_until_publication() {
	fn switch(mut texts: ResMut<Localization<Translations, localization_runtime::Full>>) {
		texts.set_locale(Locale::Es);
	}

	let mut app = app();
	app.add_systems(Update, switch)
		.add_systems(PostUpdate, observe.after(LocalizationSystems::Refresh));
	wait_for_locale(&mut app, Locale::Es);
	let observations = &app.world().resource::<Observations>().0;
	assert!(
		observations
			.iter()
			.all(|(title, _)| { title == "Flight HUD" || title == "Panel de vuelo" })
	);
	assert_eq!(observations.last().unwrap().0, "Panel de vuelo");
}

#[test]
fn duplicate_local_keys_have_independent_types_references_attributes_and_structured_results() {
	let catalog = super::load(Locale::En);
	let presentation: &texts::Presentation = catalog.presentation();
	let hud: &texts::presentation::Hud = presentation.hud();
	let panel: &texts::presentation::Panel = presentation.panel();
	assert_eq!(hud.msg_title(), "Flight HUD");
	assert_eq!(panel.msg_title(), "Settings panel");
	assert!(hud.msg_detail("Ada").to_string().contains("Ada"));
	assert!(panel.msg_detail(42).to_string().contains("42"));
	assert_eq!(hud.msg_caption(), hud.msg_title());
	assert_eq!(hud.msg_caption_hint(), "Visible HUD");
	let prompt: texts::presentation::HudPrompt = hud.msg_prompt();
	assert!(prompt.s0.to_string().contains("Press"));
	let raw =
		super::raw::Translations::from_manifest(super::raw::Locale::En, &texts::embed_manifest!())
			.unwrap();
	let raw_prompt: super::raw::presentation::HudPrompt = raw.presentation().hud().msg_prompt();
	assert_eq!(prompt.s0, raw_prompt.s0);
}

#[test]
fn module_paths_are_order_independent_and_missing_extra_or_duplicate_inputs_are_rejected() {
	let mut modules: Vec<_> = super::modules(Locale::En);
	modules.reverse();
	assert_eq!(
		Translations::from_modules(Locale::En, &modules)
			.unwrap()
			.presentation()
			.hud()
			.msg_title(),
		"Flight HUD"
	);
	let removed = modules.pop().unwrap();
	assert!(
		Translations::from_modules(Locale::En, &modules)
			.err()
			.unwrap()
			.to_string()
			.contains("missing")
	);
	modules.push(removed);
	modules.push(removed);
	assert!(
		Translations::from_modules(Locale::En, &modules)
			.err()
			.unwrap()
			.to_string()
			.contains("duplicate")
	);
	modules.pop();
	modules.push(("unexpected.ftl", "title = Surprise"));
	assert!(
		Translations::from_modules(Locale::En, &modules)
			.err()
			.unwrap()
			.to_string()
			.contains("unexpected")
	);
}

fn wait_for_locale(app: &mut App, locale: Locale) {
	let deadline = Instant::now() + Duration::from_secs(10);

	loop {
		app.update();

		if app
			.world()
			.get_resource::<Translations>()
			.is_some_and(|catalog| catalog.locale() == locale)
		{
			return;
		}

		assert!(
			Instant::now() < deadline,
			"resource locale switch timed out"
		);
		std::thread::sleep(Duration::from_millis(1));
	}
}
