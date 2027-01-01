//! Typed catalog resources, chained borrows and language-switchable Bevy text.
use bevy_fluent_typed::bevy::{
	asset::AssetPlugin, ecs::schedule::common_conditions::resource_exists, prelude::*,
};
use bevy_fluent_typed::{
	CatalogUpdate, CatalogUpdateReader, Localization, LocalizationPlugin, Localized,
};
use std::time::Duration;
use texts::{Locale, Translations, presentation::Hud};

bevy_fluent_typed::translations!(mod texts);

texts::embed_manifest! {
	const EMBEDDED = Translations;
}

fn main() -> AppExit {
	App::new()
		.add_plugins((MinimalPlugins, AssetPlugin::default()))
		.insert_resource(Localization::<Translations>::new(Locale::En))
		.add_plugins(LocalizationPlugin::<Translations>::new(EMBEDDED))
		.add_systems(Startup, show_hud)
		.add_systems(Update, report_failure)
		.add_systems(Last, switch_language.run_if(resource_exists::<Hud>))
		.run()
}

fn show_hud(mut commands: Commands, translations: Res<texts::Translations>) {
	// This demonstration explicitly consumes the whole tree for chained borrows.
	let presentation: &texts::Presentation = translations.presentation();
	let hud: &texts::presentation::Hud = presentation.hud();
	println!("{}: {}", hud.msg_title(), hud.msg_detail("Ada"));

	commands.spawn((
		Text::default(),
		Localized::<Text, texts::presentation::Hud>::new(|hud| hud.msg_detail("Ada")),
	));
}

// Read the direct resource and the existing text after the binding refresh.
fn switch_language(
	hud: Res<Hud>,
	label: Single<&Text>,
	mut language: ResMut<Localization<Translations>>,
	mut exit: MessageWriter<AppExit>,
) {
	if language.prepared_locale().is_some() {
		return;
	}

	if hud.locale() == Locale::En {
		language.set_locale(Locale::Es);
		return;
	}

	println!("{}", hud.msg_title());
	println!("{}", label.0);
	exit.write(AppExit::Success);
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
