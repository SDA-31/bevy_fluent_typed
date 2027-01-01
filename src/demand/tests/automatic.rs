#[cfg(any(feature = "bevy-0-18", feature = "bevy-0-19", feature = "bevy-0-20"))]
use crate::bevy::ecs::schedule::ScheduleLabel;
use crate::bevy::{ecs as bevy_ecs, prelude::*};
use crate::tests::{OptionalCatalog, TestCatalog, pump};
use crate::{FluentScope, Localization, LocalizationPlugin, Localized, ModuleStore};
use std::sync::{
	Arc,
	atomic::{AtomicUsize, Ordering},
};

fn app() -> (App, Arc<AtomicUsize>) {
	let reads = Arc::new(AtomicUsize::new(0));
	let observed = reads.clone();
	let plugin = LocalizationPlugin::<TestCatalog>::from_loader(move |locale, _| {
		observed.fetch_add(1, Ordering::Relaxed);
		std::future::ready(Ok::<_, String>(locale.as_bytes().to_vec()))
	});
	let mut app = App::new();
	app.add_plugins((MinimalPlugins, plugin));
	(app, reads)
}

fn binding() -> Localized<Text, TestCatalog> {
	Localized::<Text, TestCatalog>::new(|catalog| Ok(catalog.0.clone()))
}

#[test]
fn unattached_messages_and_optional_parameters_do_not_start_io() {
	let (mut app, reads) = app();
	let _unattached = binding();
	let observed = Arc::new(AtomicUsize::new(0));
	let runs = observed.clone();
	app.add_systems(Update, move |catalog: OptionalCatalog| {
		assert!(catalog.is_none());
		runs.fetch_add(1, Ordering::Relaxed);
	});

	for _ in 0..3 {
		app.update();
	}

	assert_eq!(observed.load(Ordering::Relaxed), 3);
	assert_eq!(reads.load(Ordering::Relaxed), 0);
	assert!(
		app.world()
			.resource::<Localization<TestCatalog>>()
			.desired()
			.is_empty()
	);
}

#[test]
fn inserted_bindings_share_demand_and_last_removal_releases_data() {
	let (mut app, reads) = app();
	let first = app.world_mut().spawn((Text::default(), binding())).id();
	let second = app
		.world_mut()
		.spawn((
			Text2d::default(),
			Localized::<Text2d, TestCatalog>::new(|catalog| Ok(catalog.0.clone())),
		))
		.id();
	pump(&mut app, |world| world.contains_resource::<TestCatalog>());
	assert_eq!(reads.load(Ordering::Relaxed), 1);
	let weak = Arc::downgrade(
		&app.world()
			.resource::<Localization<TestCatalog>>()
			.store
			.values[&std::any::TypeId::of::<TestCatalog>()]
			.value,
	);
	app.world_mut().despawn(first);
	app.update();
	assert_eq!(app.world().get::<Text2d>(second).unwrap().0, "ja");
	assert!(weak.upgrade().is_some());
	app.world_mut()
		.entity_mut(second)
		.remove::<Localized<Text2d, TestCatalog>>();
	app.update();
	assert!(!app.world().contains_resource::<TestCatalog>());
	assert!(weak.upgrade().is_none());
	assert!(
		app.world()
			.resource::<Localization<TestCatalog>>()
			.desired()
			.is_empty()
	);
}

#[cfg(any(feature = "bevy-0-18", feature = "bevy-0-19", feature = "bevy-0-20"))]
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
struct ConsumerSchedule;

#[test]
fn prepared_failures_follow_current_automatic_demand() {
	use crate::bevy::asset::{AssetLoadError, AssetLoadFailedEvent, io::AssetReaderError};
	use crate::{CatalogUpdate, CatalogUpdateReader};
	use std::sync::Mutex;

	for remove_owner in [false, true] {
		let rejections = Arc::new(Mutex::new(Vec::new()));
		let observed = rejections.clone();
		let mut app = App::new();
		app.add_plugins((
			MinimalPlugins,
			AssetPlugin::default(),
			LocalizationPlugin::<TestCatalog>::new(crate::tests::manifest()),
		))
		.add_systems(
			Update,
			move |mut updates: CatalogUpdateReader<TestCatalog>| {
				for update in updates.read() {
					if let CatalogUpdate::Rejected { locale, path, .. } = update {
						observed.lock().unwrap().push((*locale, path.clone()));
					}
				}
			},
		);
		let owner = app.world_mut().spawn((Text::default(), binding())).id();
		app.update();
		app.world_mut()
			.resource_mut::<Localization<TestCatalog>>()
			.set_locale("es");
		let handle = app
			.world()
			.resource::<Assets<crate::assets::PreparedModuleAsset<TestCatalog>>>()
			.reserve_handle();

		// Queue an acquisition failure for the pending target before the next
		// publication. Removing its owner must invalidate the notification too.
		{
			let mut state = app.world_mut().resource_mut::<Localization<TestCatalog>>();
			let target = state.preparation.as_mut().unwrap();
			let mut entry = crate::state::RequestedModule::new("es");
			entry.preparation_handle = Some(handle.clone());
			entry.pending = true;
			target.entries.insert("ui.ftl", entry);
			target.pending = 1;
		}

		let event = AssetLoadFailedEvent {
			id: handle.id(),
			path: "data/es/ui.ftl".into(),
			error: AssetLoadError::AssetReaderError(AssetReaderError::NotFound(
				"data/es/ui.ftl".into(),
			)),
		};
		#[cfg(feature = "bevy-0-16")]
		app.world_mut().send_event(event);
		#[cfg(not(feature = "bevy-0-16"))]
		app.world_mut().write_message(event);

		if remove_owner {
			app.world_mut().despawn(owner);
		}

		app.update();

		if remove_owner {
			assert!(rejections.lock().unwrap().is_empty());
			assert!(!app.world().contains_resource::<TestCatalog>());
		} else {
			assert_eq!(
				*rejections.lock().unwrap(),
				[(Some("es"), "ui.ftl".to_owned())]
			);
			assert_eq!(app.world().resource::<TestCatalog>().0, "ja");
		}
	}
}

#[test]
#[cfg(any(feature = "bevy-0-18", feature = "bevy-0-19", feature = "bevy-0-20"))]
fn registered_system_owns_demand_until_its_schedule_is_dropped() {
	let (mut app, reads) = app();
	app.add_systems(ConsumerSchedule, |_: Res<TestCatalog>| {});
	app.update();
	app.world_mut().run_schedule(ConsumerSchedule);
	pump(&mut app, |world| world.contains_resource::<TestCatalog>());
	assert_eq!(reads.load(Ordering::Relaxed), 1);
	let schedule = app
		.world_mut()
		.resource_mut::<Schedules>()
		.remove(ConsumerSchedule)
		.unwrap();
	app.update();
	assert!(app.world().contains_resource::<TestCatalog>());
	drop(schedule);
	app.update();
	assert!(!app.world().contains_resource::<TestCatalog>());
}

#[test]
#[cfg(any(feature = "bevy-0-18", feature = "bevy-0-19", feature = "bevy-0-20"))]
fn a_paused_recurring_system_keeps_ownership_and_survives_controller_replacement() {
	let (mut app, reads) = app();
	app.add_systems(
		Update,
		(|_: Res<TestCatalog>| panic!("paused system ran")).run_if(|| false),
	);
	pump(&mut app, |world| world.contains_resource::<TestCatalog>());
	app.world_mut()
		.insert_resource(Localization::<TestCatalog>::new("es"));
	pump(&mut app, |world| {
		world
			.get_resource::<TestCatalog>()
			.is_some_and(|catalog| catalog.0 == "es")
	});
	assert_eq!(reads.load(Ordering::Relaxed), 2);
}

#[test]
#[cfg(any(feature = "bevy-0-18", feature = "bevy-0-19", feature = "bevy-0-20"))]
fn once_completion_releases_its_demand() {
	let (mut app, reads) = app();
	let runs = Arc::new(AtomicUsize::new(0));
	let observed = runs.clone();
	app.add_systems(Startup, move |_: Res<TestCatalog>| {
		observed.fetch_add(1, Ordering::Relaxed);
	});
	pump(&mut app, |_| runs.load(Ordering::Relaxed) == 1);
	app.update();
	assert_eq!(reads.load(Ordering::Relaxed), 1);
	assert!(!app.world().contains_resource::<TestCatalog>());
}

#[test]
#[cfg(any(feature = "bevy-0-18", feature = "bevy-0-19", feature = "bevy-0-20"))]
fn once_commands_handoff_keeps_the_same_snapshot_without_another_read() {
	let (mut app, reads) = app();
	app.add_systems(Startup, |_: Res<TestCatalog>, mut commands: Commands| {
		let label = commands.spawn((Text::default(), binding())).id();
		commands.insert_resource(Spawned(label));
	});
	pump(&mut app, |world| world.contains_resource::<Spawned>());
	app.update();
	assert!(app.world().contains_resource::<TestCatalog>());
	assert_eq!(reads.load(Ordering::Relaxed), 1);
	let label = app.world().resource::<Spawned>().0;
	app.world_mut().despawn(label);
	app.update();
	assert!(!app.world().contains_resource::<TestCatalog>());
}

#[cfg(any(feature = "bevy-0-18", feature = "bevy-0-19", feature = "bevy-0-20"))]
#[derive(Resource)]
struct Spawned(Entity);

#[derive(Resource, Clone)]
struct Unregistered;

impl FluentScope for Unregistered {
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
		TestCatalog::module_paths()
	}

	fn assemble(_: &ModuleStore<TestCatalog>) -> Option<Self> {
		Some(Self)
	}
}

#[test]
fn unregistered_binding_scopes_and_cancelled_prepublication_bindings_do_not_load() {
	let (mut app, reads) = app();
	let cancelled = app.world_mut().spawn((Text::default(), binding())).id();
	app.world_mut().despawn(cancelled);
	app.world_mut().spawn((
		Text::default(),
		Localized::<Text, Unregistered>::new(|_| Ok(String::new())),
	));
	app.update();
	assert_eq!(reads.load(Ordering::Relaxed), 0);
	assert!(!app.world().contains_resource::<TestCatalog>());
}

#[test]
fn initial_failure_retries_only_after_explicit_reload() {
	let reads = Arc::new(AtomicUsize::new(0));
	let observed = reads.clone();
	let plugin = LocalizationPlugin::<TestCatalog>::from_loader(move |locale, _| {
		let attempt = observed.fetch_add(1, Ordering::Relaxed);
		std::future::ready(if attempt == 0 {
			Err(String::from("first read failed"))
		} else {
			Ok(locale.as_bytes().to_vec())
		})
	});
	let mut app = App::new();
	app.add_plugins((MinimalPlugins, plugin));
	let label = app.world_mut().spawn((Text::default(), binding())).id();
	pump(&mut app, |world| {
		matches!(
			world
				.resource::<Localization<TestCatalog>>()
				.status::<TestCatalog>(),
			crate::ModuleStatus::Failed(_)
		)
	});

	for _ in 0..10 {
		app.update();
	}

	assert_eq!(reads.load(Ordering::Relaxed), 1);
	assert!(!app.world().contains_resource::<TestCatalog>());
	#[cfg(feature = "bevy-0-16")]
	app.world_mut()
		.send_event(crate::ReloadCatalogs::<TestCatalog>::default());
	#[cfg(not(feature = "bevy-0-16"))]
	app.world_mut()
		.write_message(crate::ReloadCatalogs::<TestCatalog>::default());
	pump(&mut app, |world| world.contains_resource::<TestCatalog>());
	assert_eq!(reads.load(Ordering::Relaxed), 2);
	app.world_mut().despawn(label);
	app.update();
	assert!(!app.world().contains_resource::<TestCatalog>());
}

#[test]
fn flushed_pre_plugin_binding_is_adopted_and_released() {
	let mut app = App::new();
	let label = app.world_mut().spawn((Text::default(), binding())).id();
	app.world_mut().flush();
	let plugin =
		LocalizationPlugin::<TestCatalog>::from_bytes([("ja", "ui.ftl", b"Japanese".as_slice())])
			.unwrap();
	app.add_plugins((MinimalPlugins, plugin));
	pump(&mut app, |world| world.contains_resource::<TestCatalog>());
	assert_eq!(app.world().get::<Text>(label).unwrap().0, "Japanese");
	app.world_mut().despawn(label);
	app.update();
	assert!(!app.world().contains_resource::<TestCatalog>());
}

#[test]
fn last_owner_cancels_pending_request_and_reacquires_fresh() {
	let reads = Arc::new(AtomicUsize::new(0));
	let observed = reads.clone();
	let plugin = LocalizationPlugin::<TestCatalog>::from_loader(move |_, _| {
		observed.fetch_add(1, Ordering::Relaxed);
		std::future::pending::<Result<Vec<u8>, String>>()
	});
	let mut app = App::new();
	app.add_plugins((MinimalPlugins, plugin));
	let first = app.world_mut().spawn((Text::default(), binding())).id();
	pump(&mut app, |_| reads.load(Ordering::Relaxed) == 1);
	app.world_mut().despawn(first);
	app.update();
	assert_eq!(
		app.world().resource::<Localization<TestCatalog>>().pending,
		0
	);
	assert!(!app.world().contains_resource::<TestCatalog>());
	let second = app.world_mut().spawn((Text::default(), binding())).id();
	pump(&mut app, |_| reads.load(Ordering::Relaxed) == 2);
	app.world_mut().despawn(second);
	app.update();
	assert_eq!(
		app.world().resource::<Localization<TestCatalog>>().pending,
		0
	);
}

#[test]
fn an_independent_frame_system_recovers_a_failed_setup_once_after_three_delayed_frames() {
	use crate::compatibility::MessageWriter;
	use crate::{ModuleStatus, ReloadCatalogs};
	use std::sync::Mutex;
	use std::task::Poll;

	#[derive(Resource, Default)]
	struct StartupLog {
		steps: Vec<&'static str>,
		frames: usize,
		retries: usize,
	}

	fn recover(
		localization: Res<Localization<TestCatalog>>,
		mut log: ResMut<StartupLog>,
		mut reload: MessageWriter<ReloadCatalogs<TestCatalog>>,
	) {
		log.frames += 1;

		if log.retries == 0
			&& matches!(
				localization.status::<TestCatalog>(),
				ModuleStatus::Failed(_)
			) {
			log.retries += 1;
			reload.write(ReloadCatalogs::default());
		}
	}

	fn hud(catalog: Res<TestCatalog>, mut log: ResMut<StartupLog>) {
		assert_eq!(catalog.0, "ja");
		log.steps.push("hud");
	}

	let gate = Arc::new(Mutex::new((false, None)));
	let delay = gate.clone();
	let attempts = Arc::new(AtomicUsize::new(0));
	let reads = attempts.clone();
	let plugin = LocalizationPlugin::<TestCatalog>::from_loader(move |locale, _| {
		let delay = delay.clone();
		let attempt = reads.fetch_add(1, Ordering::Relaxed);

		std::future::poll_fn(move |context| {
			if attempt > 0 {
				return Poll::Ready(Ok(locale.as_bytes().to_vec()));
			}

			let mut gate = delay.lock().unwrap();

			if gate.0 {
				return Poll::Ready(Err("first read failed".to_owned()));
			}

			gate.1 = Some(context.waker().clone());
			Poll::Pending
		})
	});
	let mut app = App::new();
	app.add_plugins((MinimalPlugins, plugin))
		.init_resource::<StartupLog>()
		.add_systems(Startup, |mut log: ResMut<StartupLog>| {
			log.steps.push("camera")
		})
		.add_systems(PostStartup, |mut log: ResMut<StartupLog>| {
			log.steps.push("post")
		})
		.add_systems(Update, recover);

	#[cfg(any(feature = "bevy-0-16", feature = "bevy-0-17"))]
	crate::LocalizationAppExt::add_localized_startup_systems(&mut app, hud);

	#[cfg(any(feature = "bevy-0-18", feature = "bevy-0-19", feature = "bevy-0-20"))]
	app.add_systems(
		Startup,
		(hud, |mut log: ResMut<StartupLog>| log.steps.push("finish")).chain(),
	);

	for frame in 1..=3 {
		app.update();
		let log = app.world().resource::<StartupLog>();
		assert_eq!(log.frames, frame);
		assert_eq!(log.retries, 0);

		#[cfg(any(feature = "bevy-0-16", feature = "bevy-0-17"))]
		assert_eq!(log.steps, ["camera", "post"]);
		#[cfg(any(feature = "bevy-0-18", feature = "bevy-0-19", feature = "bevy-0-20"))]
		assert_eq!(log.steps, ["camera"]);
	}

	{
		let mut gate = gate.lock().unwrap();
		gate.0 = true;

		if let Some(waker) = gate.1.take() {
			waker.wake();
		}
	}

	pump(&mut app, |world| {
		world.resource::<StartupLog>().steps.contains(&"hud")
	});
	app.update();

	let log = app.world().resource::<StartupLog>();
	#[cfg(any(feature = "bevy-0-16", feature = "bevy-0-17"))]
	assert_eq!(log.steps, ["camera", "post", "hud"]);
	#[cfg(any(feature = "bevy-0-18", feature = "bevy-0-19", feature = "bevy-0-20"))]
	assert_eq!(log.steps, ["camera", "hud", "finish", "post"]);
	assert_eq!(log.retries, 1);
	assert_eq!(attempts.load(Ordering::Relaxed), 2);
	assert!(!app.world().contains_resource::<TestCatalog>());
}
