mod greeting;

use bevy_fluent_typed::LocalizationPlugin;
use bevy_fluent_typed::bevy::{asset::AssetPlugin, prelude::*};

bevy_fluent_typed::translations!(mod texts);

texts::embed_manifest! {
	const EMBEDDED = Translations;
}

fn main() -> AppExit {
	App::new()
		.add_plugins((
			MinimalPlugins,
			AssetPlugin::default(),
			LocalizationPlugin::<texts::Translations>::new(EMBEDDED),
		))
		.add_plugins(greeting::demo)
		.run()
}
