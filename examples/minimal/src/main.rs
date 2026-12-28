use bevy_fluent_typed::bevy::{app::AppExit, asset::AssetPlugin, prelude::*};
use bevy_fluent_typed::{CatalogUpdate, CatalogUpdateReader, LocalizationPlugin, Localized};
use texts::presentation::Hud;

bevy_fluent_typed::translations!(mod texts);

fn main() -> AppExit {
	app().run()
}

fn app() -> App {
	let mut app = App::new();

	app.add_plugins((
		MinimalPlugins,
		AssetPlugin {
			file_path: if std::env::var_os("BEVY_ASSET_ROOT").is_some() {
				".".into()
			} else {
				env!("CARGO_MANIFEST_DIR").into()
			},
			..default()
		},
		LocalizationPlugin::<texts::Translations>::new(texts::manifest()),
	))
	.add_systems(Startup, spawn_title)
	.add_systems(Startup, show_title)
	.add_systems(Update, report_failure);

	app
}

fn spawn_title(mut commands: Commands) {
	commands.spawn((
		Text::default(),
		Localized::<Text, Hud>::new(|hud| hud.msg_title()),
	));
}

fn show_title(hud: Res<Hud>, mut exit: MessageWriter<AppExit>) {
	println!("{}", hud.msg_title());
	exit.write(AppExit::Success);
}

fn report_failure(
	mut updates: CatalogUpdateReader<texts::Translations>,
	mut exit: MessageWriter<AppExit>,
) {
	for update in updates.read() {
		if let CatalogUpdate::Rejected { path, error, .. } = update {
			eprintln!("{path} ({:?}): {error}", error.stage());
			exit.write(AppExit::error());
		}
	}
}

#[cfg(test)]
mod tests;
