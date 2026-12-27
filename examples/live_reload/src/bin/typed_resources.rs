//! Typed catalog resources, chained borrows and language-switchable Bevy text.

use bevy_fluent_typed::bevy::{asset::AssetPlugin, prelude::*};
use bevy_fluent_typed::{Localization, LocalizationPlugin, Localized};
use std::time::{Duration, Instant};

bevy_fluent_typed::translations!(mod texts);

texts::embed_manifest! {
	const EMBEDDED = Translations;
}

fn main() {
	let mut app = App::new();
	let initial = texts::Locale::En;

	// Start in English even if the file watcher uses a different default.
	app.add_plugins((MinimalPlugins, AssetPlugin::default()))
		.insert_resource(Localization::<texts::Translations>::new(initial))
		.add_plugins(LocalizationPlugin::<texts::Translations>::new(EMBEDDED))
		.add_systems(Startup, show_hud);
	app.finish();
	app.cleanup();
	wait_for_hud(&mut app, initial);

	app.world_mut()
		.resource_mut::<Localization<texts::Translations>>()
		.set_locale(texts::Locale::Es);
	wait_for_hud(&mut app, texts::Locale::Es);

	// Direct resources and existing text bindings follow the same language switch.
	let hud: &texts::presentation::Hud = app.world().resource();
	println!("{}", hud.msg_title());

	let mut labels = app.world_mut().query::<&Text>();
	let label = labels.single(app.world()).expect("one localized label");
	println!("{}", label.0);
}

fn show_hud(mut commands: Commands, translations: Res<texts::Translations>) {
	// This demonstration explicitly consumes the whole tree for chained borrows.
	let presentation: &texts::Presentation = translations.presentation();
	let hud: &texts::presentation::Hud = presentation.hud();
	println!("{}: {}", hud.msg_title(), hud.msg_detail("Ada"));

	commands.spawn((
		Text::default(),
		Localized::<Text, texts::presentation::Hud>::new(|hud| hud.msg_detail("Ada")),
	));
}

fn wait_for_hud(app: &mut App, locale: texts::Locale) {
	let deadline = Instant::now() + Duration::from_secs(10);

	// This headless demo drives Bevy frames manually; normal apps use App::run().
	// Each update lets Bevy publish completed loads and refresh localized text.
	loop {
		app.update();
		let mut labels = app.world_mut().query::<&Text>();

		if app
			.world()
			.resource::<Localization<texts::Translations>>()
			.locale()
			== locale
			&& app.world().contains_resource::<texts::presentation::Hud>()
			&& labels.iter(app.world()).any(|text| !text.0.is_empty())
		{
			return;
		}

		assert!(Instant::now() < deadline, "HUD translation load timed out");
		std::thread::sleep(Duration::from_millis(1));
	}
}
