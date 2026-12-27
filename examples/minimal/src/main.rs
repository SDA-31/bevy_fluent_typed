use bevy_fluent_typed::bevy::{app::AppExit, asset::AssetPlugin, prelude::*};
use bevy_fluent_typed::{CatalogUpdate, CatalogUpdateReader, LocalizationPlugin};

bevy_fluent_typed::translations!(mod texts);

fn main() -> AppExit {
	App::new()
		.add_plugins((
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
		.add_systems(Startup, show_title)
		.add_systems(Update, report_failure)
		.run()
}

fn show_title(hud: Res<texts::presentation::Hud>, mut exit: MessageWriter<AppExit>) {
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
