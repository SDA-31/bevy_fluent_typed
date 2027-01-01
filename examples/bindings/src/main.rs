//! Native text and application components use the same default-initialized binding.
mod scenario;
mod widgets;

use bevy_fluent_typed::LocalizationPlugin;
use bevy_fluent_typed::bevy::{
	asset::AssetPlugin,
	prelude::{App, AppExit, MinimalPlugins, Startup},
};
use widgets::spawn_widgets;

bevy_fluent_typed::translations!(mod texts);

texts::embed_manifest! {
	const EMBEDDED = Translations;
}

fn main() -> Result<AppExit, String> {
	let cache_policy = scenario::cache_policy()?;
	let mut app = App::new();
	app.add_plugins((
		MinimalPlugins,
		AssetPlugin::default(),
		LocalizationPlugin::<texts::Translations>::new(EMBEDDED).with_cache_policy(cache_policy),
	));
	app.add_systems(Startup, spawn_widgets)
		.add_plugins(scenario::demo);

	Ok(app.run())
}
