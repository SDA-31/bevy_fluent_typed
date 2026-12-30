use crate::bevy::{ecs as bevy_ecs, prelude::*};
use crate::tests::TestCatalog;
use crate::{
	CatalogUpdate, CatalogUpdateReader, FluentScope, Localization, LocalizationPlugin,
	LocalizationProgress, LocalizationProgressPlugin, Localized, Manual, Module, ModuleFailure,
	ModuleFailureStage, ModuleStatus, ModuleStore, PreparationStatus, ReloadCatalogs,
};
use std::{
	error::Error,
	io,
	sync::{Arc, Mutex},
	time::{Duration, Instant},
};

#[derive(Resource, Clone)]
struct Repeated;

impl FluentScope for Repeated {
	type Catalog = TestCatalog;

	fn module_paths() -> &'static [&'static str] {
		&["ui.ftl", "unknown.ftl", "ui.ftl"]
	}

	fn assemble(_: &ModuleStore<TestCatalog>) -> Option<Self> {
		None
	}
}

#[derive(Resource, Clone)]
struct Empty;

impl FluentScope for Empty {
	type Catalog = TestCatalog;

	fn module_paths() -> &'static [&'static str] {
		&[]
	}

	fn assemble(_: &ModuleStore<TestCatalog>) -> Option<Self> {
		Some(Self)
	}
}

#[test]
fn inspection_deduplicates_paths_and_does_not_request_unknown_or_empty_scopes() {
	let mut state = Localization::<TestCatalog, Manual>::default();
	let progress = state.progress::<Repeated>();
	assert_eq!(progress.locale, "ja");
	assert_eq!(progress.total, 2);
	assert_eq!(progress.unloaded, 2);
	assert_eq!(progress.ready + progress.loading + progress.failed, 0);
	assert_eq!(progress.available, 0);
	#[cfg(feature = "diagnostics")]
	{
		let modules = state.diagnostics::<Repeated>();
		assert_eq!(modules.len(), 2);
		assert_eq!(modules[0].path, "ui.ftl");
		assert_eq!(modules[1].path, "unknown.ftl");
		assert!(
			modules
				.iter()
				.all(|module| module.status == ModuleStatus::Unloaded && !module.usable)
		);
		assert_eq!(state.modules().diagnostics::<Repeated>(), modules);
	}
	assert_eq!(state.modules().progress::<Repeated>(), progress);
	let empty = state.progress::<Empty>();
	assert_eq!(empty.total, 0);
	assert_eq!(
		empty.ready + empty.loading + empty.failed + empty.unloaded,
		0
	);
	assert_eq!(empty.available, 0);
	#[cfg(feature = "diagnostics")]
	assert!(state.diagnostics::<Empty>().is_empty());
	assert!(state.requested.is_empty());
	assert!(state.entries.is_empty());
	assert!(state.retry.is_empty());
	assert!(state.store.states.is_empty());
	assert_eq!(state.pending, 0);
	state
		.store
		.insert_leaf("ui.ftl", Arc::new(TestCatalog("ready".into())));
	let progress = state.progress::<Repeated>();
	assert_eq!(progress.total, 2);
	assert_eq!(progress.ready, 1);
	assert_eq!(progress.unloaded, 1);
	assert_eq!(progress.available, 1);
	#[cfg(feature = "diagnostics")]
	{
		let modules = state.diagnostics::<Repeated>();
		assert!(modules[0].usable);
		assert!(!modules[1].usable);
	}
}

fn pump(app: &mut App, ready: impl Fn(&World) -> bool) {
	let deadline = Instant::now() + Duration::from_secs(10);

	loop {
		app.update();

		if ready(app.world()) {
			return;
		}

		assert!(Instant::now() < deadline, "progress source timed out");
		std::thread::sleep(Duration::from_millis(1));
	}
}

#[test]
fn typed_parser_preserves_the_original_error() {
	let module = Module::<TestCatalog>::new_with_error::<TestCatalog, _>("ui.ftl", |_, bytes| {
		std::str::from_utf8(&bytes).map(|value| TestCatalog(value.to_owned()))
	});
	let failure = (module.parse)("ja", vec![0xff]).unwrap_err();
	assert_eq!(failure.stage(), ModuleFailureStage::Parse);
	assert!(failure.as_error().is::<std::str::Utf8Error>());
}

#[test]
fn debug_does_not_call_loaders_or_formatters_or_expose_buffers() {
	let plugin = LocalizationPlugin::<TestCatalog>::from_loader(
		|_, _| -> std::future::Ready<Result<Vec<u8>, String>> { panic!("loader invoked") },
	);
	let binding =
		Localized::<Text, TestCatalog>::new(|_| panic!("formatter invoked")).with_locale("es");
	assert!(format!("{binding:?}").contains("es"));
	assert!(format!("{plugin:?}").contains("TestCatalog"));

	let mut app = App::new();
	app.add_plugins((
		MinimalPlugins,
		plugin,
		LocalizationProgressPlugin::<TestCatalog>::new(),
	));
	let progress = app.world().resource::<LocalizationProgress<TestCatalog>>();
	let text = format!("{progress:?}");
	assert!(text.contains("ja"));
	assert!(!text.contains("stamp"));

	let bytes = b"sensitive content\xff".to_vec();
	let exposed = format!("{bytes:?}");
	let event = CatalogUpdate::<TestCatalog>::Rejected {
		locale: Some("es"),
		path: "ui.ftl".into(),
		error: ModuleFailure::new(
			ModuleFailureStage::Parse,
			String::from_utf8(bytes).unwrap_err(),
		),
	};
	let text = format!("{event:?}");
	assert!(text.contains("ui.ftl"));
	assert!(text.contains("es"));
	assert!(!text.contains(&exposed));
}

#[test]
fn same_message_retries_retain_distinct_causes_in_progress_and_rejections() {
	type Controller = Localization<TestCatalog, Manual>;
	type Progress = LocalizationProgress<TestCatalog>;

	let kinds = [io::ErrorKind::NotFound, io::ErrorKind::PermissionDenied];
	let attempts = Mutex::new(kinds.into_iter());
	let plugin = LocalizationPlugin::<TestCatalog, Manual>::from_loader(move |locale, _| {
		let failure = if locale == "es" {
			attempts.lock().unwrap().next()
		} else {
			None
		};

		std::future::ready(match failure {
			Some(kind) => Err(io::Error::new(kind, "same diagnostic")),
			None => Ok(locale.to_owned()),
		})
	});
	let rejected = Arc::new(Mutex::new(Vec::new()));
	let records = rejected.clone();
	let mut app = App::new();
	app.add_plugins((
		MinimalPlugins,
		plugin,
		LocalizationProgressPlugin::<TestCatalog>::new(),
	));
	app.add_systems(
		Update,
		move |mut events: CatalogUpdateReader<TestCatalog>| {
			for event in events.read() {
				if let CatalogUpdate::Rejected {
					locale,
					path,
					error,
				} = event
				{
					records
						.lock()
						.unwrap()
						.push((*locale, path.clone(), error.clone()));
				}
			}
		},
	);
	app.finish();
	app.cleanup();
	app.world_mut()
		.resource_mut::<Controller>()
		.load::<TestCatalog>();
	pump(&mut app, |world| world.contains_resource::<TestCatalog>());

	let mut snapshots = Vec::new();

	for kind in kinds {
		app.world_mut()
			.resource_mut::<Controller>()
			.set_locale("es");
		pump(&mut app, |world| {
			let PreparationStatus::Failed(error) =
				world.resource::<Progress>().preparation_status()
			else {
				return false;
			};

			error
				.source()
				.and_then(|cause| cause.downcast_ref::<io::Error>())
				.is_some_and(|error| error.kind() == kind)
		});

		let commit = app
			.world_mut()
			.resource_mut::<Controller>()
			.commit_locale()
			.unwrap_err();
		let module = commit
			.source()
			.unwrap()
			.downcast_ref::<crate::ModuleError>()
			.unwrap();
		let ModuleStatus::Failed(failure) = &module.status else {
			panic!("expected a failed module");
		};
		assert_eq!(failure.stage(), ModuleFailureStage::Load);
		assert_eq!(failure.to_string(), "same diagnostic");
		assert_eq!(
			failure
				.as_error()
				.downcast_ref::<io::Error>()
				.unwrap()
				.kind(),
			kind
		);
		assert_eq!(module.to_string(), "could not read es/ui.ftl");
		assert_eq!(
			app.world().resource::<Progress>().preparation_status(),
			&PreparationStatus::Failed(module.clone())
		);
		snapshots.push(failure.clone());

		let tick = app
			.world()
			.get_resource_ref::<Progress>()
			.unwrap()
			.last_changed();
		app.update();
		assert_eq!(
			app.world()
				.get_resource_ref::<Progress>()
				.unwrap()
				.last_changed(),
			tick
		);
	}

	app.world_mut()
		.resource_mut::<Controller>()
		.set_locale("es");
	pump(&mut app, |world| world.resource::<TestCatalog>().0 == "es");
	assert_eq!(
		app.world().resource::<Controller>().status::<TestCatalog>(),
		ModuleStatus::Ready
	);
	assert_ne!(snapshots[0], snapshots[1]);
	let records = rejected.lock().unwrap();
	assert_eq!(records.len(), 2);

	for (((locale, path, error), snapshot), kind) in records.iter().zip(snapshots).zip(kinds) {
		assert_eq!(*locale, Some("es"));
		assert_eq!(path, "ui.ftl");
		assert_eq!(*error, snapshot);
		assert!(std::ptr::eq(error.as_error(), snapshot.as_error()));
		assert_eq!(
			error.as_error().downcast_ref::<io::Error>().unwrap().kind(),
			kind
		);
	}
}

#[test]
fn failed_reload_diagnostics_keep_errors_and_last_good_availability_until_unload() {
	let data = Arc::new(Mutex::new(Ok(b"first".to_vec())));
	let source = data.clone();
	let plugin = LocalizationPlugin::<TestCatalog, Manual>::from_loader(move |_, _| {
		std::future::ready(source.lock().unwrap().clone())
	});
	let mut app = App::new();
	app.add_plugins((MinimalPlugins, plugin));
	app.finish();
	app.cleanup();
	app.world_mut()
		.resource_mut::<Localization<TestCatalog, Manual>>()
		.load::<TestCatalog>();
	pump(&mut app, |world| world.contains_resource::<TestCatalog>());

	for (candidate, expected) in [
		(Err("offline".to_owned()), "offline".to_owned()),
		(
			Ok(vec![0xff]),
			String::from_utf8(vec![0xff]).unwrap_err().to_string(),
		),
	] {
		*data.lock().unwrap() = candidate;
		#[cfg(feature = "bevy-0-16")]
		app.world_mut()
			.send_event(ReloadCatalogs::<TestCatalog>::default());
		#[cfg(not(feature = "bevy-0-16"))]
		app.world_mut()
			.write_message(ReloadCatalogs::<TestCatalog>::default());
		pump(&mut app, |world| {
			let state = world.resource::<Localization<TestCatalog, Manual>>();
			state.progress::<TestCatalog>().failed == 1
		});
		let state = app.world().resource::<Localization<TestCatalog, Manual>>();
		let progress = state.progress::<TestCatalog>();
		assert_eq!(progress.total, 1);
		assert_eq!(progress.failed, 1);
		assert_eq!(progress.ready + progress.loading + progress.unloaded, 0);
		assert_eq!(progress.available, 1);

		let ModuleStatus::Failed(error) = state.status::<TestCatalog>() else {
			panic!("failed attempt must preserve its error");
		};
		assert_eq!(error.to_string(), expected);

		#[cfg(feature = "diagnostics")]
		{
			let modules = state.diagnostics::<TestCatalog>();
			assert_eq!(modules[0].path, "ui.ftl");
			assert_eq!(modules[0].status, state.status::<TestCatalog>());
			assert!(modules[0].usable);
		}
		assert_eq!(state.modules().get::<TestCatalog>().unwrap().0, "first");
	}

	app.world_mut()
		.resource_mut::<Localization<TestCatalog, Manual>>()
		.unload::<TestCatalog>();
	app.update();
	let progress = app
		.world()
		.resource::<Localization<TestCatalog, Manual>>()
		.progress::<TestCatalog>();
	assert_eq!(progress.total, 1);
	assert_eq!(progress.unloaded, 1);
	assert_eq!(progress.failed, 0);
	assert_eq!(progress.available, 0);
	#[cfg(feature = "diagnostics")]
	assert!(
		!app.world()
			.resource::<Localization<TestCatalog, Manual>>()
			.diagnostics::<TestCatalog>()[0]
			.usable
	);
}

#[cfg(feature = "diagnostics")]
#[test]
fn a_passive_diagnostic_observer_neither_starts_nor_retains_requests() {
	use std::sync::atomic::{AtomicUsize, Ordering};
	type State = Localization<TestCatalog, Manual>;

	for observe in [false, true] {
		let calls = Arc::new(AtomicUsize::new(0));
		let requests = calls.clone();
		let plugin = LocalizationPlugin::<TestCatalog, Manual>::from_loader(move |locale, _| {
			requests.fetch_add(1, Ordering::Relaxed);
			std::future::ready(Ok::<_, String>(locale.to_owned()))
		});
		let mut app = App::new();
		app.add_plugins((MinimalPlugins, plugin));

		if observe {
			app.add_systems(Update, |state: Res<State>| {
				let _ = state.diagnostics::<TestCatalog>();
			});
		}

		app.finish();
		app.cleanup();
		app.update();
		assert_eq!(calls.load(Ordering::Relaxed), 0);
		app.world_mut()
			.resource_mut::<State>()
			.load::<TestCatalog>();
		pump(&mut app, |world| world.contains_resource::<TestCatalog>());
		app.world_mut()
			.resource_mut::<State>()
			.unload::<TestCatalog>();
		pump(&mut app, |world| !world.contains_resource::<TestCatalog>());
		assert_eq!(calls.load(Ordering::Relaxed), 1);
	}
}
