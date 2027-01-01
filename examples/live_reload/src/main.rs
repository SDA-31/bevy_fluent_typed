//! Run once without a GPU, or use --watch and edit this example's FTL files.
mod console;

use bevy_fluent_typed::bevy::{app::ScheduleRunnerPlugin, asset::AssetPlugin, prelude::*};
use bevy_fluent_typed::{
	FluentCatalog, Localization, LocalizationManifest, LocalizationPlugin, Localized, ModuleStatus,
	View,
};
use std::{path::Path, time::Duration};
use texts::{Translations, presentation::Hud};

bevy_fluent_typed::translations!(mod texts);

fn main() -> Result<AppExit, String> {
	let watch = std::env::args().any(|argument| argument == "--watch");
	let root = Path::new(env!("CARGO_MANIFEST_DIR"));
	// Unix watcher events can resolve symlinks (notably macOS /var -> /private/var).
	// Give Bevy the same physical root so its prefix comparison remains valid.
	#[cfg(unix)]
	let root = root.canonicalize().map_err(|error| error.to_string())?;

	// The watcher root is the package itself, even when launched outside Cargo.
	let manifest =
		LocalizationManifest::from_config(texts::manifest().config().clone(), texts::MANIFEST_PATH);
	let mut app = App::new();
	app.add_plugins((
		MinimalPlugins.set(ScheduleRunnerPlugin::run_loop(Duration::from_millis(16))),
		AssetPlugin {
			file_path: root.to_string_lossy().into_owned(),
			watch_for_changes_override: Some(watch),
			..default()
		},
	));

	if watch {
		app.add_systems(Last, console::print_changes)
			.add_systems(Update, console::report_edits);
	} else {
		// Visit every language in catalog order, even if the watch default changes.
		app.insert_resource(Localization::<Translations>::new(
			Translations::locales()[0],
		))
		.add_systems(Last, console::next_language.run_if(hud_ready))
		.add_systems(Update, console::report_failure);
	}

	app.add_plugins(LocalizationPlugin::<Translations>::new(manifest))
		.add_systems(Startup, spawn_label);

	Ok(app.run())
}

fn hud_ready(language: Res<Localization<Translations>>) -> bool {
	language.status::<View<Hud>>() == ModuleStatus::Ready
}

fn spawn_label(mut commands: Commands) {
	commands.spawn((
		Text::default(),
		Localized::<Text, Hud>::new(|hud| hud.msg_detail("Ada")),
	));
}
