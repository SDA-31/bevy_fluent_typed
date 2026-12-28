//! Headless dependency injection of application-owned ICU4X formatters.
mod formatting;

use bevy_fluent_typed::bevy::{
	asset::AssetPlugin, ecs::schedule::common_conditions::resource_exists_and_changed, prelude::*,
};
use bevy_fluent_typed::{
	CatalogUpdate, CatalogUpdateReader, FluentCatalog, Localization, LocalizationPlugin,
};
use icu_decimal::options::GroupingStrategy;
use std::time::Duration;
use texts::{Translations, presentation::Hud};

bevy_fluent_typed::translations!(mod texts);

texts::embed_manifest! {
	const EMBEDDED = Translations;
}

fn main() -> Result<AppExit, Box<dyn std::error::Error>> {
	let formats = formatting::NumberFormats::try_new(GroupingStrategy::Auto)?;
	let mut app = App::new();
	app.add_plugins((MinimalPlugins, AssetPlugin::default()))
		.insert_resource(formats)
		.insert_resource(Localization::<Translations>::new(
			Translations::locales()[0],
		))
		.add_plugins(LocalizationPlugin::<Translations>::new(EMBEDDED))
		.add_systems(Startup, formatting::spawn_labels)
		.add_systems(Update, report_failure)
		.add_systems(Last, show_labels.run_if(resource_exists_and_changed::<Hud>));

	Ok(app.run())
}

// Each switch refreshes the same two entities using the original formatters.
fn show_labels(
	labels: Res<formatting::Labels>,
	damage: Query<&Text>,
	chance: Query<&Text2d>,
	mut language: ResMut<Localization<Translations>>,
	mut exit: MessageWriter<AppExit>,
) {
	if language.prepared_locale().is_some() {
		return;
	}

	let damage = &damage.get(labels.damage).unwrap().0;
	let chance = &chance.get(labels.chance).unwrap().0;
	let locale = language.locale();
	println!("{locale}: {damage} | {chance}");

	if let Some(pair) = Translations::locales()
		.windows(2)
		.find(|pair| pair[0] == locale)
	{
		language.set_locale(pair[1]);
	} else {
		exit.write(AppExit::Success);
	}
}

fn report_failure(
	mut updates: CatalogUpdateReader<Translations>,
	time: Res<Time<Real>>,
	mut exit: MessageWriter<AppExit>,
) {
	for update in updates.read() {
		if let CatalogUpdate::Rejected { path, error, .. } = update {
			eprintln!("{path}: {error}");
			exit.write(AppExit::error());
			return;
		}
	}

	if time.elapsed() >= Duration::from_secs(10) {
		eprintln!("Timed out waiting for translations");
		exit.write(AppExit::error());
	}
}
