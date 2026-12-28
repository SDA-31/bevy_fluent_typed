mod texts;

#[cfg(feature = "bevy-0-16")]
use bevy_fluent_typed::bevy::prelude::EventWriter as MessageWriter;
use bevy_fluent_typed::bevy::{
	ecs::schedule::common_conditions::resource_exists_and_changed, prelude::*,
};
use bevy_fluent_typed::{
	CatalogUpdate, CatalogUpdateReader, Localization, LocalizationPlugin, Localized,
};
use texts::{L10n, Texts};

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
		Localized::<Text, Texts>::new(|texts| texts.msg_hello("Ada")),
	));
}

// Last runs after the plugin updates the label in PostUpdate.
fn show_greeting(
	label: Single<&Text>,
	mut localization: ResMut<Localization<Texts>>,
	mut exit: MessageWriter<AppExit>,
) {
	if localization.prepared_locale().is_some() {
		return;
	}

	println!("{}", label.0);

	match localization.locale() {
		L10n::En => localization.set_locale(L10n::Es),
		L10n::Es => localization.set_locale(L10n::Ru),
		L10n::Ru => {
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

// fluent-typed combines the source files for each language into one FTL file.
fn embedded_catalog() -> LocalizationPlugin<Texts> {
	let files = L10n::iter().map(|&locale| {
		let bytes: &[u8] = match locale {
			L10n::En => include_bytes!(concat!(env!("OUT_DIR"), "/en.ftl")),
			L10n::Es => include_bytes!(concat!(env!("OUT_DIR"), "/es.ftl")),
			L10n::Ru => include_bytes!(concat!(env!("OUT_DIR"), "/ru.ftl")),
		};

		(locale, Texts::PATH, bytes)
	});

	LocalizationPlugin::from_bytes(files).expect("one file per generated locale")
}
