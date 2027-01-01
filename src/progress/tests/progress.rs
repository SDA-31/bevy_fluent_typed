use crate::bevy::{ecs as bevy_ecs, prelude::*};
use crate::tests::TestCatalog;
use crate::{
	CatalogUpdate, CatalogUpdateReader, FluentCatalog, FluentScope, Localization,
	LocalizationPlugin, LocalizationProgress, LocalizationProgressPlugin, Localized, Manual,
	Module, ModuleFailure, ModuleFailureStage, ModuleStatus, ModuleStore, PreparationStatus,
	ReloadCatalogs, ScopeRegistration, View,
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
	type Limited = Self;
	type Checked<'a> = &'a Self;

	fn checked(&self) -> &Self {
		self
	}

	fn checked_limited(value: &Self) -> &Self {
		value
	}

	fn limit(&self) -> Self {
		self.clone()
	}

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
	type Limited = Self;
	type Checked<'a> = &'a Self;

	fn checked(&self) -> &Self {
		self
	}

	fn checked_limited(value: &Self) -> &Self {
		value
	}

	fn limit(&self) -> Self {
		self.clone()
	}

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
		target: crate::UpdateTarget::Module,
		failures: std::sync::Arc::default(),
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
					..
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

		{
			let modules = state.diagnostics::<TestCatalog>();
			assert_eq!(modules[0].path, "ui.ftl");
			assert_eq!(modules[0].status, state.status::<TestCatalog>());
			assert!(modules[0].usable);
		}
		assert_eq!(state.modules().get::<TestCatalog>().unwrap().0, "first");
		assert_eq!(
			state.status::<View<TestCatalog>>(),
			state.status::<TestCatalog>()
		);
		assert_eq!(state.progress::<View<TestCatalog>>(), progress);
		assert_eq!(
			state.diagnostics::<View<TestCatalog>>(),
			state.diagnostics::<TestCatalog>()
		);
	}

	app.world_mut()
		.resource_mut::<Localization<TestCatalog, Manual>>()
		.unload::<TestCatalog>();
	app.update();
	let state = app.world().resource::<Localization<TestCatalog, Manual>>();
	let progress = state.progress::<TestCatalog>();
	assert_eq!(state.status::<View<TestCatalog>>(), ModuleStatus::Unloaded);
	assert_eq!(state.progress::<View<TestCatalog>>(), progress);
	assert!(!state.diagnostics::<View<TestCatalog>>()[0].usable);
	assert_eq!(progress.total, 1);
	assert_eq!(progress.unloaded, 1);
	assert_eq!(progress.failed, 0);
	assert_eq!(progress.available, 0);
	assert!(
		!app.world()
			.resource::<Localization<TestCatalog, Manual>>()
			.diagnostics::<TestCatalog>()[0]
			.usable
	);
}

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
				let _ = state.status::<View<TestCatalog>>();
				let _ = state.progress::<View<TestCatalog>>();
				let _ = state.for_locale("es").diagnostics::<View<TestCatalog>>();
				let _ = state.preparation_progress::<View<TestCatalog>>();
				let _ = state.preparation_diagnostics::<View<TestCatalog>>();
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

#[derive(Resource, Clone)]
struct Split;

impl FluentScope for Split {
	const SEPARATE_VIEW: bool = true;

	type Catalog = Self;
	type Limited = Self;
	type Checked<'a> = &'a Self;

	fn checked(&self) -> &Self {
		self
	}

	fn checked_limited(value: &Self) -> &Self {
		value
	}

	fn limit(&self) -> Self {
		self.clone()
	}

	fn module_paths() -> &'static [&'static str] {
		&["menu.ftl"]
	}

	fn assemble(store: &ModuleStore<Self>) -> Option<Self> {
		store.get::<Self>().ok().cloned()
	}
}

impl FluentCatalog for Split {
	type Locale = &'static str;
	type Modules<'a> = ();

	fn locales() -> &'static [Self::Locale] {
		&["es"]
	}

	fn external_view<'a>(locale: Self::Locale) -> Option<Self::Modules<'a>> {
		(locale == "fr").then_some(())
	}

	fn default_locale() -> Self::Locale {
		"es"
	}

	fn modules() -> Vec<Module<Self>> {
		vec![Module::new::<Self>("menu.ftl", |_, _| Ok(Self))]
	}

	fn scopes() -> Vec<ScopeRegistration<Self>> {
		vec![ScopeRegistration::new::<Self>()]
	}

	fn view(_: &ModuleStore<Self>) -> Self::Modules<'_> {}
}

fn insert_view(store: &mut ModuleStore<Split>) {
	store.revision += 1;
	store.limited.insert(
		store.leaves["menu.ftl"],
		crate::scope::ReadyScope {
			value: Arc::new(Split),
			signature: vec![("menu.ftl", store.revision)],
			revision: store.revision,
		},
	);
	store.set_view_status("menu.ftl", ModuleStatus::Ready);
}

#[test]
fn independent_attempts_and_working_copies_are_visible_without_demand() {
	let mut state = Localization::<Split, Manual>::default();
	let slots = state.fixed.len();
	let external = state.for_locale("fr");
	assert_eq!(external.status::<View<Split>>(), ModuleStatus::Unloaded);
	assert_eq!(external.progress::<View<Split>>().unloaded, 1);
	assert_eq!(
		external.diagnostics::<View<Split>>(),
		external.diagnostics::<Split>()
	);
	assert_eq!(external.diagnostics::<View<Split>>()[0].path, "menu.ftl");
	assert_eq!(state.fixed.len(), slots);
	assert!(state.preparation_progress::<View<Split>>().is_none());
	assert!(state.preparation_diagnostics::<View<Split>>().is_none());

	insert_view(&mut state.store);
	let error = ModuleStatus::Failed(ModuleFailure::new(ModuleFailureStage::Load, "offline"));
	state.store.set_view_status("menu.ftl", error.clone());
	assert_eq!(state.status::<Split>(), ModuleStatus::Unloaded);
	assert_eq!(state.progress::<Split>().available, 0);
	assert_eq!(state.status::<View<Split>>(), error);
	assert_eq!(state.progress::<View<Split>>().failed, 1);
	assert_eq!(state.progress::<View<Split>>().available, 1);
	assert_eq!(
		state.for_locale("es").diagnostics::<View<Split>>(),
		state.diagnostics::<View<Split>>()
	);
	assert!(state.diagnostics::<View<Split>>()[0].usable);

	state.prepare_locale("fr");
	let target = &mut state.preparation.as_mut().unwrap().store;
	target.insert_leaf("menu.ftl", Arc::new(Split));
	target.set_view_status("menu.ftl", error.clone());
	let target = state.for_locale("fr");
	assert_eq!(target.status::<Split>(), ModuleStatus::Ready);
	assert_eq!(target.status::<View<Split>>(), error);
	assert_eq!(target.progress::<View<Split>>().available, 0);
	assert_eq!(target.progress::<Split>().available, 1);
	assert_eq!(
		state.preparation_progress::<View<Split>>(),
		Some(target.progress::<View<Split>>())
	);
	assert_eq!(
		state.preparation_diagnostics::<View<Split>>(),
		Some(target.diagnostics::<View<Split>>())
	);
	assert_eq!(
		state.preparation_progress::<Split>(),
		Some(target.progress::<Split>())
	);
	assert!(state.desired().is_empty());
	assert!(state.entries.is_empty());
	assert!(!state.store.progress_version.enabled());
}

#[test]
fn native_subscription_counts_both_sides_once_and_tracks_changes_with_stable_paths() {
	type Controller = Localization<Split, Manual>;
	type Progress = LocalizationProgress<Split>;
	let mut app = App::new();
	app.add_plugins((
		MinimalPlugins,
		LocalizationPlugin::<Split, Manual>::from_loader(
			|_, _| -> std::future::Ready<Result<Vec<u8>, String>> {
				panic!("observer started I/O")
			},
		),
		LocalizationProgressPlugin::<Split>::new(),
	));
	let world = app.world_mut();
	assert_eq!(world.resource::<Progress>().active().total, 0);
	assert_eq!(world.resource::<Controller>().progress::<Split>().total, 1);
	let mut state = world.resource_mut::<Controller>();
	state.load::<Split>();
	let paths = Split::module_paths()
		.iter()
		.copied()
		.collect::<std::collections::BTreeSet<_>>();
	state
		.store
		.set_progress_demand(paths.clone(), paths.clone());
	insert_view(&mut state.store);
	state.store.set_status("menu.ftl", ModuleStatus::Loading);
	crate::progress::publish::<Split, Manual>(world);
	let counts = world.resource::<Progress>().active();
	assert_eq!(counts.total, 1);
	assert_eq!(counts.loading, 1);
	assert_eq!(counts.available, 0);

	let failed = ModuleStatus::Failed(ModuleFailure::new(ModuleFailureStage::Load, "offline"));
	world
		.resource_mut::<Controller>()
		.store
		.set_view_status("menu.ftl", failed.clone());
	crate::progress::publish::<Split, Manual>(world);
	assert_eq!(world.resource::<Progress>().active().loading, 1);
	world
		.resource_mut::<Controller>()
		.store
		.set_status("menu.ftl", failed);
	crate::progress::publish::<Split, Manual>(world);
	let counts = world.resource::<Progress>().active();
	assert_eq!(counts.failed, 1);
	assert_eq!(counts.available, 0);

	world
		.resource_mut::<Controller>()
		.store
		.insert_leaf("menu.ftl", Arc::new(Split));
	crate::progress::publish::<Split, Manual>(world);
	let counts = world.resource::<Progress>().active();
	assert_eq!(counts.failed, 1);
	assert_eq!(counts.available, 1);

	world
		.resource_mut::<Controller>()
		.store
		.set_progress_demand(paths.clone(), Default::default());
	crate::progress::publish::<Split, Manual>(world);
	assert_eq!(world.resource::<Progress>().active().ready, 1);
	world
		.resource_mut::<Controller>()
		.store
		.set_progress_demand(Default::default(), paths.clone());
	crate::progress::publish::<Split, Manual>(world);
	assert_eq!(world.resource::<Progress>().active().failed, 1);

	world
		.resource_mut::<Controller>()
		.store
		.set_view_status("menu.ftl", ModuleStatus::Ready);
	crate::progress::publish::<Split, Manual>(world);
	let counts = world.resource::<Progress>().active();
	assert_eq!(counts.ready, 1);
	assert_eq!(counts.available, 1);

	let mut state = world.resource_mut::<Controller>();
	state.store.limited.clear();
	state.store.revision += 1;
	crate::progress::publish::<Split, Manual>(world);
	assert_eq!(world.resource::<Progress>().active().available, 0);

	let mut state = world.resource_mut::<Controller>();
	state.prepare_locale("fr");
	let target = &mut state.preparation.as_mut().unwrap().store;
	target.set_progress_demand(paths.clone(), paths);
	insert_view(target);
	target.set_status("menu.ftl", ModuleStatus::Loading);
	crate::progress::publish::<Split, Manual>(world);
	let counts = world.resource::<Progress>().preparation().unwrap();
	assert_eq!(counts.locale, "fr");
	assert_eq!(counts.total, 1);
	assert_eq!(counts.loading, 1);
	assert_eq!(counts.available, 0);

	let mut state = world.resource_mut::<Controller>();
	let target = &mut state.preparation.as_mut().unwrap().store;
	target.insert_leaf("menu.ftl", Arc::new(Split));
	crate::progress::publish::<Split, Manual>(world);
	let counts = world.resource::<Progress>().preparation().unwrap();
	assert_eq!(counts.ready, 1);
	assert_eq!(counts.available, 1);
	assert_eq!(world.resource::<Progress>().active().available, 0);
}
