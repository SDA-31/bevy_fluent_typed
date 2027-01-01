//! Generated accessors with application-supplied bytes.
#[path = "../greeting.rs"]
mod greeting;

use bevy_fluent_typed::LocalizationPlugin;
use bevy_fluent_typed::bevy::prelude::*;

bevy_fluent_typed::translations!(mod texts);

fn main() -> AppExit {
	let plugin = LocalizationPlugin::<texts::Translations>::from_bytes([
		(
			texts::Locale::En,
			texts::ui::Greeting::PATH,
			include_bytes!("../../assets/localizations/en/ui/greeting.ftl").as_slice(),
		),
		(
			texts::Locale::Es,
			texts::ui::Greeting::PATH,
			include_bytes!("../../assets/localizations/es/ui/greeting.ftl").as_slice(),
		),
		(
			texts::Locale::Ru,
			texts::ui::Greeting::PATH,
			include_bytes!("../../assets/localizations/ru/ui/greeting.ftl").as_slice(),
		),
	])
	.expect("known locale/module keys");

	App::new()
		.add_plugins((MinimalPlugins, plugin))
		.add_plugins(greeting::demo)
		.run()
}
