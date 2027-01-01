//! Real filesystem watcher regression across modules and active/inactive locales.
use crate::{Locale, Translations, texts};
use localization_runtime::bevy::{ecs as bevy_ecs, prelude::*};
use localization_runtime::{
	CatalogUpdate, CatalogUpdateReader, FluentCatalog, Localization, LocalizationManifest,
	LocalizationPlugin, LocalizationSystems, Localized,
};
use std::{
	fs,
	path::Path,
	time::{Duration, Instant},
};

#[derive(Resource, Default)]
struct Outcomes {
	loaded: Vec<Locale>,
	rejected: Vec<Locale>,
	failures: Vec<localization_runtime::ModuleFailure>,
}

fn record(mut events: CatalogUpdateReader<Translations>, mut outcomes: ResMut<Outcomes>) {
	for event in events.read() {
		match event {
			CatalogUpdate::Loaded { locale, .. } => outcomes.loaded.push(*locale),
			CatalogUpdate::Rejected {
				locale: Some(locale),
				error,
				..
			} => {
				outcomes.rejected.push(*locale);
				outcomes.failures.push(error.clone());
			}
			CatalogUpdate::Rejected {
				locale: None,
				error,
				..
			} => panic!("unexpected aggregate failure: {error}"),
			_ => {}
		}
	}
}

fn replace_title(root: &Path, locale: Locale, module: &str, title: &str) {
	let modules = super::modules(locale);
	let original = modules.iter().find(|entry| entry.0 == module).unwrap();
	let (_, rest) = original.1.split_once('\n').unwrap();
	fs::write(
		root.join("localizations/translations")
			.join(locale.as_ref())
			.join(module),
		format!("title = {title}\n{rest}"),
	)
	.unwrap();
}

fn assert_coherent(world: &mut World) {
	let Some(root) = world.get_resource::<Translations>() else {
		assert!(world.query::<&Text>().single(world).unwrap().0.is_empty());
		assert!(world.query::<&Text2d>().single(world).unwrap().0.is_empty());
		return;
	};
	let hud = world.resource::<texts::presentation::Hud>();
	let panel = world.resource::<texts::presentation::Panel>();
	assert!(std::ptr::eq(&**hud, &**root.presentation().hud()));
	assert!(std::ptr::eq(&**panel, &**root.presentation().panel()));
	let expected_ui = hud.msg_title();
	let expected_world = panel.msg_title();
	assert_eq!(world.query::<&Text>().single(world).unwrap().0, expected_ui);
	assert_eq!(
		world.query::<&Text2d>().single(world).unwrap().0,
		expected_world
	);
}

fn pump(app: &mut App, ready: impl Fn(&World) -> bool) {
	let deadline = Instant::now() + Duration::from_secs(15);

	loop {
		app.update();
		assert_coherent(app.world_mut());

		if ready(app.world()) {
			return;
		}

		assert!(
			Instant::now() < deadline,
			"watcher did not converge before timeout"
		);
		std::thread::sleep(Duration::from_millis(10));
	}
}

#[test]
fn watched_modules_publish_independently_and_failed_locale_switch_keeps_active_snapshots() {
	let fixture = tempfile::tempdir().unwrap();
	let root = fixture.path();
	// macOS /var is a symlink to /private/var. Watcher events use the physical
	// Unix path; both the asset root and writes must use that same spelling.
	// Keep Windows paths unchanged to avoid introducing verbatim path prefixes.
	#[cfg(unix)]
	let canonical_root = root.canonicalize().unwrap();
	#[cfg(unix)]
	let root = canonical_root.as_path();

	fs::create_dir_all(root.join("localizations")).unwrap();
	fs::write(
		root.join("localizations/localization.toml"),
		texts::MANIFEST_CONFIG,
	)
	.unwrap();

	for &locale in Translations::locales() {
		for (module, source) in super::modules(locale) {
			let path = root
				.join("localizations/translations")
				.join(locale.as_ref())
				.join(module);
			fs::create_dir_all(path.parent().unwrap()).unwrap();
			fs::write(path, source).unwrap();
		}
	}

	let mut app = App::new();
	app.add_plugins((
		MinimalPlugins,
		AssetPlugin {
			file_path: root.to_str().unwrap().to_owned(),
			watch_for_changes_override: Some(true),
			..default()
		},
	))
	.add_plugins(LocalizationPlugin::<Translations>::new(
		LocalizationManifest::from_config(
			texts::manifest().config().clone(),
			"localizations/localization.toml",
		),
	))
	.init_resource::<Outcomes>()
	.add_systems(PreUpdate, record.after(LocalizationSystems::Publish));
	// Check complete resources and bound text independently after each file event.
	app.world_mut()
		.resource_mut::<Localization<Translations>>()
		.load::<Translations>();
	app.world_mut().spawn((
		Text::default(),
		Localized::<Text, Translations>::new(|catalog| catalog.presentation().hud().msg_title()),
	));
	app.world_mut().spawn((
		Text2d::default(),
		Localized::<Text2d, Translations>::new(|catalog| {
			catalog.presentation().panel().msg_title()
		}),
	));
	app.finish();
	app.cleanup();
	pump(&mut app, |world| world.contains_resource::<Translations>());

	// Separate writes may publish intermediate valid snapshots; eventual convergence
	// is required, not a fictitious multi-file filesystem transaction.
	replace_title(root, Locale::En, "presentation/hud.ftl", "Updated HUD");
	replace_title(root, Locale::En, "presentation/panel.ftl", "Updated panel");
	pump(&mut app, |world| {
		world.resource::<texts::presentation::Hud>().msg_title() == "Updated HUD"
			&& world.resource::<texts::presentation::Panel>().msg_title() == "Updated panel"
	});
	let previous = app.world().resource::<texts::presentation::Hud>().clone();
	let untouched = app
		.world()
		.get_resource_ref::<texts::Ui>()
		.unwrap()
		.last_changed();
	app.world_mut().resource_mut::<Outcomes>().loaded.clear();
	app.world_mut().resource_mut::<Outcomes>().rejected.clear();

	// One invalid language must not prevent another language from accepting edits.
	fs::write(
		root.join("localizations/translations/en/presentation/hud.ftl"),
		"title = {\n",
	)
	.unwrap();
	replace_title(root, Locale::En, "presentation/panel.ftl", "Pending panel");
	replace_title(root, Locale::Es, "presentation/hud.ftl", "Nuevo HUD");
	replace_title(root, Locale::Es, "presentation/panel.ftl", "Nuevo panel");
	pump(&mut app, |world| {
		let outcomes = world.resource::<Outcomes>();
		outcomes.rejected.contains(&Locale::En)
			&& world.resource::<texts::presentation::Panel>().msg_title() == "Pending panel"
	});
	let previous_failure = app
		.world()
		.resource::<Outcomes>()
		.failures
		.last()
		.unwrap()
		.clone();
	assert_eq!(
		previous_failure.stage(),
		localization_runtime::ModuleFailureStage::Parse
	);
	let cause = previous_failure
		.as_error()
		.downcast_ref::<texts::LoadError>()
		.unwrap();
	assert!(matches!(
		cause.schema_error(),
		Some(localization_runtime::SchemaError::Parse(_))
	));
	assert_eq!(
		app.world()
			.resource::<Localization<Translations>>()
			.status::<texts::presentation::Hud>(),
		localization_runtime::ModuleStatus::Failed(previous_failure.clone())
	);
	assert!(std::ptr::eq(
		&**app.world().resource::<texts::presentation::Hud>(),
		&*previous
	));
	assert_eq!(
		app.world()
			.resource::<texts::presentation::Panel>()
			.msg_title(),
		"Pending panel"
	);
	assert_eq!(
		app.world()
			.get_resource_ref::<texts::Ui>()
			.unwrap()
			.last_changed(),
		untouched
	);
	app.world_mut()
		.resource_mut::<Localization<Translations>>()
		.set_locale(Locale::Es);
	pump(&mut app, |world| {
		world.get_resource::<Translations>().is_some_and(|root| {
			root.locale() == Locale::Es
				&& root.presentation().hud().msg_title() == "Nuevo HUD"
				&& root.presentation().panel().msg_title() == "Nuevo panel"
		})
	});
	app.world_mut()
		.resource_mut::<Localization<Translations>>()
		.set_locale(Locale::En);

	app.world_mut().resource_mut::<Outcomes>().rejected.clear();
	pump(&mut app, |world| {
		world.resource::<Outcomes>().rejected.contains(&Locale::En)
	});
	assert_eq!(app.world().resource::<Translations>().locale(), Locale::Es);
	assert_eq!(
		app.world()
			.resource::<texts::presentation::Hud>()
			.msg_title(),
		"Nuevo HUD"
	);
	assert_eq!(previous.msg_title(), "Updated HUD");

	app.world_mut().resource_mut::<Outcomes>().loaded.clear();
	replace_title(root, Locale::En, "presentation/hud.ftl", "Recovered HUD");
	app.world_mut()
		.resource_mut::<Localization<Translations>>()
		.set_locale(Locale::En);
	pump(&mut app, |world| {
		world.get_resource::<Translations>().is_some_and(|root| {
			root.locale() == Locale::En
				&& root.presentation().hud().msg_title() == "Recovered HUD"
				&& root.presentation().panel().msg_title() == "Pending panel"
		})
	});
	assert!(matches!(
		cause.schema_error(),
		Some(localization_runtime::SchemaError::Parse(_))
	));
}

#[test]
fn first_parse_failure_retains_the_generated_error_after_retry() {
	use localization_runtime::{Manual, ModuleFailureStage, ModuleLoadError, ModuleStatus};
	use std::sync::{
		Arc,
		atomic::{AtomicUsize, Ordering},
	};
	use texts::presentation::Hud;
	type State = Localization<Translations, Manual>;

	let calls = Arc::new(AtomicUsize::new(0));
	let requests = calls.clone();
	let plugin = LocalizationPlugin::<Translations, Manual>::from_loader(move |locale, path| {
		let bytes = if requests.fetch_add(1, Ordering::Relaxed) == 0 {
			b"title = \xff".to_vec()
		} else {
			texts::embed_manifest!()
				.read(locale.as_ref(), path)
				.unwrap()
				.into_owned()
		};

		std::future::ready(Ok::<_, String>(bytes))
	});
	let mut app = App::new();
	app.add_plugins((MinimalPlugins, plugin))
		.init_resource::<Outcomes>()
		.add_systems(PreUpdate, record.after(LocalizationSystems::Publish));
	app.finish();
	app.cleanup();
	app.world_mut().resource_mut::<State>().load::<Hud>();
	let deadline = Instant::now() + Duration::from_secs(10);

	while app.world().resource::<Outcomes>().failures.is_empty() {
		app.update();
		assert!(Instant::now() < deadline);
		std::thread::yield_now();
	}

	let failure = app.world().resource::<Outcomes>().failures[0].clone();
	assert_eq!(failure.stage(), ModuleFailureStage::Parse);
	assert_eq!(
		app.world().resource::<State>().status::<Hud>(),
		ModuleStatus::Failed(failure.clone())
	);
	let cause = failure
		.as_error()
		.downcast_ref::<texts::LoadError>()
		.unwrap();
	assert!(matches!(
		cause,
		texts::LoadError::Module {
			source: ModuleLoadError::Utf8(_),
			..
		}
	));
	assert!(!app.world().contains_resource::<Hud>());
	app.world_mut().resource_mut::<State>().load::<Hud>();

	while !app.world().contains_resource::<Hud>() {
		app.update();
		assert!(Instant::now() < deadline);
		std::thread::yield_now();
	}

	assert_eq!(cause.utf8_error().unwrap().valid_up_to(), 8);
	assert_eq!(app.world().resource::<Outcomes>().failures.len(), 1);
	assert_eq!(calls.load(Ordering::Relaxed), 2);
}

#[track_caller]
fn advance(app: &mut App, ready: impl Fn(&World) -> bool) {
	let deadline = Instant::now() + Duration::from_secs(15);

	loop {
		app.update();

		if ready(app.world()) {
			return;
		}

		assert!(Instant::now() < deadline, "catalog preparation timed out");
		std::thread::yield_now();
	}
}

#[test]
fn a_confirmed_switch_reports_each_rejection_even_after_the_first_withdraws_confirmation() {
	use localization_runtime::{
		LoaderFailure, Manual, ModuleFailureStage, ModuleStatus, PreparationStatus, UpdateTarget,
		View,
	};
	use std::{
		future::poll_fn,
		sync::{Arc, Mutex},
		task::{Poll, Waker},
	};
	use texts::{
		Presentation,
		presentation::{Hud, Panel},
	};

	type State = Localization<Translations, Manual>;

	#[derive(Default, Resource)]
	struct History(Vec<(String, Arc<[LoaderFailure]>)>);

	let gate = Arc::new(Mutex::new((false, None::<Waker>)));
	let blocked = gate.clone();
	let plugin = LocalizationPlugin::<Translations, Manual>::from_loader(|locale, path| {
		std::future::ready(if locale == Locale::En {
			Ok(super::EMBEDDED
				.read(locale.as_ref(), path)
				.unwrap()
				.into_owned())
		} else {
			Err(std::io::Error::other("offline"))
		})
	})
	.with_fallback_loader(move |_, path| {
		let blocked = blocked.clone();

		poll_fn(move |cx| {
			if path == Panel::PATH {
				let mut gate = blocked.lock().unwrap();

				if !gate.0 {
					gate.1 = Some(cx.waker().clone());
					return Poll::Pending;
				}
			}

			Poll::Ready(Err::<Vec<u8>, _>(format!("missing {path}")))
		})
	})
	.unwrap();

	let mut app = App::new();
	app.add_plugins((MinimalPlugins, plugin))
		.init_resource::<History>()
		.add_systems(
			Update,
			|mut reader: CatalogUpdateReader<Translations>, mut history: ResMut<History>| {
				for event in reader.read() {
					let CatalogUpdate::Rejected {
						locale,
						path,
						target,
						failures,
						error,
					} = event
					else {
						continue;
					};

					assert_eq!(*locale, Some(Locale::Es));
					assert_eq!(*target, UpdateTarget::Module);
					assert!(event.affects::<Presentation>());
					assert!(event.affects::<Translations>());
					assert!(!event.affects::<View<Presentation>>());
					assert!(!event.affects::<texts::Ui>());
					assert_eq!(failures.last().unwrap().error, *error);
					history.0.push((path.clone(), failures.clone()));
				}
			},
		);
	app.finish();
	app.cleanup();

	app.world_mut().resource_mut::<State>().load::<Hud>();
	advance(&mut app, |world| world.contains_resource::<Hud>());
	app.world_mut()
		.resource_mut::<State>()
		.prepare_locale(Locale::Es);
	advance(&mut app, |world| {
		matches!(
			world.resource::<State>().preparation_status(),
			PreparationStatus::Failed(_)
		)
	});
	app.update();
	assert!(app.world().resource::<History>().0.is_empty());

	let mut state = app.world_mut().resource_mut::<State>();
	state.cancel_preparation();
	state.unload::<Hud>();
	app.update();

	let mut state = app.world_mut().resource_mut::<State>();
	state.prepare_locale(Locale::Es);
	state.commit_locale().unwrap();
	state.load::<Presentation>();

	advance(&mut app, |world| {
		!world.resource::<History>().0.is_empty() && gate.lock().unwrap().1.is_some()
	});
	assert_eq!(app.world().resource::<History>().0.len(), 1);
	assert_eq!(app.world().resource::<History>().0[0].0, Hud::PATH);
	assert!(matches!(
		app.world().resource::<State>().preparation_status(),
		PreparationStatus::Failed(_)
	));

	let wake = {
		let mut gate = gate.lock().unwrap();
		gate.0 = true;
		gate.1.take().unwrap()
	};
	wake.wake();
	advance(&mut app, |world| world.resource::<History>().0.len() >= 2);
	let state = app.world().resource::<State>();
	assert_eq!(state.locale(), Locale::En);
	assert_eq!(
		state.preparation_progress::<Presentation>().unwrap().failed,
		2
	);
	let failures = state.preparation_diagnostics::<Presentation>().unwrap();

	let mut state = app.world_mut().resource_mut::<State>();
	state.cancel_preparation();
	state.unload::<Presentation>();
	app.update();

	assert_eq!(
		app.world()
			.resource::<State>()
			.for_locale(Locale::Es)
			.status::<Presentation>(),
		ModuleStatus::Unloaded
	);
	let history = &app.world().resource::<History>().0;
	assert_eq!(history.len(), 2);

	for ((path, attempts), expected) in history.iter().zip([Hud::PATH, Panel::PATH]) {
		assert_eq!(path, expected);
		assert_eq!(attempts.len(), 2);
		assert_eq!(attempts[0].source, 1);
		assert_eq!(attempts[1].source, 2);
		assert!(
			attempts
				.iter()
				.all(|failure| failure.stage() == ModuleFailureStage::Load)
		);
		assert!(attempts[0].error.as_error().is::<std::io::Error>());
		assert_eq!(attempts[1].error.to_string(), format!("missing {expected}"));
		let diagnostic = failures
			.iter()
			.find(|entry| entry.path == expected)
			.unwrap();
		assert_eq!(
			diagnostic.status,
			ModuleStatus::Failed(attempts[1].error.clone())
		);
	}
}
