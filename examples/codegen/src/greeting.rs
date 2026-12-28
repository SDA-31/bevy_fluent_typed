use crate::texts::{Locale, Translations, ui::Greeting};
use bevy_fluent_typed::bevy::{
	ecs::schedule::common_conditions::resource_exists_and_changed, prelude::*,
};
use bevy_fluent_typed::{CatalogUpdate, CatalogUpdateReader, Localization, Localized};
use std::time::Duration;

pub(super) fn demo(app: &mut App) {
	app.add_systems(Startup, spawn_greeting)
		.add_systems(Update, report_failure)
		.add_systems(
			Last,
			show_greeting.run_if(resource_exists_and_changed::<Greeting>),
		);
}

fn spawn_greeting(mut commands: Commands) {
	commands.spawn((
		Text::default(),
		Localized::<Text, Greeting>::new(|greeting| greeting.msg_hello()),
	));
}

// Last sees the label after the binding refreshes it in PostUpdate.
fn show_greeting(
	label: Single<&Text>,
	mut language: ResMut<Localization<Translations>>,
	mut exit: MessageWriter<AppExit>,
) {
	if language.prepared_locale().is_some() {
		return;
	}

	println!("{}", label.0);

	match language.locale() {
		Locale::En => language.set_locale(Locale::Es),
		Locale::Es => language.set_locale(Locale::Ru),
		Locale::Ru => {
			exit.write(AppExit::Success);
		}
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
