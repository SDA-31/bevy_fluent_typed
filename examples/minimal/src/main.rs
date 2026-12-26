use bevy_fluent_typed::LocalizationPlugin;
use bevy_fluent_typed::bevy::{app::AppExit, asset::AssetPlugin, prelude::*};

bevy_fluent_typed::translations!(mod texts);

fn main() -> AppExit {
	App::new()
		.add_plugins((
			MinimalPlugins,
			AssetPlugin {
				file_path: env!("CARGO_MANIFEST_DIR").into(),
				..default()
			},
			LocalizationPlugin::<texts::Translations>::new(texts::manifest()),
		))
		.add_systems(Startup, show_title)
		.run()
}

fn show_title(hud: Res<texts::presentation::Hud>, mut exit: MessageWriter<AppExit>) {
	println!("{}", hud.msg_title());
	exit.write(AppExit::Success);
}
