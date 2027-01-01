//! Fixed and following bindings share the public adapter and source ownership contracts.
use crate::bevy::{
	ecs as bevy_ecs,
	prelude::{
		App, Color, Component, EntityWorldMut, MinimalPlugins, Text, Text2d, TextColor, Transform,
		Visibility,
	},
};
use crate::tests::{TestCatalog, pump};
use crate::{
	CachePolicy, Full, Localization, LocalizationPlugin, LocalizationTarget, LocalizationUpdate,
	Localized, Manual, Msg,
};
use std::sync::{
	Arc, Mutex,
	atomic::{AtomicUsize, Ordering},
};

#[derive(Component, Default)]
struct Caption(String);

impl LocalizationTarget for Caption {
	type Data = &'static mut Self;
	type Filter = ();

	fn apply(entity: &mut EntityWorldMut<'_>, update: &mut LocalizationUpdate<'_>) {
		let Some(target) = entity.get_mut::<Self>() else {
			return;
		};
		update.set_text(target.map_unchanged(|target| &mut target.0));
	}
}

#[test]
fn one_message_updates_ui_and_world_text_without_replacing_their_style_or_position() {
	for policy in [CachePolicy::Rendered, CachePolicy::None] {
		let mut app = App::new();
		let plugin = LocalizationPlugin::<TestCatalog>::from_bytes([
			("ja", "ui.ftl", b"Japanese".as_slice()),
			("es", "ui.ftl", b"Spanish".as_slice()),
			("de", "ui.ftl", b"German".as_slice()),
		])
		.unwrap()
		.with_cache_policy(policy);
		app.add_plugins((MinimalPlugins, plugin));

		let message = Msg::<TestCatalog>::new(|scope| Ok(scope.0.clone()));
		let color = Color::srgb(0.2, 0.4, 0.6);
		let position = Transform::from_xyz(3.0, 5.0, 7.0);
		let label = app
			.world_mut()
			.spawn((
				Text::default(),
				TextColor(color),
				Localized::<Text, _>::from(message.clone()),
			))
			.id();
		let caption = app
			.world_mut()
			.spawn((
				Text2d::default(),
				TextColor(color),
				position,
				Localized::<Text2d, _>::from(message.clone()),
			))
			.id();

		pump(&mut app, |world| {
			world.get::<Text>(label).unwrap().0 == "Japanese"
				&& world.get::<Text2d>(caption).unwrap().0 == "Japanese"
		});
		app.world_mut()
			.resource_mut::<Localization<TestCatalog>>()
			.set_locale("es");
		pump(&mut app, |world| {
			world.get::<Text>(label).unwrap().0 == "Spanish"
				&& world.get::<Text2d>(caption).unwrap().0 == "Spanish"
		});

		for entity in [label, caption] {
			assert_eq!(app.world().get::<TextColor>(entity).unwrap().0, color);
		}

		assert_eq!(app.world().get::<Transform>(caption), Some(&position));
		app.world_mut().entity_mut(label).insert(Visibility::Hidden);
		app.world_mut()
			.resource_mut::<Localization<TestCatalog>>()
			.set_locale("de");
		pump(&mut app, |world| {
			world.get::<Text>(label).unwrap().0 == "German"
				&& world.get::<Text2d>(caption).unwrap().0 == "German"
		});
		app.world_mut().despawn(label);
		let reopened = app
			.world_mut()
			.spawn((Text::default(), Localized::<Text, _>::from(message)))
			.id();
		app.update();
		assert_eq!(app.world().get::<Text>(reopened).unwrap().0, "German");
	}
}

#[test]
fn fixed_and_following_texts_share_acquisition_and_keep_independent_updates() {
	for policy in [CachePolicy::Rendered, CachePolicy::None] {
		let reads = Arc::new(Mutex::new(Vec::new()));
		let observed = reads.clone();
		let mut app = App::new();
		app.add_plugins((
			MinimalPlugins,
			LocalizationPlugin::<TestCatalog>::from_loader(move |locale, _| {
				observed.lock().unwrap().push(locale);
				std::future::ready(Ok::<_, String>(locale.as_bytes().to_vec()))
			})
			.with_cache_policy(policy),
		));
		let message = Msg::<TestCatalog>::new(|scope| Ok(scope.0.clone()));
		let following = app
			.world_mut()
			.spawn((Text::default(), Localized::<Text, _>::from(message.clone())))
			.id();
		let fixed = app
			.world_mut()
			.spawn((
				Text::default(),
				Localized::<Text, _>::from(message.clone()).with_locale("es"),
			))
			.id();
		let custom = app
			.world_mut()
			.spawn((
				Caption::default(),
				Localized::<Caption, _>::from(message.clone()).with_locale("es"),
			))
			.id();
		pump(&mut app, |world| {
			world.get::<Text>(following).unwrap().0 == "ja"
				&& world.get::<Text>(fixed).unwrap().0 == "es"
				&& world.get::<Caption>(custom).unwrap().0 == "es"
		});
		assert_eq!(reads.lock().unwrap().len(), 2);
		app.world_mut()
			.resource_mut::<Localization<TestCatalog>>()
			.set_locale("es");
		pump(&mut app, |world| {
			world.get::<Text>(following).unwrap().0 == "es"
		});
		assert_eq!(reads.lock().unwrap().len(), 2);
		assert_eq!(app.world().get::<Caption>(custom).unwrap().0, "es");

		app.world_mut()
			.resource_mut::<Localization<TestCatalog>>()
			.set_locale("de");
		pump(&mut app, |world| {
			world.get::<Text>(following).unwrap().0 == "de"
		});
		assert_eq!(app.world().get::<Text>(fixed).unwrap().0, "es");
		assert_eq!(app.world().get::<Caption>(custom).unwrap().0, "es");
		app.world_mut().despawn(fixed);
		app.update();
		assert!(
			app.world()
				.resource::<Localization<TestCatalog>>()
				.for_locale("es")
				.catalog()
				.is_some()
		);
		app.world_mut().despawn(custom);
		app.update();
		assert!(
			app.world()
				.resource::<Localization<TestCatalog>>()
				.for_locale("es")
				.catalog()
				.is_none()
		);
	}
}

#[test]
fn replacing_only_the_selection_with_the_same_msg_invalidates_text_and_demand() {
	let mut app = App::new();
	app.add_plugins((
		MinimalPlugins,
		LocalizationPlugin::<TestCatalog>::from_loader(|locale, _| {
			std::future::ready(Ok::<_, String>(locale.as_bytes().to_vec()))
		}),
	));
	let message = Msg::<TestCatalog>::new(|scope| Ok(scope.0.clone()));
	let target = app
		.world_mut()
		.spawn((
			Text::default(),
			Localized::<Text, _>::from(message.clone()).with_locale("es"),
		))
		.id();
	pump(&mut app, |world| {
		world.get::<Text>(target).unwrap().0 == "es"
	});
	assert!(!app.world().contains_resource::<TestCatalog>());
	app.world_mut()
		.entity_mut(target)
		.insert(Localized::<Text, _>::from(message.clone()).with_locale("de"));
	pump(&mut app, |world| {
		world.get::<Text>(target).unwrap().0 == "de"
	});
	assert!(
		app.world()
			.resource::<Localization<TestCatalog>>()
			.for_locale("es")
			.catalog()
			.is_none()
	);
	app.world_mut()
		.entity_mut(target)
		.insert(Localized::<Text, _>::from(message));
	pump(&mut app, |world| {
		world.get::<Text>(target).unwrap().0 == "ja"
	});
	assert!(
		app.world()
			.resource::<Localization<TestCatalog>>()
			.for_locale("de")
			.catalog()
			.is_none()
	);
}

#[test]
fn fixed_native_text_does_not_format_on_idle_or_unrelated_active_switches() {
	for policy in [CachePolicy::Rendered, CachePolicy::None] {
		let calls = Arc::new(AtomicUsize::new(0));
		let observed = calls.clone();
		let mut app = App::new();
		app.add_plugins((
			MinimalPlugins,
			LocalizationPlugin::<TestCatalog>::from_loader(|locale, _| {
				std::future::ready(Ok::<_, String>(locale.as_bytes().to_vec()))
			})
			.with_cache_policy(policy),
		));
		let target = app
			.world_mut()
			.spawn((
				Text::default(),
				Localized::<Text, TestCatalog>::new(move |scope| {
					observed.fetch_add(1, Ordering::Relaxed);
					Ok(scope.0.clone())
				})
				.with_locale("es"),
			))
			.id();
		pump(&mut app, |world| {
			world.get::<Text>(target).unwrap().0 == "es"
		});
		let before = calls.load(Ordering::Relaxed);

		for _ in 0..6 {
			app.update();
		}

		assert_eq!(calls.load(Ordering::Relaxed), before);
		app.world_mut()
			.resource_mut::<Localization<TestCatalog>>()
			.set_locale("de");
		pump(&mut app, |world| {
			world.resource::<Localization<TestCatalog>>().locale() == "de"
		});
		assert_eq!(calls.load(Ordering::Relaxed), before);
		assert_eq!(app.world().get::<Text>(target).unwrap().0, "es");
	}
}

#[test]
fn manual_fixed_binding_waits_for_explicit_requests_and_uses_the_same_adapter() {
	let reads = Arc::new(AtomicUsize::new(0));
	let observed = reads.clone();
	let mut app = App::new();
	app.add_plugins((
		MinimalPlugins,
		LocalizationPlugin::<TestCatalog, Manual>::from_loader(move |locale, _| {
			observed.fetch_add(1, Ordering::Relaxed);
			std::future::ready(Ok::<_, String>(locale.as_bytes().to_vec()))
		}),
	));
	let target = app
		.world_mut()
		.spawn((
			Caption::default(),
			Localized::<Caption, TestCatalog>::new(|scope| Ok(scope.0.clone())).with_locale("es"),
		))
		.id();
	app.update();
	assert_eq!(reads.load(Ordering::Relaxed), 0);
	app.world_mut()
		.resource_mut::<Localization<TestCatalog, Manual>>()
		.for_locale_mut("es")
		.load::<TestCatalog>();
	pump(&mut app, |world| {
		world.get::<Caption>(target).unwrap().0 == "es"
	});
	assert!(!app.world().contains_resource::<TestCatalog>());
	app.world_mut()
		.resource_mut::<Localization<TestCatalog, Manual>>()
		.for_locale_mut("es")
		.unload::<TestCatalog>();
	app.update();
	assert!(app.world().get::<Caption>(target).unwrap().0.is_empty());
}

#[test]
fn full_retains_its_active_root_and_can_use_a_fixed_language_binding() {
	let mut app = App::new();
	app.add_plugins((
		MinimalPlugins,
		LocalizationPlugin::<TestCatalog, Full>::from_loader(|locale, _| {
			std::future::ready(Ok::<_, String>(locale.as_bytes().to_vec()))
		}),
	));
	let target = app
		.world_mut()
		.spawn((
			Text::default(),
			Localized::<Text, TestCatalog>::new(|scope| Ok(scope.0.clone())).with_locale("es"),
		))
		.id();
	pump(&mut app, |world| {
		world.get::<Text>(target).unwrap().0 == "es" && world.contains_resource::<TestCatalog>()
	});
	assert_eq!(app.world().resource::<TestCatalog>().0, "ja");
}

#[cfg(any(feature = "bevy-0-19", feature = "bevy-0-20"))]
#[test]
fn native_text_and_accessible_label_on_one_entity_use_independent_languages() {
	use crate::bevy::prelude::AccessibleLabel;
	let mut app = App::new();
	app.add_plugins((
		MinimalPlugins,
		LocalizationPlugin::<TestCatalog>::from_loader(|locale, _| {
			std::future::ready(Ok::<_, String>(locale.as_bytes().to_vec()))
		}),
	));
	let message = Msg::<TestCatalog>::new(|scope| Ok(scope.0.clone()));
	let entity = app
		.world_mut()
		.spawn((
			Text::default(),
			AccessibleLabel::default(),
			Localized::<Text, _>::from(message.clone()).with_locale("es"),
			Localized::<AccessibleLabel, _>::from(message).with_locale("de"),
		))
		.id();
	pump(&mut app, |world| {
		world.get::<Text>(entity).unwrap().0 == "es"
			&& world.get::<AccessibleLabel>(entity).unwrap().0 == "de"
	});
	assert!(!app.world().contains_resource::<TestCatalog>());
}

#[cfg(any(feature = "bevy-0-19", feature = "bevy-0-20"))]
#[test]
fn removing_one_target_binding_releases_only_its_language_owner() {
	use crate::bevy::prelude::AccessibleLabel;
	let mut app = App::new();
	app.add_plugins((
		MinimalPlugins,
		LocalizationPlugin::<TestCatalog>::from_loader(|locale, _| {
			std::future::ready(Ok::<_, String>(locale.as_bytes().to_vec()))
		}),
	));
	let message = Msg::<TestCatalog>::new(|scope| Ok(scope.0.clone()));
	let entity = app
		.world_mut()
		.spawn((
			Text::default(),
			AccessibleLabel::default(),
			Localized::<Text, _>::from(message.clone()).with_locale("es"),
			Localized::<AccessibleLabel, _>::from(message).with_locale("de"),
		))
		.id();
	pump(&mut app, |world| {
		world.get::<Text>(entity).unwrap().0 == "es"
			&& world.get::<AccessibleLabel>(entity).unwrap().0 == "de"
	});

	app.world_mut()
		.entity_mut(entity)
		.remove::<Localized<Text, TestCatalog>>();
	pump(&mut app, |world| {
		let localization = world.resource::<Localization<TestCatalog>>();
		localization.for_locale("es").catalog().is_none()
			&& localization.for_locale("de").catalog().is_some()
	});
	assert_eq!(app.world().get::<AccessibleLabel>(entity).unwrap().0, "de");

	app.world_mut()
		.entity_mut(entity)
		.remove::<Localized<AccessibleLabel, TestCatalog>>();
	pump(&mut app, |world| {
		world
			.resource::<Localization<TestCatalog>>()
			.for_locale("de")
			.catalog()
			.is_none()
	});
}

#[test]
fn new_fixed_consumer_uses_an_already_prepared_language_and_releases_its_snapshot() {
	let mut app = App::new();
	app.add_plugins((
		MinimalPlugins,
		LocalizationPlugin::<TestCatalog>::from_loader(|locale, _| {
			std::future::ready(Ok::<_, String>(locale.as_bytes().to_vec()))
		}),
	));
	let message = Msg::<TestCatalog>::new(|scope| Ok(scope.0.clone()));
	let following = app
		.world_mut()
		.spawn((Text::default(), Localized::<Text, _>::from(message.clone())))
		.id();
	pump(&mut app, |world| {
		world.get::<Text>(following).unwrap().0 == "ja"
	});
	app.world_mut()
		.resource_mut::<Localization<TestCatalog>>()
		.prepare_locale("es");
	pump(&mut app, |world| {
		world
			.resource::<Localization<TestCatalog>>()
			.preparation_status()
			== crate::PreparationStatus::Ready
	});
	let weak = {
		let state = app.world().resource::<Localization<TestCatalog>>();
		Arc::downgrade(
			&state.preparation.as_ref().unwrap().store.values
				[&std::any::TypeId::of::<TestCatalog>()]
				.value,
		)
	};
	let fixed = app
		.world_mut()
		.spawn((
			Text::default(),
			Localized::<Text, _>::from(message).with_locale("es"),
		))
		.id();
	app.update();
	assert_eq!(app.world().get::<Text>(fixed).unwrap().0, "es");
	app.world_mut().despawn(fixed);
	app.update();
	app.world_mut()
		.resource_mut::<Localization<TestCatalog>>()
		.cancel_preparation();
	assert!(weak.upgrade().is_none());
	assert_eq!(app.world().get::<Text>(following).unwrap().0, "ja");
}

#[test]
fn full_exposes_the_same_fixed_language_request_used_by_automatic_bindings() {
	let mut app = App::new();
	app.add_plugins((
		MinimalPlugins,
		LocalizationPlugin::<TestCatalog, Full>::from_loader(|locale, _| {
			std::future::ready(Ok::<_, String>(locale.as_bytes().to_vec()))
		}),
	));
	let token = app
		.world_mut()
		.resource_mut::<Localization<TestCatalog, Full>>()
		.for_locale_mut("es")
		.hold::<TestCatalog>();
	pump(&mut app, |world| {
		world.contains_resource::<TestCatalog>()
			&& world
				.resource::<Localization<TestCatalog, Full>>()
				.for_locale("es")
				.catalog()
				.is_some()
	});
	assert_eq!(app.world().resource::<TestCatalog>().0, "ja");
	drop(token);
	app.update();
	assert!(
		app.world()
			.resource::<Localization<TestCatalog, Full>>()
			.for_locale("es")
			.catalog()
			.is_none()
	);
	assert_eq!(app.world().resource::<TestCatalog>().0, "ja");
}

#[test]
fn the_last_owner_releases_its_backup_and_replacing_the_message_clears_stale_numbers() {
	use crate::{BindingFailure, BindingStatus, fluent_typed::L10nError};

	type Label = Localized<Text, TestCatalog>;

	for policy in [CachePolicy::None, CachePolicy::Rendered] {
		let mut app = App::new();
		let loads = Arc::new(AtomicUsize::new(0));
		let reads = loads.clone();
		let plugin = LocalizationPlugin::<TestCatalog>::from_loader(move |locale, _| {
			reads.fetch_add(1, Ordering::Relaxed);
			std::future::ready(Ok::<_, String>(locale.as_bytes().to_vec()))
		})
		.with_cache_policy(policy);
		app.add_plugins((MinimalPlugins, plugin));

		let label = |value: u32| {
			Label::new(move |m| {
				if m.0 == "es" {
					return Ok(value.to_string());
				}
				Err(L10nError::MessageNotFound { id: "ammo".into() }.into())
			})
			.with_fallback_locale("es")
			.with_placeholder("—")
		};
		let first = app.world_mut().spawn((Text::default(), label(10))).id();
		let second = app.world_mut().spawn((Text::default(), label(10))).id();
		pump(&mut app, |world| {
			world.get::<Text>(first).unwrap().0 == "10"
				&& world.get::<Text>(second).unwrap().0 == "10"
		});
		assert_eq!(loads.load(Ordering::Relaxed), 2);

		app.world_mut()
			.entity_mut(first)
			.insert(label(0).without_fallback_locale());
		app.update();
		assert_eq!(app.world().get::<Text>(first).unwrap().0, "—");
		let BindingStatus::Failed { failures } = app.world().get::<Label>(first).unwrap().status()
		else {
			panic!("disabled fallback must not reuse an earlier number")
		};
		assert!(matches!(
			failures,
			[BindingFailure::Message { locale: "ja", .. }]
		));
		assert_eq!(app.world().get::<Text>(second).unwrap().0, "10");

		app.world_mut().entity_mut(first).insert(label(0));
		app.update();
		assert_eq!(app.world().get::<Text>(first).unwrap().0, "0");
		app.world_mut().despawn(second);
		app.update();
		assert_eq!(loads.load(Ordering::Relaxed), 2);
		app.world_mut()
			.entity_mut(first)
			.insert(label(0).with_default_fallback());
		app.update();
		assert_eq!(app.world().get::<Text>(first).unwrap().0, "—");
		pump(&mut app, |world| {
			world
				.resource::<Localization<TestCatalog>>()
				.for_locale("es")
				.status::<TestCatalog>()
				== crate::ModuleStatus::Unloaded
		});
		assert_eq!(loads.load(Ordering::Relaxed), 2);
	}
}
