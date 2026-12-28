//! Native progress observation with explicit control over locale publication.
use bevy_fluent_typed::bevy::{
	app::ScheduleRunnerPlugin, asset::AssetPlugin,
	ecs::schedule::common_conditions::resource_changed, prelude::*,
};
use bevy_fluent_typed::{
	Full, Localization, LocalizationPlugin, LocalizationProgress, LocalizationProgressPlugin,
	LocalizationSystems, PreparationStatus,
};
use std::time::Duration;
use texts::{Locale, Translations, ui::Greeting};

bevy_fluent_typed::translations!(mod texts);

fn main() -> AppExit {
	App::new()
		.add_plugins((
			MinimalPlugins.set(ScheduleRunnerPlugin::run_loop(Duration::from_millis(16))),
			AssetPlugin {
				file_path: env!("CARGO_MANIFEST_DIR").into(),
				..default()
			},
			LocalizationPlugin::<Translations, Full>::new(texts::manifest()),
			LocalizationProgressPlugin::<Translations>::new(),
		))
		.add_systems(
			PostUpdate,
			observe_progress
				.run_if(resource_changed::<LocalizationProgress<Greeting>>)
				.after(LocalizationSystems::Progress),
		)
		.add_systems(Last, switch_language)
		.run()
}

fn observe_progress(progress: Res<LocalizationProgress<Greeting>>) {
	let active = progress.active();
	eprintln!(
		"active {}: {}/{} ready, {} available",
		active.locale, active.ready, active.total, active.available
	);

	if let Some(target) = progress.preparation() {
		eprintln!(
			"target {}: {}/{} ready ({:?})",
			target.locale,
			target.ready,
			target.total,
			progress.preparation_status()
		);
	}
}

#[derive(Default)]
enum Step {
	#[default]
	ShowEnglish,
	ConfirmSpanish,
	ShowSpanish,
	ReturnToEnglish,
}

fn switch_language(
	mut step: Local<Step>,
	mut language: ResMut<Localization<Translations, Full>>,
	progress: Res<LocalizationProgress<Translations>>,
	time: Res<Time<Real>>,
	mut exit: MessageWriter<AppExit>,
) {
	if let PreparationStatus::Failed(error) = progress.preparation_status() {
		eprintln!("{error}");
		exit.write(AppExit::error());
		return;
	}

	if progress.active().failed > 0 || time.elapsed() >= Duration::from_secs(10) {
		eprintln!("Could not finish loading: {:?}", progress.active());
		exit.write(AppExit::error());
		return;
	}

	let Some(catalog) = language.catalog() else {
		return;
	};

	let greeting = catalog.ui().greeting();

	match *step {
		Step::ShowEnglish => {
			println!("{}", greeting.msg_hello());
			language.prepare_locale(Locale::Es);
			*step = Step::ConfirmSpanish;
		}
		Step::ConfirmSpanish if progress.preparation_status() == &PreparationStatus::Ready => {
			// The current catalog stays in English until publication.
			assert_eq!(greeting.locale(), Locale::En);

			if let Err(error) = language.commit_locale() {
				eprintln!("{error}");
				exit.write(AppExit::error());
				return;
			}

			assert_eq!(
				language.preparation_status(),
				PreparationStatus::CommitPending
			);
			*step = Step::ShowSpanish;
		}
		Step::ShowSpanish if greeting.locale() == Locale::Es => {
			println!("{}", greeting.msg_hello());
			language.set_locale(Locale::En);
			*step = Step::ReturnToEnglish;
		}
		Step::ReturnToEnglish => {
			// Automatic selection never asks for confirmation.
			assert_ne!(progress.preparation_status(), &PreparationStatus::Ready);

			if greeting.locale() == Locale::En && progress.preparation().is_none() {
				exit.write(AppExit::Success);
			}
		}
		_ => {}
	}
}
