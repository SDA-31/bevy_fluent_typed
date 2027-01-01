//! Exercise generated calls with a renamed dependency and real nested catalogs.
use localization_runtime::bevy::prelude::*;
use localization_runtime::{Localization, LocalizationPlugin, Manual, ModuleStatus, ScopeCommands};

#[allow(dead_code, clippy::derivable_impls, clippy::too_many_arguments)]
mod texts {
	use localization_runtime as __fluent_runtime;

	include!(concat!(env!("OUT_DIR"), "/external/bevy_catalog.rs"));
}

use texts::{
	Inventory, Locale, Menu, Story, Translations, story::Dialogue, story::dialogue::Subtitles,
};

fn catalog() -> Translations {
	Translations::from_manifest(Locale::Es, &texts::embed_manifest!()).unwrap()
}

#[test]
fn generated_commands_preserve_navigation_and_do_not_borrow_the_snapshot() {
	let mut world = World::new();
	world.insert_resource(Localization::<Translations, Manual>::default());

	{
		let mut commands = world.commands();
		let root = catalog();
		let inventory = root.inventory();
		let other = root.ui().inventory();
		assert_eq!(inventory.load().msg_title(), "Cargar");
		assert_eq!(other.msg_title(), "Inventario");
		commands.queue(Inventory::_load());
		commands.queue(inventory._load());
		commands.queue(inventory.unload());
		commands.queue(Inventory::with_locale(Locale::En).load());
		commands.queue(Inventory::unload());
		commands.queue(inventory.with_locale(Locale::Es).load());
		commands.queue(inventory.reset_locale());
		commands.queue(inventory.with_fallback_locale(Locale::En));
		commands.queue(other.without_fallback_locale());
		commands.queue(other.reset_fallback_locale());
		commands.queue(texts::ui::Inventory::load());
		commands.queue(other.unload());
		commands.queue(Translations::with_fallback_locale(Locale::En));
		commands.queue(root.without_fallback_locale());
		commands.queue(Translations::reset_fallback_locale());
		commands.queue(root.load());
		commands.queue(Translations::unload());
		commands.queue(root.story().dialogue().with_locale(Locale::En));
		commands.queue(Story::with_locale(Locale::Es));
		commands.queue(Dialogue::reset_locale());
		commands.queue(Subtitles::load());
		commands.queue(root.story().dialogue().subtitles().unload());
	}

	world.flush();
	assert_eq!(
		world
			.resource::<Localization<Translations, Manual>>()
			.locale(),
		Locale::Es
	);
}

fn manual_app() -> App {
	let mut app = App::new();
	app.add_plugins((
		MinimalPlugins,
		AssetPlugin::default(),
		LocalizationPlugin::<Translations, Manual>::new(texts::embed_manifest!()),
	));
	app.finish();
	app.cleanup();
	app
}

#[test]
fn overlapping_groups_and_same_named_branches_retain_their_own_requests() {
	let mut app = manual_app();
	let root = catalog();

	{
		let mut commands = app.world_mut().commands();
		commands.queue(Inventory::_load());
		commands.queue(root.ui().inventory().load());
		commands.queue(Story::with_locale(Locale::Es).load());
		commands.queue(root.story().dialogue().load());
	}

	app.world_mut().flush();
	app.update();
	assert_eq!(
		app.world().resource::<Inventory>().load().msg_title(),
		"Cargar"
	);
	assert!(app.world().contains_resource::<Story>());

	{
		let mut commands = app.world_mut().commands();
		commands.queue(root.inventory().unload());
		commands.queue(Story::unload());
	}

	app.world_mut().flush();
	app.update();
	assert!(!app.world().contains_resource::<Inventory>());
	assert_eq!(
		app.world().resource::<texts::ui::Inventory>().msg_title(),
		"Inventario"
	);
	assert!(app.world().contains_resource::<Subtitles>());

	app.world_mut().commands().queue(Dialogue::unload());
	app.world_mut()
		.commands()
		.queue(texts::ui::Inventory::unload());
	app.world_mut().flush();
	app.update();
	assert!(!app.world().contains_resource::<Subtitles>());
	assert!(!app.world().contains_resource::<texts::ui::Inventory>());
}

#[test]
fn generated_load_and_unload_share_the_controller_pin_and_preserve_preview() {
	type State = Localization<Translations, Manual>;
	let mut app = manual_app();
	let menu = catalog().menu().clone();

	app.world_mut()
		.commands()
		.queue(Menu::with_locale(Locale::Es));
	app.world_mut().flush();
	app.update();
	assert_eq!(
		app.world().resource::<State>().status::<Menu>(),
		ModuleStatus::Unloaded
	);

	let mut state = app.world_mut().resource_mut::<State>();
	state.for_locale_mut(Locale::En).load::<Menu>();
	state.load::<Menu>();
	app.world_mut().commands().queue(menu.load());
	app.world_mut().flush();
	app.update();
	assert_eq!(app.world().resource::<Menu>().msg_play(), "Jugar");

	app.world_mut().commands().queue(Menu::unload());
	app.world_mut().flush();
	app.update();
	assert!(!app.world().contains_resource::<Menu>());
	assert_eq!(
		app.world()
			.resource::<State>()
			.for_locale(Locale::En)
			.menu()
			.unwrap()
			.msg_play(),
		"Play"
	);
	app.world_mut().commands().queue(Menu::load());
	app.world_mut().flush();
	app.update();
	assert!(app.world().contains_resource::<Menu>());

	let mut state = app.world_mut().resource_mut::<State>();
	state.unload::<Menu>();
	state.for_locale_mut(Locale::En).unload::<Menu>();
	app.update();
	assert!(!app.world().contains_resource::<Menu>());
	assert_eq!(
		app.world()
			.resource::<State>()
			.for_locale(Locale::En)
			.status::<Menu>(),
		ModuleStatus::Unloaded
	);
}
