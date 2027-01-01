//! Headless test harness: load outcomes, text bindings and bounded polling.
use crate::texts;
use bevy_fluent_typed::{
	CatalogUpdate, CatalogUpdateReader, FluentScope, Localization, LocalizationManifest,
	LocalizationPlugin, LocalizationSystems, Localized, PreparationStatus,
	bevy::{
		asset::io::{
			AssetSourceBuilder,
			memory::{Dir, MemoryAssetReader},
		},
		ecs as bevy_ecs,
		prelude::*,
	},
};
use std::time::{Duration, Instant};

// Bound asynchronous test loads; these timings are not localization policy.
const LOAD_TIMEOUT: Duration = Duration::from_secs(10);
const POLL_INTERVAL: Duration = Duration::from_millis(5);

#[derive(Resource, Default)]
pub(super) struct Outcomes {
	pub loaded: Vec<texts::Locale>,
	pub rejected: Vec<Option<texts::Locale>>,
	pub errors: Vec<String>,
}

pub(super) fn app(files: Dir) -> App {
	let mut app = App::new();
	// Register before AssetPlugin builds the source registry. Substitute your
	// archive plugin's AssetReader here; the localization API below stays the same.
	app.register_asset_source(
		"translations",
		AssetSourceBuilder::new(move || {
			Box::new(MemoryAssetReader {
				root: files.clone(),
			})
		}),
	)
	.add_plugins((
		MinimalPlugins,
		AssetPlugin {
			watch_for_changes_override: Some(false),
			..default()
		},
	))
	.add_plugins(LocalizationPlugin::<texts::Translations>::new(
		LocalizationManifest::from_config(
			texts::manifest().config().clone(),
			"translations://localizations/localization.toml",
		),
	))
	.init_resource::<Outcomes>()
	.add_systems(PreUpdate, record.after(LocalizationSystems::Publish));
	// The coherence checks read the full tree as well as the two bound labels.
	app.world_mut()
		.resource_mut::<Localization<texts::Translations>>()
		.load::<texts::Translations>();
	app.world_mut().spawn((
		Text::default(),
		Localized::<Text, texts::Translations>::new(|catalog| catalog.ui().hud().msg_title()),
	));
	app.world_mut().spawn((
		Text2d::default(),
		Localized::<Text2d, texts::Translations>::new(|catalog| catalog.ui().panel().msg_title()),
	));
	app.finish();
	app.cleanup();
	app
}

fn record(mut events: CatalogUpdateReader<texts::Translations>, mut outcomes: ResMut<Outcomes>) {
	for event in events.read() {
		match event {
			CatalogUpdate::Loaded { locale, .. } => outcomes.loaded.push(*locale),
			CatalogUpdate::Rejected { locale, error, .. } => {
				outcomes.rejected.push(*locale);
				outcomes.errors.push(error.to_string());
			}
			_ => {}
		}
	}
}

pub(super) fn wait_for_load(app: &mut App) {
	let deadline = Instant::now() + LOAD_TIMEOUT;

	loop {
		app.update();
		let outcomes = app.world().resource::<Outcomes>();

		if outcomes.rejected.contains(&None)
			|| outcomes.loaded.len() + outcomes.rejected.len()
				>= texts::Translations::module_paths().len()
		{
			return;
		}

		assert!(
			Instant::now() < deadline,
			"catalog load timed out: {:?}",
			outcomes.errors
		);
		std::thread::sleep(POLL_INTERVAL);
	}
}

pub(super) fn wait_for_locale(app: &mut App, locale: texts::Locale) {
	let deadline = Instant::now() + LOAD_TIMEOUT;

	loop {
		app.update();
		let localization = app.world().resource::<Localization<texts::Translations>>();

		if localization.locale() == locale
			&& app
				.world()
				.get_resource::<texts::Translations>()
				.is_some_and(|catalog| catalog.locale() == locale)
		{
			return;
		}

		assert!(
			!matches!(
				localization.preparation_status(),
				PreparationStatus::Failed(_)
			),
			"target locale failed: {:?}",
			localization.preparation_status()
		);
		assert!(Instant::now() < deadline, "target locale switch timed out");
		std::thread::sleep(POLL_INTERVAL);
	}
}
