bevy_fluent_typed::translations!(mod texts);

#[path = "support/application.rs"]
mod application;
#[path = "../src/source.rs"]
mod source;

use application::Outcomes;
use bevy_fluent_typed::{
	FluentScope, Localization, ReloadCatalogs,
	bevy::{asset::io::memory::Dir, prelude::*},
};
use std::path::Path;

const HUD: &str = "localizations/translations/en/ui/hud.ftl";
const PANEL: &str = "localizations/translations/en/ui/panel.ftl";

fn app(files: Dir) -> App {
	let mut app = application::app(files);
	// Check every completed frame, not just the final result of the asynchronous load.
	app.add_systems(Last, assert_coherent);
	app
}

fn assert_coherent(world: &mut World) {
	let Some(root) = world.get_resource::<texts::Translations>() else {
		assert!(world.query::<&Text>().single(world).unwrap().0.is_empty());
		assert!(world.query::<&Text2d>().single(world).unwrap().0.is_empty());
		return;
	};
	let hud = world.resource::<texts::ui::Hud>();
	let panel = world.resource::<texts::ui::Panel>();
	assert!(std::ptr::eq(&**hud, &**root.ui().hud()));
	assert!(std::ptr::eq(&**panel, &**root.ui().panel()));
	let hud = hud.msg_title();
	let panel = panel.msg_title();
	assert_eq!(world.query::<&Text>().single(world).unwrap().0, hud);
	assert_eq!(world.query::<&Text2d>().single(world).unwrap().0, panel);
}

fn reload(app: &mut App) {
	*app.world_mut().resource_mut::<Outcomes>() = Default::default();
	app.world_mut()
		.write_message(ReloadCatalogs::<texts::Translations>::default());
	application::wait_for_load(app);
}

#[test]
fn named_source_publishes_generated_resources_and_existing_text_without_watching() {
	let files = source::files();
	files.insert_asset_text(Path::new(HUD), "title = External HUD\n");
	files.insert_asset_text(Path::new(PANEL), "title = External panel\n");
	let mut app = app(files.clone());
	assert!(!app.world().contains_resource::<texts::ui::Hud>());
	application::wait_for_load(&mut app);
	assert_eq!(
		app.world().resource::<Outcomes>().loaded.len(),
		texts::Translations::module_paths().len()
	);
	assert!(app.world().resource::<Outcomes>().rejected.is_empty());
	assert_eq!(
		app.world().resource::<texts::ui::Hud>().msg_title(),
		"External HUD"
	);
	assert_eq!(
		app.world().resource::<texts::ui::Panel>().msg_title(),
		"External panel"
	);
	let unchanged = app.world().resource::<texts::ui::Hud>().clone();
	reload(&mut app);
	assert!(!std::ptr::eq(
		&*unchanged,
		&**app.world().resource::<texts::ui::Hud>()
	));

	files.insert_asset_text(Path::new(HUD), include_str!("fixtures/en/hud.ftl"));
	reload(&mut app);
	assert_eq!(
		app.world().resource::<texts::ui::Hud>().msg_title(),
		"Ready to explore"
	);
	app.world_mut()
		.resource_mut::<Localization<texts::Translations>>()
		.set_locale(texts::Locale::Ru);
	*app.world_mut().resource_mut::<Outcomes>() = Default::default();
	application::wait_for_locale(&mut app, texts::Locale::Ru);
	assert_eq!(
		app.world().resource::<texts::ui::Hud>().msg_title(),
		"Готово"
	);
	app.world_mut()
		.resource_mut::<Localization<texts::Translations>>()
		.set_locale(texts::Locale::En);
	*app.world_mut().resource_mut::<Outcomes>() = Default::default();
	application::wait_for_locale(&mut app, texts::Locale::En);
	assert_eq!(
		app.world().resource::<texts::ui::Hud>().msg_title(),
		"Ready to explore"
	);
}

#[test]
fn invalid_module_retains_its_value_while_independent_siblings_publish() {
	let files = source::files();
	files.insert_asset_text(Path::new(HUD), "title = Last good HUD\n");
	let mut app = app(files.clone());
	application::wait_for_load(&mut app);
	let previous = app.world().resource::<texts::ui::Hud>().clone();
	files.insert_asset_text(Path::new(HUD), "title = Pending HUD\n");
	files.insert_asset_text(Path::new(PANEL), "title = { $unexpected }\n");
	files.insert_asset_text(
		Path::new("localizations/translations/es/ui/hud.ftl"),
		"title = Actualizado\n",
	);
	reload(&mut app);
	assert_eq!(
		app.world().resource::<Outcomes>().rejected,
		[Some(texts::Locale::En)]
	);
	assert_eq!(previous.msg_title(), "Last good HUD");
	assert_eq!(
		app.world().resource::<texts::ui::Hud>().msg_title(),
		"Pending HUD"
	);
	assert_eq!(
		app.world().resource::<texts::ui::Panel>().msg_title(),
		"Equipment"
	);
	app.world_mut()
		.resource_mut::<Localization<texts::Translations>>()
		.set_locale(texts::Locale::Es);
	*app.world_mut().resource_mut::<Outcomes>() = Default::default();
	application::wait_for_locale(&mut app, texts::Locale::Es);
	assert_eq!(
		app.world().resource::<texts::ui::Hud>().msg_title(),
		"Actualizado"
	);

	files.insert_asset_text(Path::new(PANEL), "title = Recovered panel\n");
	reload(&mut app);
	assert!(app.world().resource::<Outcomes>().rejected.is_empty());
	assert_eq!(
		app.world().resource::<texts::ui::Hud>().msg_title(),
		"Actualizado"
	);
	app.world_mut()
		.resource_mut::<Localization<texts::Translations>>()
		.set_locale(texts::Locale::En);
	*app.world_mut().resource_mut::<Outcomes>() = Default::default();
	application::wait_for_locale(&mut app, texts::Locale::En);
	assert_eq!(
		app.world().resource::<texts::ui::Hud>().msg_title(),
		"Pending HUD"
	);
	assert_eq!(
		app.world().resource::<texts::ui::Panel>().msg_title(),
		"Recovered panel"
	);
}

#[test]
fn missing_source_data_at_start_can_be_installed_and_explicitly_retried() {
	let files = Dir::default();
	let mut app = app(files.clone());
	application::wait_for_load(&mut app);
	assert_eq!(
		app.world().resource::<Outcomes>().rejected.len(),
		texts::Translations::module_paths().len()
	);
	assert!(!app.world().contains_resource::<texts::ui::Hud>());
	files.insert_asset_text(
		Path::new("localizations/localization.toml"),
		texts::CATALOG_CONFIG,
	);

	for (locale, path, source) in texts::embed_manifest!().embedded_modules().unwrap() {
		files.insert_asset_text(
			&Path::new("localizations/translations")
				.join(locale)
				.join(path),
			std::str::from_utf8(source).unwrap(),
		);
	}

	files.insert_asset_text(Path::new(HUD), "title = Installed later\n");
	reload(&mut app);
	assert!(app.world().resource::<Outcomes>().rejected.is_empty());
	assert_eq!(
		app.world().resource::<Outcomes>().loaded.len(),
		texts::Translations::module_paths().len()
	);
	assert_eq!(
		app.world().resource::<texts::ui::Hud>().msg_title(),
		"Installed later"
	);
}

#[test]
fn source_contract_is_not_reread_and_module_io_failures_preserve_last_good_values() {
	let files = source::files();
	files.insert_asset_text(Path::new(HUD), "title = Last good HUD\n");
	let mut app = app(files.clone());
	application::wait_for_load(&mut app);
	files.insert_asset_text(Path::new("localizations/localization.toml"), "invalid TOML");
	reload(&mut app);
	assert!(app.world().resource::<Outcomes>().rejected.is_empty());
	assert_eq!(
		app.world().resource::<texts::ui::Hud>().msg_title(),
		"Last good HUD"
	);

	files.insert_asset_text(
		Path::new("localizations/localization.toml"),
		texts::CATALOG_CONFIG,
	);
	files.remove_asset(Path::new(PANEL));
	reload(&mut app);
	assert_eq!(
		app.world().resource::<Outcomes>().rejected,
		[Some(texts::Locale::En)]
	);
	assert_eq!(
		app.world().resource::<texts::ui::Hud>().msg_title(),
		"Last good HUD"
	);

	files.insert_asset(Path::new(PANEL), vec![0xff]);
	reload(&mut app);
	assert_eq!(
		app.world().resource::<Outcomes>().rejected,
		[Some(texts::Locale::En)]
	);
	assert_eq!(
		app.world().resource::<texts::ui::Hud>().msg_title(),
		"Last good HUD"
	);

	files.insert_asset_text(Path::new(PANEL), "title = Recovered panel\n");
	reload(&mut app);
	assert!(app.world().resource::<Outcomes>().rejected.is_empty());
	assert_eq!(
		app.world().resource::<texts::ui::Panel>().msg_title(),
		"Recovered panel"
	);
}

#[path = "support/requests.rs"]
mod requests;

fn load_one<S: FluentScope<Catalog = texts::Translations>>(
	files: Dir,
	locale: texts::Locale,
	expected: &Path,
) -> (App, bevy_fluent_typed::ModuleStatus) {
	use bevy_fluent_typed::bevy::asset::io::{AssetSourceBuilder, memory::MemoryAssetReader};
	use bevy_fluent_typed::{LocalizationManifest, LocalizationPlugin, Manual, ModuleStatus};
	use std::time::{Duration, Instant};

	const LOAD_TIMEOUT: Duration = Duration::from_secs(10);
	const POLL_INTERVAL: Duration = Duration::from_millis(5);

	let reads = requests::Reads::default();
	let tracking = reads.clone();
	let source = AssetSourceBuilder::new(move || {
		Box::new(requests::Reader {
			inner: MemoryAssetReader {
				root: files.clone(),
			},
			reads: tracking.clone(),
		})
	});
	let manifest = LocalizationManifest::parse(
		texts::CATALOG_CONFIG,
		"translations://localizations/localization.toml",
	)
	.unwrap();
	let mut app = App::new();
	app.register_asset_source("translations", source)
		.insert_resource(Localization::<texts::Translations, Manual>::new(locale))
		.add_plugins((
			MinimalPlugins,
			AssetPlugin {
				watch_for_changes_override: Some(false),
				..default()
			},
			LocalizationPlugin::<texts::Translations, Manual>::new(manifest),
		));
	app.finish();
	app.cleanup();
	app.world_mut()
		.resource_mut::<Localization<texts::Translations, Manual>>()
		.load::<S>();
	let deadline = Instant::now() + LOAD_TIMEOUT;

	loop {
		app.update();
		let status = app
			.world()
			.resource::<Localization<texts::Translations, Manual>>()
			.status::<S>();

		if matches!(status, ModuleStatus::Ready | ModuleStatus::Failed(_)) {
			assert_eq!(reads.lock().unwrap().as_slice(), [expected]);
			return (app, status);
		}

		assert!(
			Instant::now() < deadline,
			"catalog load timed out: {status:?}"
		);
		std::thread::sleep(POLL_INTERVAL);
	}
}

#[test]
fn asset_server_requests_only_the_selected_language_and_leaf_even_on_failure() {
	use bevy_fluent_typed::{ModuleFailureStage, ModuleStatus};
	use texts::{Locale, ui::Hud};

	let embedded = texts::embed_manifest!();
	let files = Dir::default();
	let path = Path::new("localizations/translations/es/ui/hud.ftl");
	let bytes = embedded.read("es", Hud::PATH).unwrap();
	files.insert_asset(path, bytes.to_vec());
	let (loaded, status) = load_one::<Hud>(files.clone(), Locale::Es, path);
	assert_eq!(status, ModuleStatus::Ready);
	let expected = Hud::from_manifest(Locale::Es, &embedded).unwrap();
	assert_eq!(
		loaded.world().resource::<Hud>().msg_title(),
		expected.msg_title()
	);

	files.insert_asset(
		Path::new(HUD),
		embedded.read("en", Hud::PATH).unwrap().to_vec(),
	);
	files.remove_asset(path);

	for stage in [ModuleFailureStage::Load, ModuleFailureStage::Parse] {
		if stage == ModuleFailureStage::Parse {
			files.insert_asset_text(path, "title = { $unexpected }\n");
		}

		let (rejected, status) = load_one::<Hud>(files.clone(), Locale::Es, path);
		let ModuleStatus::Failed(error) = status else {
			panic!("expected {stage:?} failure, got {status:?}");
		};

		assert_eq!(error.stage(), stage, "{error}");
		assert!(!rejected.world().contains_resource::<Hud>());
	}
}
