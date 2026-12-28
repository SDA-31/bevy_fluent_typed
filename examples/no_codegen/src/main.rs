mod texts;

#[cfg(feature = "bevy-0-16")]
use bevy_fluent_typed::bevy::prelude::EventWriter as MessageWriter;
use bevy_fluent_typed::bevy::{
	ecs::schedule::common_conditions::resource_exists_and_changed, prelude::*,
};
use bevy_fluent_typed::{
	CatalogUpdate, CatalogUpdateReader, Localization, LocalizationPlugin, Localized,
};
use texts::Texts;

fn main() -> AppExit {
	App::new()
		.add_plugins((MinimalPlugins, embedded_catalog()))
		.add_systems(Startup, spawn_greeting)
		.add_systems(Update, report_failure)
		.add_systems(
			Last,
			show_greeting.run_if(resource_exists_and_changed::<Texts>),
		)
		.run()
}

fn spawn_greeting(mut commands: Commands) {
	commands.spawn((
		Text::default(),
		Localized::<Text, Texts>::new(|texts| texts.hello.clone()),
	));
}

// Last runs after the plugin updates the label in PostUpdate.
fn show_greeting(
	label: Single<&Text>,
	mut localization: ResMut<Localization<Texts>>,
	mut exit: MessageWriter<AppExit>,
) {
	println!("{}", label.0);

	match localization.locale() {
		"en" => localization.set_locale("es"),
		"es" => localization.set_locale("ru"),
		_ => {
			exit.write(AppExit::Success);
		}
	}
}

fn report_failure(mut updates: CatalogUpdateReader<Texts>, mut exit: MessageWriter<AppExit>) {
	for update in updates.read() {
		if let CatalogUpdate::Rejected { path, error, .. } = update {
			eprintln!("{path}: {error}");
			exit.write(AppExit::error());
		}
	}
}

fn embedded_catalog() -> LocalizationPlugin<Texts> {
	LocalizationPlugin::from_bytes([
		(
			"en",
			Texts::PATH,
			include_bytes!("../assets/localizations/en/ui/greeting.ftl").as_slice(),
		),
		(
			"es",
			Texts::PATH,
			include_bytes!("../assets/localizations/es/ui/greeting.ftl").as_slice(),
		),
		(
			"ru",
			Texts::PATH,
			include_bytes!("../assets/localizations/ru/ui/greeting.ftl").as_slice(),
		),
	])
	.expect("embedded files match the catalog")
}
