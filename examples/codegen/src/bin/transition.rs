//! A headless menu transition driven by App::run(). Pass --instant to skip the closing animation.
use bevy_fluent_typed::bevy::{
	app::{AppExit, ScheduleRunnerPlugin},
	asset::AssetPlugin,
	ecs::{self as bevy_ecs, schedule::common_conditions::resource_changed},
	prelude::*,
};
use bevy_fluent_typed::{
	Localization, LocalizationPlugin, LocalizationProgress, LocalizationProgressPlugin,
	LocalizationSystems, Localized, PassiveCatalog, PreparationStatus,
};
use std::{error::Error, time::Duration};
use texts::{Locale, Translations, ui::Greeting};

bevy_fluent_typed::translations!(mod texts);

const TARGET: Locale = Locale::Es;
const MENU_CLOSE: Duration = Duration::from_millis(300);
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Resource)]
struct Transition {
	hud: Entity,
	menu_remaining: Duration,
	published: bool,
}

fn main() -> AppExit {
	let mut app = App::new();
	app.add_plugins((
		MinimalPlugins.set(ScheduleRunnerPlugin::run_loop(Duration::from_millis(16))),
		AssetPlugin {
			file_path: env!("CARGO_MANIFEST_DIR").into(),
			..default()
		},
		LocalizationPlugin::<Translations>::new(texts::manifest()),
		LocalizationProgressPlugin::<Translations>::new(),
	));

	// The binding owns the Lazy request even while the HUD is hidden.
	let hud = app
		.world_mut()
		.spawn((
			Node {
				display: Display::None,
				..default()
			},
			Text::default(),
			Localized::<Text, Greeting>::new(|greeting| greeting.msg_hello()),
		))
		.id();
	let menu_remaining = if std::env::args().any(|arg| arg == "--instant") {
		Duration::ZERO
	} else {
		MENU_CLOSE
	};

	app.insert_resource(Transition {
		hud,
		menu_remaining,
		published: false,
	})
	.add_systems(Startup, select_language)
	.add_systems(
		PreUpdate,
		check_publication.after(LocalizationSystems::Publish),
	)
	.add_systems(Update, close_menu)
	.add_systems(
		PostUpdate,
		(
			show_progress
				.run_if(resource_changed::<LocalizationProgress<Translations>>)
				.after(LocalizationSystems::Progress),
			reveal_hud.after(LocalizationSystems::Refresh),
		),
	)
	.run()
}

fn select_language(mut language: ResMut<Localization<Translations>>) {
	// In a game, do this once when the player picks a language.
	language.prepare_locale(TARGET);
}

fn close_menu(
	time: Res<Time>,
	mut transition: ResMut<Transition>,
	mut language: ResMut<Localization<Translations>>,
	mut exit: MessageWriter<AppExit>,
) {
	transition.menu_remaining = transition.menu_remaining.saturating_sub(time.delta());

	if time.elapsed() >= TIMEOUT {
		eprintln!("Menu transition timed out");
		exit.write(AppExit::error());
		return;
	}

	// Either condition can finish first. A successful commit leaves Ready immediately.
	match language.preparation_status() {
		PreparationStatus::Ready if transition.menu_remaining.is_zero() => {
			if let Err(error) = language.commit_locale() {
				report_failure(&error, &mut exit);
			}
		}
		PreparationStatus::Failed(error) => report_failure(&error, &mut exit),
		_ => {}
	}
}

fn show_progress(progress: Res<LocalizationProgress<Translations>>) {
	if let Some(target) = progress.preparation() {
		println!(
			"{}  {}/{}  {:?}",
			target.locale,
			target.ready,
			target.total,
			progress.preparation_status()
		);
	}
}

fn check_publication(
	language: Res<Localization<Translations>>,
	mut transition: ResMut<Transition>,
) {
	transition.published = language.locale() == TARGET;
}

fn reveal_hud(
	transition: Res<Transition>,
	greeting: Option<PassiveCatalog<Greeting>>,
	mut labels: Query<(&Text, &mut Node)>,
	mut exit: MessageWriter<AppExit>,
) {
	let Some(greeting) =
		greeting.filter(|catalog| transition.published && catalog.locale() == TARGET)
	else {
		return;
	};
	let Ok((text, mut node)) = labels.get_mut(transition.hud) else {
		return;
	};

	if text.0 == greeting.msg_hello() {
		node.display = Display::Flex;
		println!("{}", text.0);
		exit.write(AppExit::Success);
	}
}

fn report_failure(error: &dyn Error, exit: &mut MessageWriter<AppExit>) {
	let mut cause = Some(error);

	while let Some(error) = cause {
		eprintln!("{error}");
		cause = error.source();
	}

	exit.write(AppExit::error());
}
