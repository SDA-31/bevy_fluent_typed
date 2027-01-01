use super::{Hud, Other, Panel, Root, controlled_mode, pump};
use crate::bevy::prelude::*;
use crate::{Lazy, Localization, Localized, PreparationStatus};

#[test]
fn root_removal_spans_pins_and_locale_switch_share_one_demand_union() {
	let (mut app, source) = controlled_mode::<Lazy>();
	let parent = app
		.world_mut()
		.spawn((
			Text::default(),
			Localized::<Text, Root>::new(|root| Ok(root.presentation.hud.0.to_string())),
		))
		.id();
	let span = app
		.world_mut()
		.spawn((
			TextSpan::default(),
			ChildOf(parent),
			Localized::<TextSpan, Hud>::new(|hud| Ok(hud.0.to_string())),
		))
		.id();
	pump(&mut app, |_| source.count() == 3);
	let english = source.release::<Hud>("en", 0);
	pump(&mut app, |world| {
		world.get::<TextSpan>(span).unwrap().0 == english
	});
	assert!(!app.world().contains_resource::<Root>());
	app.world_mut()
		.entity_mut(parent)
		.remove::<Localized<Text, Root>>();
	app.update();
	assert!(app.world().contains_resource::<Hud>());
	assert!(!app.world().contains_resource::<Panel>());
	assert!(!app.world().contains_resource::<Other>());
	app.world_mut()
		.resource_mut::<Localization<Root>>()
		.load::<Other>();
	pump(&mut app, |_| source.count() == 4);
	source.release::<Other>("en", 1);
	pump(&mut app, |world| world.contains_resource::<Other>());
	app.world_mut()
		.resource_mut::<Localization<Root>>()
		.set_locale("es");
	pump(&mut app, |_| source.count() == 6);
	assert_eq!(app.world().get::<TextSpan>(span).unwrap().0, english);
	assert_eq!(
		app.world()
			.resource::<Localization<Root>>()
			.prepared_locale(),
		Some("es")
	);
	{
		let progress = app
			.world()
			.resource::<Localization<Root>>()
			.progress::<Root>();
		assert_eq!(progress.locale, "en");
		assert_eq!(progress.total, 3);
		assert_eq!(progress.ready, 2);
		assert_eq!(progress.available, 2);
		assert_eq!(progress.unloaded, 1);
	}

	let spanish = source.release::<Hud>("es", 0);
	for _ in 0..5 {
		app.update();
	}
	assert_eq!(app.world().get::<TextSpan>(span).unwrap().0, english);
	assert_eq!(
		app.world()
			.resource::<Localization<Root>>()
			.preparation_status(),
		PreparationStatus::Preparing
	);
	source.release::<Other>("es", 0);
	pump(&mut app, |world| {
		world.resource::<Localization<Root>>().locale() == "es"
	});
	assert_eq!(app.world().get::<TextSpan>(span).unwrap().0, spanish);
	assert!(app.world().get::<Text>(span).is_none());
	assert!(app.world().get::<Text2d>(span).is_none());
	{
		let progress = app
			.world()
			.resource::<Localization<Root>>()
			.progress::<Root>();
		assert_eq!(progress.locale, "es");
		assert_eq!(progress.ready, 2);
		assert_eq!(progress.available, 2);
		assert_eq!(progress.unloaded, 1);
	}

	app.world_mut().despawn(span);
	app.update();
	assert!(!app.world().contains_resource::<Hud>());
	assert!(app.world().contains_resource::<Other>());
	app.world_mut()
		.resource_mut::<Localization<Root>>()
		.unload::<Other>();
	app.update();
	assert!(!app.world().contains_resource::<Other>());
	{
		let progress = app
			.world()
			.resource::<Localization<Root>>()
			.progress::<Root>();
		assert_eq!(progress.unloaded, 3);
		assert_eq!(progress.available, 0);
	}
}

#[test]
fn a_nested_pin_reassembles_all_parents_together_and_keeps_exact_navigation() {
	use super::{Presentation, Singleton};
	use crate::{Manual, ScopeCommand};
	use std::sync::Arc;

	type State = Localization<Root, Manual>;
	let (mut app, source) = super::controlled();
	app.world_mut().resource_mut::<State>().load::<Root>();
	pump(&mut app, |_| source.count() == 3);
	let first = source.release::<Hud>("en", 0);
	source.release::<Panel>("en", 0);
	source.release::<Other>("en", 0);
	pump(&mut app, |world| world.contains_resource::<Root>());
	let preview = app
		.world_mut()
		.resource_mut::<State>()
		.for_locale_mut("en")
		.hold::<Hud>();
	app.world_mut()
		.commands()
		.queue(ScopeCommand::<Singleton>::__primary(Some("es")));
	pump(&mut app, |_| source.count() == 4);
	assert_eq!(*app.world().resource::<Root>().presentation.hud.0, first);
	let spanish = source.release::<Hud>("es", 0);
	pump(&mut app, |world| *world.resource::<Hud>().0 == spanish);

	let world = app.world();
	let leaf = &world.resource::<Hud>().0;
	assert!(Arc::ptr_eq(leaf, &world.resource::<Presentation>().hud.0));
	assert!(Arc::ptr_eq(
		leaf,
		&world.resource::<Root>().presentation.hud.0
	));
	let state = world.resource::<State>();
	assert!(Arc::ptr_eq(
		leaf,
		&state.catalog().unwrap().presentation.hud.0
	));
	assert_eq!(*state.for_locale("en").get::<Hud>().unwrap().0, first);
	assert_eq!(*state.for_locale("es").get::<Hud>().unwrap().0, spanish);

	app.world_mut()
		.commands()
		.queue(ScopeCommand::<Singleton>::__primary(None));
	app.update();
	assert_eq!(*app.world().resource::<Root>().presentation.hud.0, first);
	assert_eq!(source.count(), 4);
	drop(preview);
}

#[test]
fn full_reserve_survives_commit_and_is_replaced_with_the_recovered_resource() {
	use crate::{Manual, ModuleStatus, ScopeCommand};
	use std::sync::Arc;

	type State = Localization<Root, Manual>;
	let (mut app, source) = super::controlled();
	app.world_mut()
		.commands()
		.queue(ScopeCommand::<Root>::__fallback(Some(Some("en"))).load());
	pump(&mut app, |_| source.count() == 3);
	let first = source.release::<Hud>("en", 0);
	source.release::<Panel>("en", 0);
	source.release::<Other>("en", 0);
	pump(&mut app, |world| world.contains_resource::<Root>());
	app.world_mut().resource_mut::<State>().set_locale("es");
	pump(&mut app, |_| source.count() == 6);
	source.release::<Panel>("es", 0);
	source.release::<Other>("es", 0);
	source.fail::<Hud>("es", 0);
	pump(&mut app, |world| world.resource::<State>().locale() == "es");

	let world = app.world();
	let state = world.resource::<State>();
	assert_eq!(*world.resource::<Hud>().0, first);
	assert!(Arc::ptr_eq(
		&world.resource::<Hud>().0,
		&world.resource::<Root>().presentation.hud.0
	));
	assert!(matches!(
		state.for_locale("es").status::<Hud>(),
		ModuleStatus::Failed(_)
	));
	assert!(state.for_locale("es").get::<Hud>().is_err());
	assert_eq!(*state.for_locale("en").get::<Hud>().unwrap().0, first);
	assert_eq!(source.count(), 6);

	app.world_mut().resource_mut::<State>().load::<Root>();
	pump(&mut app, |_| source.count() == 7);
	assert_eq!(*app.world().resource::<Hud>().0, first);
	let recovered = source.release::<Hud>("es", 1);
	pump(&mut app, |world| *world.resource::<Hud>().0 == recovered);
	assert_eq!(
		*app.world().resource::<Root>().presentation.hud.0,
		recovered
	);
}

#[test]
fn releasing_a_selected_resource_keeps_a_matching_foreign_preview_passive() {
	use crate::{Manual, ScopeCommand};

	type State = Localization<Root, Manual>;
	let (mut app, source) = super::controlled();
	app.world_mut()
		.resource_mut::<State>()
		.for_locale_mut("es")
		.load::<Hud>();
	app.world_mut()
		.commands()
		.queue(ScopeCommand::<Hud>::__primary(Some("es")));
	pump(&mut app, |_| source.count() == 1);
	let spanish = source.release::<Hud>("es", 0);
	pump(&mut app, |world| {
		world
			.resource::<State>()
			.for_locale("es")
			.get::<Hud>()
			.is_ok()
	});
	assert!(!app.world().contains_resource::<Hud>());
	app.world_mut().resource_mut::<State>().load::<Hud>();
	app.update();
	assert_eq!(*app.world().resource::<Hud>().0, spanish);
	app.world_mut().resource_mut::<State>().unload::<Hud>();
	app.update();
	assert!(!app.world().contains_resource::<Hud>());
	let state = app.world().resource::<State>();
	assert_eq!(*state.for_locale("es").get::<Hud>().unwrap().0, spanish);
	assert_eq!(source.count(), 1);
}
