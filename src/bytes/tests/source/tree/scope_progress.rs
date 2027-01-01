//! Independent typed progress views share registration without creating demand.
use super::{Hud, Other, Panel, Presentation, Root, Singleton, configured, pump};
use crate::bevy::prelude::*;
use crate::{
	FluentScope, Localization, LocalizationPlugin, LocalizationProgress,
	LocalizationProgressPlugin, Manual, PreparationStatus,
};
use std::sync::{
	Arc,
	atomic::{AtomicUsize, Ordering},
};

#[test]
fn recursive_root_plugin_shares_schedules_and_does_not_load_unrequested_files() {
	use Hud as Interface;

	let calls = Arc::new(AtomicUsize::new(0));
	let observed = calls.clone();
	let mut app = App::new();
	app.add_plugins(MinimalPlugins)
		.add_plugins(LocalizationProgressPlugin::<Root>::new());
	assert!(!app.world().contains_resource::<LocalizationProgress<Hud>>());

	app.add_plugins(LocalizationPlugin::<Root, Manual>::from_loader(
		move |locale, path| {
			observed.fetch_add(1, Ordering::Relaxed);
			std::future::ready(Ok::<_, String>(format!("{locale}:{path}").into_bytes()))
		},
	));

	let pre = app
		.world()
		.resource::<Schedules>()
		.get(PreUpdate)
		.unwrap()
		.systems_len();
	let post = app
		.world()
		.resource::<Schedules>()
		.get(PostUpdate)
		.unwrap()
		.systems_len();
	let hud_tick = app
		.world()
		.get_resource_ref::<LocalizationProgress<Hud>>()
		.unwrap()
		.last_changed();

	app.add_plugins(LocalizationProgressPlugin::<Panel>::new());
	app.add_plugins(LocalizationProgressPlugin::<Interface>::new());

	assert_eq!(
		app.world()
			.resource::<Schedules>()
			.get(PreUpdate)
			.unwrap()
			.systems_len(),
		pre
	);
	assert_eq!(
		app.world()
			.resource::<Schedules>()
			.get(PostUpdate)
			.unwrap()
			.systems_len(),
		post
	);
	assert_eq!(
		app.world()
			.get_resource_ref::<LocalizationProgress<Hud>>()
			.unwrap()
			.last_changed(),
		hud_tick
	);
	assert_eq!(
		app.world()
			.resource::<LocalizationProgress<Root>>()
			.active()
			.total,
		0
	);
	assert_eq!(
		app.world()
			.resource::<LocalizationProgress<Presentation>>()
			.active()
			.total,
		2
	);
	assert_eq!(
		app.world()
			.resource::<LocalizationProgress<Hud>>()
			.active()
			.unloaded,
		1
	);

	app.finish();
	app.cleanup();
	app.update();
	assert_eq!(calls.load(Ordering::Relaxed), 0);
	assert!(!app.world().contains_resource::<Hud>());

	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.load::<Hud>();
	pump(&mut app, |world| {
		world.resource::<LocalizationProgress<Hud>>().active().ready == 1
	});
	assert_eq!(calls.load(Ordering::Relaxed), 1);
	assert_eq!(
		app.world()
			.resource::<LocalizationProgress<Root>>()
			.active()
			.total,
		1
	);
	assert_eq!(
		app.world()
			.resource::<LocalizationProgress<Presentation>>()
			.active()
			.unloaded,
		1
	);

	let tick = app
		.world()
		.get_resource_ref::<LocalizationProgress<Hud>>()
		.unwrap()
		.last_changed();

	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.load::<Other>();
	pump(&mut app, |world| world.contains_resource::<Other>());
	assert_eq!(
		app.world()
			.get_resource_ref::<LocalizationProgress<Hud>>()
			.unwrap()
			.last_changed(),
		tick
	);
	assert_eq!(
		app.world()
			.resource::<LocalizationProgress<Root>>()
			.active()
			.ready,
		2
	);

	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.prepare_locale("es");
	pump(&mut app, |world| {
		world
			.resource::<LocalizationProgress<Hud>>()
			.preparation_status()
			== &PreparationStatus::Ready
	});
	let group = app.world().resource::<LocalizationProgress<Presentation>>();
	assert_eq!(group.preparation().unwrap().ready, 1);
	assert_eq!(group.preparation().unwrap().unloaded, 1);
	assert_eq!(group.preparation_status(), &PreparationStatus::Ready);

	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.commit_locale()
		.unwrap();
	app.update();
	assert_eq!(
		app.world()
			.resource::<LocalizationProgress<Hud>>()
			.active()
			.locale,
		"es"
	);
	assert!(
		app.world()
			.resource::<LocalizationProgress<Hud>>()
			.preparation()
			.is_none()
	);
	assert_eq!(calls.load(Ordering::Relaxed), 4);

	let weak = Arc::downgrade(&app.world().resource::<Hud>().0);

	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.unload::<Hud>();
	app.update();
	assert!(weak.upgrade().is_none());
	assert_eq!(
		app.world()
			.resource::<LocalizationProgress<Hud>>()
			.active()
			.unloaded,
		1
	);
}

#[test]
fn ready_scope_counters_cannot_hide_another_requested_modules_preparation_failure() {
	let mut app = App::new();
	app.add_plugins((
		MinimalPlugins,
		LocalizationPlugin::<Root, crate::Full>::from_bytes([
			("en", Hud::module_paths()[0], b"hud".as_slice()),
			("en", Panel::module_paths()[0], b"panel".as_slice()),
			("en", Other::module_paths()[0], b"other".as_slice()),
			("es", Hud::module_paths()[0], b"hud".as_slice()),
			("es", Panel::module_paths()[0], b"panel".as_slice()),
		])
		.unwrap(),
		LocalizationProgressPlugin::<Hud>::new(),
		LocalizationProgressPlugin::<Presentation>::new(),
	));

	app.finish();
	app.cleanup();
	pump(&mut app, |world| world.contains_resource::<Root>());
	assert!(
		!app.world()
			.contains_resource::<LocalizationProgress<Root>>()
	);

	app.world_mut()
		.resource_mut::<Localization<Root, crate::Full>>()
		.prepare_locale("es");
	pump(&mut app, |world| {
		let hud = world.resource::<LocalizationProgress<Hud>>();
		let group = world.resource::<LocalizationProgress<Presentation>>();
		hud.preparation().is_some_and(|value| value.ready == 1)
			&& group.preparation().is_some_and(|value| value.ready == 2)
			&& matches!(hud.preparation_status(), PreparationStatus::Failed(_))
	});
	assert_eq!(
		app.world()
			.resource::<LocalizationProgress<Hud>>()
			.active()
			.locale,
		"en"
	);
	assert!(
		app.world_mut()
			.resource_mut::<Localization<Root, crate::Full>>()
			.commit_locale()
			.is_err()
	);

	app.world_mut()
		.resource_mut::<Localization<Root, crate::Full>>()
		.cancel_preparation();
	app.update();
	assert!(
		app.world()
			.resource::<LocalizationProgress<Hud>>()
			.preparation()
			.is_none()
	);

	app.world_mut()
		.resource_mut::<Localization<Root, crate::Full>>()
		.prepare_locale("en");
	app.update();
	let hud = app.world().resource::<LocalizationProgress<Hud>>();
	assert_eq!(hud.active(), hud.preparation().unwrap());
	assert_eq!(hud.preparation_status(), &PreparationStatus::Ready);
}

#[test]
fn scope_subscriptions_bind_to_their_own_provider_and_loading_mode() {
	use crate::tests::TestCatalog;

	let mut app = App::new();
	app.add_plugins((
		MinimalPlugins,
		LocalizationProgressPlugin::<Hud>::new(),
		LocalizationProgressPlugin::<TestCatalog>::new(),
		LocalizationPlugin::<Root, Manual>::from_bytes([(
			"en",
			Hud::module_paths()[0],
			b"hud".as_slice(),
		)])
		.unwrap(),
		LocalizationPlugin::<TestCatalog, crate::Full>::from_bytes([(
			"ja",
			"ui.ftl",
			b"ja".as_slice(),
		)])
		.unwrap(),
	));

	app.finish();
	app.cleanup();
	pump(&mut app, |world| world.contains_resource::<TestCatalog>());
	assert!(!app.world().contains_resource::<Hud>());
	assert_eq!(
		app.world()
			.resource::<LocalizationProgress<TestCatalog>>()
			.active()
			.locale,
		"ja"
	);
	assert_eq!(
		app.world()
			.resource::<LocalizationProgress<TestCatalog>>()
			.active()
			.ready,
		1
	);
	assert_eq!(
		app.world()
			.resource::<LocalizationProgress<Hud>>()
			.active()
			.locale,
		"en"
	);
	assert_eq!(
		app.world()
			.resource::<LocalizationProgress<Hud>>()
			.active()
			.unloaded,
		1
	);

	let tick = app
		.world()
		.get_resource_ref::<LocalizationProgress<TestCatalog>>()
		.unwrap()
		.last_changed();

	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.load::<Hud>();
	pump(&mut app, |world| world.contains_resource::<Hud>());
	assert_eq!(
		app.world()
			.get_resource_ref::<LocalizationProgress<TestCatalog>>()
			.unwrap()
			.last_changed(),
		tick
	);
	assert_eq!(
		app.world()
			.resource::<LocalizationProgress<Hud>>()
			.active()
			.ready,
		1
	);
}

#[test]
fn group_recursion_excludes_ancestors_and_siblings_even_with_identical_leaf_sets() {
	let (mut app, source) = configured();
	app.add_plugins(LocalizationProgressPlugin::<Singleton>::new());
	assert!(
		app.world()
			.contains_resource::<LocalizationProgress<Singleton>>()
	);
	assert!(app.world().contains_resource::<LocalizationProgress<Hud>>());
	assert!(
		!app.world()
			.contains_resource::<LocalizationProgress<Presentation>>()
	);
	assert!(
		!app.world()
			.contains_resource::<LocalizationProgress<Panel>>()
	);
	assert!(
		!app.world()
			.contains_resource::<LocalizationProgress<Other>>()
	);
	assert!(
		!app.world()
			.contains_resource::<LocalizationProgress<Root>>()
	);
	let tick = app
		.world()
		.get_resource_ref::<LocalizationProgress<Hud>>()
		.unwrap()
		.last_changed();

	app.add_plugins(LocalizationProgressPlugin::<Presentation>::new());
	assert!(
		app.world()
			.contains_resource::<LocalizationProgress<Panel>>()
	);
	assert!(
		!app.world()
			.contains_resource::<LocalizationProgress<Other>>()
	);
	assert!(
		!app.world()
			.contains_resource::<LocalizationProgress<Root>>()
	);
	assert_eq!(
		app.world()
			.get_resource_ref::<LocalizationProgress<Hud>>()
			.unwrap()
			.last_changed(),
		tick
	);
	app.finish();
	app.cleanup();
	app.update();
	assert_eq!(source.count(), 0);
}

#[test]
fn changing_control_and_confirming_refresh_progress_without_changing_counts() {
	type Progress = LocalizationProgress<Root>;
	type State = Localization<Root, Manual>;

	let (mut app, source) = configured();
	app.add_plugins(LocalizationProgressPlugin::<Root>::new());
	app.world_mut().resource_mut::<State>().load::<Hud>();
	pump(&mut app, |_| source.count() == 1);
	source.release::<Hud>("en", 0);
	pump(&mut app, |world| world.contains_resource::<Hud>());
	app.world_mut().resource_mut::<State>().set_locale("es");
	pump(&mut app, |_| source.count() == 2);
	let progress = app.world().get_resource_ref::<Progress>().unwrap();
	let before = progress.last_changed();
	let counts = progress.preparation().unwrap().clone();
	assert_eq!(progress.preparation_status(), &PreparationStatus::Preparing);

	app.world_mut().resource_mut::<State>().prepare_locale("es");
	app.update();
	let progress = app.world().get_resource_ref::<Progress>().unwrap();
	assert_ne!(progress.last_changed(), before);
	assert_eq!(progress.preparation(), Some(&counts));
	assert_eq!(progress.preparation_status(), &PreparationStatus::Preparing);
	source.release::<Hud>("es", 0);
	pump(&mut app, |world| {
		world.resource::<Progress>().preparation_status() == &PreparationStatus::Ready
	});
	let counts = app
		.world()
		.resource::<Progress>()
		.preparation()
		.unwrap()
		.clone();

	let mut confirm = true;
	app.add_systems(Update, move |mut state: ResMut<State>| {
		if confirm {
			confirm = false;
			state.commit_locale().unwrap();
		}
	});
	app.update();
	let progress = app.world().resource::<Progress>();
	assert_eq!(
		progress.preparation_status(),
		&PreparationStatus::CommitPending
	);
	assert_eq!(progress.preparation(), Some(&counts));
	app.update();
	let progress = app.world().resource::<Progress>();
	assert_eq!(progress.preparation_status(), &PreparationStatus::Idle);
	assert_eq!(progress.active().locale, "es");
}

#[test]
fn automatic_progress_stays_scheduled_while_added_demand_is_loading() {
	type Progress = LocalizationProgress<Root>;
	type State = Localization<Root, Manual>;

	let (mut app, source) = configured();
	app.add_plugins(LocalizationProgressPlugin::<Root>::new());
	app.update();
	{
		let mut state = app.world_mut().resource_mut::<State>();
		state.set_locale("es");
		assert_eq!(state.preparation_status(), PreparationStatus::CommitPending);
		state.load::<Hud>();
		state.set_locale("es");
	}

	pump(&mut app, |_| source.count() == 2);
	let progress = app.world().resource::<Progress>();
	assert_eq!(
		progress.preparation_status(),
		&PreparationStatus::CommitPending
	);
	assert_eq!(progress.preparation().unwrap().loading, 1);
	app.world_mut().resource_mut::<State>().unload::<Hud>();
	app.update();
	let progress = app.world().resource::<Progress>();
	assert_eq!(progress.active().locale, "es");
	assert_eq!(progress.preparation_status(), &PreparationStatus::Idle);
}

#[test]
fn automatic_switch_stays_scheduled_after_removing_the_last_pending_module() {
	type Progress = LocalizationProgress<Root>;
	type State = Localization<Root, Manual>;

	let (mut app, source) = configured();
	app.add_plugins(LocalizationProgressPlugin::<Root>::new());
	app.world_mut().resource_mut::<State>().load::<Hud>();
	pump(&mut app, |_| source.count() == 1);
	app.world_mut().resource_mut::<State>().set_locale("es");
	pump(&mut app, |_| source.count() == 2);

	let mut remove = true;
	app.add_systems(Update, move |mut state: ResMut<State>| {
		if remove {
			remove = false;
			state.unload::<Hud>();
		}
	});

	app.update();
	let progress = app.world().resource::<Progress>();
	assert_eq!(
		progress.preparation_status(),
		&PreparationStatus::CommitPending
	);
	assert_eq!(progress.preparation().unwrap().total, 0);

	{
		let mut state = app.world_mut().resource_mut::<State>();
		state.load::<Panel>();
		assert_eq!(state.preparation_status(), PreparationStatus::CommitPending);
	}

	pump(&mut app, |_| source.count() == 4);
	let progress = app.world().resource::<Progress>();
	assert_eq!(
		progress.preparation_status(),
		&PreparationStatus::CommitPending
	);
	assert_eq!(progress.preparation().unwrap().loading, 1);

	source.release::<Panel>("es", 0);
	pump(&mut app, |world| {
		let progress = world.resource::<Progress>();
		assert_ne!(progress.preparation_status(), &PreparationStatus::Ready);
		assert_ne!(
			world.resource::<State>().preparation_status(),
			PreparationStatus::Ready
		);
		progress.active().locale == "es"
	});
}

#[test]
fn both_observation_types_are_passive_during_preparation_and_after_unload() {
	use crate::{ModuleStatus, View};

	type State = Localization<Root, Manual>;

	let (mut app, source) = configured();
	app.add_plugins(LocalizationProgressPlugin::<Root>::new());
	app.update();

	let state = app.world().resource::<State>();
	let preview = state.for_locale("es");
	assert_eq!(
		preview.status::<View<Presentation>>(),
		ModuleStatus::Unloaded
	);
	assert_eq!(preview.progress::<View<Presentation>>().unloaded, 2);
	assert_eq!(
		preview.diagnostics::<View<Presentation>>(),
		preview.diagnostics::<Presentation>()
	);
	assert!(state.preparation_progress::<View<Hud>>().is_none());
	assert!(state.preparation_diagnostics::<Hud>().is_none());
	app.update();
	assert_eq!(source.count(), 0);

	app.world_mut().resource_mut::<State>().load::<Hud>();
	pump(&mut app, |_| source.count() == 1);
	source.release::<Hud>("en", 0);
	pump(&mut app, |world| world.contains_resource::<Hud>());
	app.world_mut().resource_mut::<State>().prepare_locale("es");
	pump(&mut app, |_| source.count() == 2);
	let state = app.world().resource::<State>();
	assert_eq!(state.status::<View<Hud>>(), ModuleStatus::Ready);
	assert_eq!(state.progress::<View<Presentation>>().available, 1);
	assert_eq!(
		state
			.preparation_progress::<View<Presentation>>()
			.unwrap()
			.loading,
		1
	);
	assert_eq!(
		state.for_locale("es").status::<Hud>(),
		ModuleStatus::Loading
	);

	source.fail::<Hud>("es", 0);
	pump(&mut app, |world| {
		matches!(
			world.resource::<State>().preparation_status(),
			PreparationStatus::Failed(_)
		)
	});
	let state = app.world().resource::<State>();
	let preview = state.for_locale("es");
	let diagnostics = state.preparation_diagnostics::<View<Hud>>().unwrap();
	assert_eq!(diagnostics, preview.diagnostics::<Hud>());
	assert_eq!(diagnostics, preview.diagnostics::<View<Hud>>());
	assert!(matches!(diagnostics[0].status, ModuleStatus::Failed(_)));
	assert!(!diagnostics[0].usable);
	assert_eq!(
		state.preparation_progress::<Hud>().unwrap(),
		preview.progress::<View<Hud>>()
	);
	assert!(state.diagnostics::<View<Hud>>()[0].usable);
	assert_eq!(state.diagnostics::<Hud>(), state.diagnostics::<View<Hud>>());
	assert_eq!(
		app.world()
			.resource::<LocalizationProgress<Root>>()
			.preparation()
			.unwrap()
			.failed,
		1
	);

	let mut state = app.world_mut().resource_mut::<State>();
	state.cancel_preparation();
	state.unload::<Hud>();
	app.update();
	let state = app.world().resource::<State>();
	assert_eq!(state.status::<View<Hud>>(), ModuleStatus::Unloaded);
	assert_eq!(
		state.for_locale("es").status::<View<Hud>>(),
		ModuleStatus::Unloaded
	);
	assert_eq!(state.progress::<Presentation>().unloaded, 2);
	assert!(!state.diagnostics::<View<Hud>>()[0].usable);
	assert!(state.preparation_diagnostics::<View<Hud>>().is_none());
	assert_eq!(source.count(), 2);
}
