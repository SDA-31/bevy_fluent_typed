use super::{Hud, Other, Panel, Presentation, Root, controlled_mode, pump};
use crate::bevy::prelude::*;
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
			Localized::<Text, Hud>::new(|hud| hud.0.to_string()),
		))
		.id();
	let group = app
		.world_mut()
		.spawn((
			Text::default(),
			Localized::<Text, Presentation>::new(|group| group.panel.0.to_string()),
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

#[cfg(all(
	feature = "manifest",
	any(feature = "bevy-0-18", feature = "bevy-0-19", feature = "bevy-0-20")
))]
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
					Localized::<Text, Hud>::new(|hud| hud.0.to_string()),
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
