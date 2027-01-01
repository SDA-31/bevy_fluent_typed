//! Lease demand and its release queue survive explicit locale preparation.
use super::{Hud, Panel, Root, controlled, pump};
use crate::bevy::prelude::*;
use crate::{Localization, Localized, Manual, PreparationStatus};

#[test]
fn new_lease_delays_a_queued_commit_and_existing_owners_survive_publication() {
	let (mut app, source) = controlled();
	let (first, second) = {
		let mut state = app.world_mut().resource_mut::<Localization<Root, Manual>>();
		(state.hold::<Hud>(), state.hold::<Hud>())
	};
	let label = app
		.world_mut()
		.spawn((
			Text::default(),
			Localized::<Text, Hud>::new(|hud| Ok(hud.0.as_str().to_owned())),
		))
		.id();
	pump(&mut app, |_| source.count() == 1);
	let active = source.release::<Hud>("en", 0);
	pump(&mut app, |world| {
		world
			.get::<Text>(label)
			.is_some_and(|text| text.0 == active)
	});

	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.prepare_locale("es");
	pump(&mut app, |_| source.count() == 2);
	let target = source.release::<Hud>("es", 0);
	pump(&mut app, |world| {
		world
			.resource::<Localization<Root, Manual>>()
			.preparation_status()
			== PreparationStatus::Ready
	});

	let panel = {
		let mut state = app.world_mut().resource_mut::<Localization<Root, Manual>>();
		state.commit_locale().unwrap();
		assert_eq!(state.preparation_status(), PreparationStatus::CommitPending);
		let panel = state.hold::<Panel>();
		assert_eq!(state.preparation_status(), PreparationStatus::CommitPending);
		panel
	};
	pump(&mut app, |_| source.count() == 4);
	assert_eq!(app.world().get::<Text>(label).unwrap().0, active);
	assert_eq!(
		app.world()
			.resource::<Localization<Root, Manual>>()
			.locale(),
		"en"
	);
	source.release::<Panel>("en", 0);
	source.release::<Panel>("es", 0);
	pump(&mut app, |world| {
		world.resource::<Localization<Root, Manual>>().locale() == "es"
	});

	drop(first);
	app.update();
	assert_eq!(
		app.world()
			.resource::<Localization<Root, Manual>>()
			.locale(),
		"es"
	);
	assert_eq!(app.world().get::<Text>(label).unwrap().0, target);
	assert!(app.world().contains_resource::<Hud>());
	assert!(app.world().contains_resource::<Panel>());

	drop(panel);
	app.update();
	assert!(!app.world().contains_resource::<Panel>());
	assert!(app.world().contains_resource::<Hud>());
	drop(second);
	app.update();
	assert!(!app.world().contains_resource::<Hud>());
	assert!(app.world().get::<Text>(label).unwrap().0.is_empty());
}

#[test]
fn dropping_a_target_owner_releases_its_pending_work_before_commit() {
	let (mut app, source) = controlled();
	let (hud, panel) = {
		let mut state = app.world_mut().resource_mut::<Localization<Root, Manual>>();
		(state.hold::<Hud>(), state.hold::<Panel>())
	};
	pump(&mut app, |_| source.count() == 2);
	source.release::<Hud>("en", 0);
	source.release::<Panel>("en", 0);
	pump(&mut app, |world| world.contains_resource::<Panel>());
	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.prepare_locale("es");
	pump(&mut app, |_| source.count() == 4);
	source.release::<Hud>("es", 0);
	pump(&mut app, |world| {
		world
			.resource::<Localization<Root, Manual>>()
			.preparation
			.as_ref()
			.unwrap()
			.store
			.get::<Hud>()
			.is_ok()
	});

	drop(panel);
	app.update();
	let state = app.world().resource::<Localization<Root, Manual>>();
	assert_eq!(state.preparation_status(), PreparationStatus::Ready);
	assert!(
		!state
			.preparation
			.as_ref()
			.unwrap()
			.entries
			.contains_key("presentation/panel.ftl")
	);
	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.commit_locale()
		.unwrap();
	app.update();
	assert!(app.world().contains_resource::<Hud>());
	assert!(!app.world().contains_resource::<Panel>());

	source.release::<Panel>("es", 0);
	app.update();
	assert!(!app.world().contains_resource::<Panel>());
	drop(hud);
	app.update();
	assert!(!app.world().contains_resource::<Hud>());
}

#[test]
fn reload_after_scheduling_rechecks_all_following_modules_before_publication() {
	type State = Localization<Root, Manual>;

	for automatic in [true, false] {
		let (mut app, source) = controlled();
		app.world_mut().resource_mut::<State>().load::<Hud>();
		pump(&mut app, |_| source.count() == 1);
		source.release::<Hud>("en", 0);
		pump(&mut app, |world| world.contains_resource::<Hud>());
		app.world_mut().resource_mut::<State>().prepare_locale("es");
		pump(&mut app, |_| source.count() == 2);
		source.release::<Hud>("es", 0);
		pump(&mut app, |world| {
			world.resource::<State>().preparation_status() == PreparationStatus::Ready
		});

		{
			let mut state = app.world_mut().resource_mut::<State>();

			if automatic {
				state.set_locale("es");
			} else {
				state.commit_locale().unwrap();
			}
		}

		reload(&mut app);
		pump(&mut app, |_| source.count() == 4);
		let state = app.world().resource::<State>();
		assert_eq!(state.preparation_status(), PreparationStatus::CommitPending);
		assert_eq!(state.preparation_progress::<Hud>().unwrap().loading, 1);
		assert_eq!(state.locale(), "en");

		source.release::<Hud>("en", 1);
		let latest = source.release::<Hud>("es", 1);
		pump(&mut app, |world| world.resource::<State>().locale() == "es");
		assert_eq!(app.world().resource::<Hud>().0.as_str(), latest);
	}
}

fn reload(app: &mut App) {
	#[cfg(feature = "bevy-0-16")]
	app.world_mut()
		.send_event(crate::ReloadCatalogs::<Root>::default());
	#[cfg(not(feature = "bevy-0-16"))]
	app.world_mut()
		.write_message(crate::ReloadCatalogs::<Root>::default());
}

#[test]
fn queued_reload_does_not_hide_the_failure_that_revoked_confirmation() {
	type State = Localization<Root, Manual>;

	let (mut app, source) = controlled();
	app.update();
	{
		let mut state = app.world_mut().resource_mut::<State>();
		state.prepare_locale("es");
		state.commit_locale().unwrap();
		state.load::<Hud>();
	}

	pump(&mut app, |_| source.count() == 2);
	reload(&mut app);
	app.update();
	source.fail::<Hud>("es", 0);
	pump(&mut app, |_| source.count() == 3);
	source.release::<Hud>("es", 1);
	pump(&mut app, |world| {
		world.resource::<State>().preparation_status() == PreparationStatus::Ready
	});
	assert_eq!(app.world().resource::<State>().locale(), "en");
	app.world_mut()
		.resource_mut::<State>()
		.commit_locale()
		.unwrap();
	app.update();
	assert_eq!(app.world().resource::<State>().locale(), "es");
}

#[test]
fn pinning_a_ready_branch_during_preparation_survives_cancellation_and_commit() {
	use crate::ScopeCommand;
	type State = Localization<Root, Manual>;

	for commit in [false, true] {
		let (mut app, source) = controlled();
		let _hud = app.world_mut().resource_mut::<State>().hold::<Hud>();
		let _panel = app.world_mut().resource_mut::<State>().hold::<Panel>();
		pump(&mut app, |_| source.count() == 2);
		source.release::<Hud>("en", 0);
		let english = source.release::<Panel>("en", 0);
		pump(&mut app, |world| {
			world.contains_resource::<super::Presentation>()
		});
		app.world_mut().resource_mut::<State>().prepare_locale("es");
		pump(&mut app, |_| source.count() == 4);
		let spanish = source.release::<Hud>("es", 0);
		let panel = source.release::<Panel>("es", 0);
		pump(&mut app, |world| {
			world.resource::<State>().preparation_status() == PreparationStatus::Ready
		});
		app.world_mut()
			.commands()
			.queue(ScopeCommand::<Hud>::__primary(Some("es")));
		app.update();
		assert_eq!(*app.world().resource::<Hud>().0, spanish);
		assert_eq!(*app.world().resource::<Panel>().0, english);
		let mut state = app.world_mut().resource_mut::<State>();
		assert_eq!(state.locale(), "en");
		assert_eq!(state.preparation_status(), PreparationStatus::Ready);

		if commit {
			state.commit_locale().unwrap();
		} else {
			state.cancel_preparation();
		}

		app.update();
		let world = app.world();
		assert_eq!(*world.resource::<Hud>().0, spanish);
		assert_eq!(
			*world.resource::<Panel>().0,
			if commit { panel } else { english }
		);
		assert_eq!(
			world.resource::<State>().preparation_status(),
			PreparationStatus::Idle
		);
		assert_eq!(source.count(), 4);
	}
}

#[test]
fn each_binding_must_permit_its_own_reserve_before_the_locale_can_change() {
	use crate::{CachePolicy, Lazy, cache_policy::ProviderCachePolicy};
	type State = Localization<Root>;

	for policy in [CachePolicy::Rendered, CachePolicy::None] {
		let (mut app, source) = super::controlled_mode::<Lazy>();
		app.insert_resource(ProviderCachePolicy::<Root>::new(policy));
		let message = || Localized::<Text, Hud>::new(|hud| Ok(hud.0.to_string()));
		let allowed = app
			.world_mut()
			.spawn((Text::default(), message().with_fallback_locale("en")))
			.id();
		let blocked = app
			.world_mut()
			.spawn((Text::default(), message().without_fallback_locale()))
			.id();
		pump(&mut app, |_| source.count() == 1);
		let english = source.release::<Hud>("en", 0);
		pump(&mut app, |world| {
			world.get::<Text>(allowed).unwrap().0 == english
		});
		app.world_mut().resource_mut::<State>().set_locale("es");
		pump(&mut app, |_| source.count() == 2);
		source.fail::<Hud>("es", 0);
		pump(&mut app, |world| {
			matches!(
				world.resource::<State>().preparation_status(),
				PreparationStatus::Failed(_)
			)
		});
		assert_eq!(app.world().resource::<State>().locale(), "en");
		assert_eq!(app.world().get::<Text>(blocked).unwrap().0, english);
		app.world_mut().despawn(blocked);
		pump(&mut app, |world| world.resource::<State>().locale() == "es");
		let state = app.world().resource::<State>();
		assert_eq!(*state.for_locale("en").get::<Hud>().unwrap().0, english);
		assert_eq!(source.count(), 2);
	}
}
