use super::{Hud, Other, Panel, Presentation, Root, controlled_mode, pump};
use crate::bevy::{ecs as bevy_ecs, prelude::*};
use crate::{Lazy, Localized};
#[cfg(any(feature = "bevy-0-18", feature = "bevy-0-19", feature = "bevy-0-20"))]
use std::sync::{
	Arc,
	atomic::{AtomicUsize, Ordering},
};

#[test]
fn automatic_group_and_leaf_owners_load_only_their_union_and_release_independently() {
	let (mut app, source) = controlled_mode::<Lazy>();
	let hud = app
		.world_mut()
		.spawn((
			Text::default(),
			Localized::<Text, Hud>::new(|hud| Ok(hud.0.to_string())),
		))
		.id();
	let group = app
		.world_mut()
		.spawn((
			Text::default(),
			Localized::<Text, Presentation>::new(|group| Ok(group.panel.0.to_string())),
		))
		.id();
	pump(&mut app, |_| source.count() == 2);
	source.release::<Hud>("en", 0);
	source.release::<Panel>("en", 0);
	pump(&mut app, |world| world.contains_resource::<Presentation>());
	assert!(!app.world().contains_resource::<Other>());
	assert!(!app.world().contains_resource::<Root>());
	app.world_mut().despawn(group);
	app.update();
	assert!(app.world().contains_resource::<Hud>());
	assert!(!app.world().contains_resource::<Panel>());
	app.world_mut().despawn(hud);
	app.update();
	assert!(!app.world().contains_resource::<Hud>());
	assert_eq!(source.count(), 2);
}

#[test]
#[cfg(any(feature = "bevy-0-18", feature = "bevy-0-19", feature = "bevy-0-20"))]
fn required_leaf_system_loads_only_its_module_without_manual_requests() {
	let (mut app, source) = controlled_mode::<Lazy>();
	let runs = Arc::new(AtomicUsize::new(0));
	let observed = runs.clone();
	app.add_systems(Update, move |_: Res<Hud>| {
		observed.fetch_add(1, Ordering::Relaxed);
	});
	pump(&mut app, |_| source.count() == 1);
	source.release::<Hud>("en", 0);
	pump(&mut app, |_| runs.load(Ordering::Relaxed) > 0);
	assert!(app.world().contains_resource::<Hud>());
	assert!(!app.world().contains_resource::<Panel>());
	assert!(!app.world().contains_resource::<Other>());
	assert_eq!(source.count(), 1);
}

#[cfg(any(feature = "bevy-0-18", feature = "bevy-0-19", feature = "bevy-0-20"))]
#[test]
fn manifest_only_plugin_and_required_leaf_consumer_leave_siblings_unloaded() {
	use crate::{Localization, LocalizationManifest, LocalizationPlugin, ModuleStatus};

	let manifest = LocalizationManifest::__embedded((
		"en",
		"en",
		".",
		&[
			("en", "presentation/hud.ftl", b"hud"),
			("en", "presentation/panel.ftl", b"panel"),
			("en", "other.ftl", b"other"),
		],
	));
	let mut app = App::new();
	app.add_plugins((
		MinimalPlugins,
		AssetPlugin::default(),
		LocalizationPlugin::<Root>::new(manifest),
	))
	.add_systems(Update, |hud: Res<Hud>| assert_eq!(&**hud.0, "hud"));
	app.update();
	app.update();
	assert!(app.world().contains_resource::<Hud>());
	assert!(!app.world().contains_resource::<Panel>());
	assert!(!app.world().contains_resource::<Other>());
	assert_eq!(
		app.world()
			.resource::<Localization<Root>>()
			.status::<Panel>(),
		ModuleStatus::Unloaded
	);
}

#[test]
fn preparing_a_future_screen_uses_only_current_demand_in_lazy_and_manual() {
	use crate::{Localization, Manual, PreparationStatus};

	fn verify<M: crate::LoadingMode>(
		hold: fn(&mut Localization<Root, M>) -> crate::ModuleLease<Hud>,
	) {
		for hold_before in [false, true] {
			let (mut app, source) = controlled_mode::<M>();
			app.update();
			let lease = {
				let mut state = app.world_mut().resource_mut::<Localization<Root, M>>();
				let lease = hold_before.then(|| hold(&mut state));
				state.prepare_locale("es");

				if !hold_before {
					assert_eq!(state.preparation_status(), PreparationStatus::Ready);
					assert_eq!(source.count(), 0);
				}

				let lease = lease.unwrap_or_else(|| hold(&mut state));
				assert_eq!(state.preparation_status(), PreparationStatus::Preparing);
				lease
			};

			pump(&mut app, |_| source.count() == 2);
			source.release::<Hud>("en", 0);
			let target = source.release::<Hud>("es", 0);
			pump(&mut app, |world| {
				world.contains_resource::<Hud>()
					&& world
						.resource::<Localization<Root, M>>()
						.preparation_status()
						== PreparationStatus::Ready
			});

			app.world_mut()
				.resource_mut::<Localization<Root, M>>()
				.commit_locale()
				.unwrap();
			app.update();
			let label = app
				.world_mut()
				.spawn((
					Text::default(),
					Localized::<Text, Hud>::new(|hud| Ok(hud.0.to_string())),
				))
				.id();
			app.update();
			assert_eq!(app.world().get::<Text>(label).unwrap().0, target);

			drop(lease);
			app.update();
			assert_eq!(app.world().contains_resource::<Hud>(), M::AUTOMATIC);
			assert_eq!(source.count(), 2);
			app.world_mut().despawn(label);
			app.update();
			assert!(!app.world().contains_resource::<Hud>());
		}
	}

	verify::<Lazy>(Localization::<Root, Lazy>::hold::<Hud>);
	verify::<Manual>(Localization::<Root, Manual>::hold::<Hud>);
}

#[test]
fn full_prepares_every_module_even_before_the_first_screen_opens() {
	use crate::{Full, Localization, PreparationStatus};

	let (mut app, source) = controlled_mode::<Full>();
	pump(&mut app, |_| source.count() == 3);
	app.world_mut()
		.resource_mut::<Localization<Root, Full>>()
		.prepare_locale("es");
	pump(&mut app, |_| source.count() == 6);

	for locale in ["en", "es"] {
		source.release::<Hud>(locale, 0);
		source.release::<Panel>(locale, 0);
		source.release::<Other>(locale, 0);
	}

	pump(&mut app, |world| {
		world.contains_resource::<Root>()
			&& world
				.resource::<Localization<Root, Full>>()
				.preparation_status()
				== PreparationStatus::Ready
	});
	assert_eq!(source.count(), 6);
}

#[test]
fn cancelling_a_future_screen_releases_its_last_lazy_owner() {
	use crate::{Localization, PreparationStatus};

	let (mut app, source) = controlled_mode::<Lazy>();
	app.update();
	let lease = {
		let mut state = app.world_mut().resource_mut::<Localization<Root>>();
		state.prepare_locale("es");
		state.hold::<Hud>()
	};
	pump(&mut app, |_| source.count() == 2);

	app.world_mut()
		.resource_mut::<Localization<Root>>()
		.cancel_preparation();
	drop(lease);
	app.update();
	source.release::<Hud>("en", 0);
	source.release::<Hud>("es", 0);
	app.update();

	let state = app.world().resource::<Localization<Root>>();
	assert_eq!(state.locale(), "en");
	assert_eq!(state.preparation_status(), PreparationStatus::Idle);
	assert!(state.desired().is_empty());
	assert!(!app.world().contains_resource::<Hud>());
	assert_eq!(source.count(), 2);
}

#[derive(Resource, Default)]
struct Rejections {
	modules: Vec<String>,
	bindings: usize,
}

fn record_rejections(
	mut loads: crate::CatalogUpdateReader<Root>,
	mut bindings: crate::BindingFailedReader<Root>,
	mut journal: ResMut<Rejections>,
) {
	for event in loads.read() {
		if let crate::CatalogUpdate::Rejected {
			locale: Some("en"),
			path,
			..
		} = event
		{
			journal.modules.push(path.clone());
		}
	}

	journal.bindings += bindings.read().count();
}

#[test]
fn the_first_blocking_leaf_stays_visible_while_other_answers_arrive() {
	use crate::{BindingFailure, BindingStatus, FluentScope};
	use std::sync::{
		Arc as Shared,
		atomic::{AtomicUsize as Counter, Ordering as Order},
	};

	type Label = Localized<Text, Presentation>;

	for panel_first in [true, false] {
		let (mut app, source) = controlled_mode::<Lazy>();
		app.init_resource::<Rejections>()
			.add_systems(Last, record_rejections);

		let count = Shared::new(Counter::new(0));
		let calls = count.clone();
		let label = Label::new(move |group| {
			calls.fetch_add(1, Order::Relaxed);
			Ok(group.hud.0.to_string())
		})
		.with_fallback_locale("es")
		.with_placeholder("pending");
		let owner = app.world_mut().spawn((Text::new("10"), label)).id();
		let backup = app
			.world_mut()
			.spawn((
				Text::default(),
				Label::new(|_| Ok(String::new())).with_locale("es"),
			))
			.id();
		pump(&mut app, |_| source.count() == 4);
		let hud = source.release::<Hud>("es", 0);
		source.release::<Panel>("es", 0);
		pump(&mut app, |world| {
			matches!(
				world.get::<Label>(backup).unwrap().status(),
				BindingStatus::Ready { .. }
			)
		});
		assert_eq!(app.world().get::<Text>(owner).unwrap().0, "pending");
		assert_eq!(count.load(Order::Relaxed), 0);
		let path = if panel_first {
			source.fail::<Panel>("en", 0);
			Panel::module_paths()[0]
		} else {
			source.fail::<Hud>("en", 0);
			Hud::module_paths()[0]
		};
		pump(&mut app, |world| world.get::<Text>(owner).unwrap().0 == hud);
		let check = |world: &World| {
			let label = world.entity(owner).get_ref::<Label>().unwrap();
			let BindingStatus::Ready {
				locale: "es",
				fallback_cause: Some(BindingFailure::Module { path: failed, .. }),
			} = label.status()
			else {
				panic!("missing fallback")
			};
			assert_eq!(*failed, path);
			assert_eq!(count.load(Order::Relaxed), 1);
			label.last_changed()
		};
		let tick = check(app.world());
		if panel_first {
			source.fail::<Hud>("en", 0);
		} else {
			source.fail::<Panel>("en", 0);
		}

		pump(&mut app, |world| {
			let state = world.resource::<crate::Localization<Root>>();
			matches!(state.status::<Hud>(), crate::ModuleStatus::Failed(_))
				&& matches!(state.status::<Panel>(), crate::ModuleStatus::Failed(_))
		});
		assert_eq!(tick, check(app.world()));
		let journal = app.world().resource::<Rejections>();
		let paths = [Hud::module_paths()[0], Panel::module_paths()[0]];
		assert_eq!(journal.bindings, 0);
		assert_eq!(journal.modules.len(), 2);
		assert_eq!(journal.modules[0], path);
		assert_ne!(journal.modules[0], journal.modules[1]);
		assert!(
			journal
				.modules
				.iter()
				.all(|item| paths.contains(&item.as_str()))
		);

		let state = app.world().resource::<crate::Localization<Root>>();
		let diagnostics = state.diagnostics::<Presentation>();
		assert_eq!(diagnostics.len(), 2);
		assert!(
			diagnostics.iter().all(|row| paths.contains(&row.path)
				&& matches!(row.status, crate::ModuleStatus::Failed(_)))
		);

		app.world_mut().despawn(backup);
		app.update();
		assert_eq!(app.world().get::<Text>(owner).unwrap().0, hud);
		assert_eq!(source.count(), 4);
	}
}

#[test]
fn a_late_group_error_is_reported_without_repeating_the_final_binding_failure() {
	use crate::{BindingFailure, BindingStatus, FluentScope, Localization};

	type Label = Localized<Text, Presentation>;

	let (mut app, source) = controlled_mode::<Lazy>();
	app.init_resource::<Rejections>()
		.add_systems(Last, record_rejections);
	let owner = app
		.world_mut()
		.spawn((
			Text::new("old"),
			Label::new(|group| Ok(group.hud.0.to_string()))
				.without_fallback_locale()
				.with_placeholder("—"),
		))
		.id();

	pump(&mut app, |_| source.count() == 2);
	source.fail::<Panel>("en", 0);
	pump(&mut app, |world| {
		world.resource::<Rejections>().bindings == 1
	});

	let failed_path = |world: &World| {
		let BindingStatus::Failed {
			failures: [BindingFailure::Module { path, .. }],
		} = world.get::<Label>(owner).unwrap().status()
		else {
			panic!("expected one blocking module")
		};
		*path
	};

	assert_eq!(failed_path(app.world()), Panel::module_paths()[0]);
	source.fail::<Hud>("en", 0);
	pump(&mut app, |world| {
		world.resource::<Rejections>().modules.len() == 2
	});
	assert_eq!(app.world().resource::<Rejections>().bindings, 1);
	assert_eq!(failed_path(app.world()), Panel::module_paths()[0]);
	assert_eq!(app.world().get::<Text>(owner).unwrap().0, "—");

	app.world_mut()
		.resource_mut::<Localization<Root>>()
		.load::<Panel>();
	pump(&mut app, |_| source.count() == 3);
	source.release::<Panel>("en", 1);
	pump(&mut app, |world| world.contains_resource::<Panel>());
	assert_eq!(failed_path(app.world()), Hud::module_paths()[0]);
	assert_eq!(app.world().resource::<Rejections>().bindings, 2);

	app.world_mut()
		.resource_mut::<Localization<Root>>()
		.load::<Hud>();
	pump(&mut app, |_| source.count() == 4);
	let hud = source.release::<Hud>("en", 1);
	pump(&mut app, |world| world.get::<Text>(owner).unwrap().0 == hud);
	assert!(matches!(
		app.world().get::<Label>(owner).unwrap().status(),
		BindingStatus::Ready {
			locale: "en",
			fallback_cause: None
		}
	));
	assert_eq!(app.world().resource::<Rejections>().bindings, 2);
}
