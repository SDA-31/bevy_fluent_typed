//! Native bindings shared by every supported Bevy backend.
use crate::{EMBEDDED, Locale, Translations, texts::Catalog};
use localization_runtime::bevy::prelude::{
	App, AssetPlugin, Color, MinimalPlugins, Text, Text2d, TextColor, Transform, Visibility, World,
};
use localization_runtime::{
	CachePolicy, Localization, LocalizationPlugin, Localized, ModuleStatus, Msg, View,
};
use std::time::{Duration, Instant};

#[test]
fn a_group_without_its_own_parser_cannot_filter_a_fallback_loader() {
	let source = |_, _| async { Ok::<_, String>(Vec::<u8>::new()) };
	let result = LocalizationPlugin::<Translations>::from_loader(source)
		.with_fallback_loader_for::<crate::texts::Presentation>(source);

	assert!(matches!(
		result,
		Err(localization_runtime::LoaderRegistrationError::NoParser { .. })
	));
}

#[test]
fn one_message_follows_language_changes_in_world_and_reopened_ui() {
	for policy in [CachePolicy::Rendered, CachePolicy::None] {
		let mut app = App::new();
		app.add_plugins((
			MinimalPlugins,
			AssetPlugin::default(),
			LocalizationPlugin::<Translations>::new(EMBEDDED).with_cache_policy(policy),
		));
		app.finish();
		app.cleanup();

		let message = Msg::<Catalog>::new(|catalog| catalog.msg_title());
		let position = Transform::from_xyz(3.0, 5.0, 7.0);
		let color = Color::srgb(0.2, 0.4, 0.6);
		let caption = app
			.world_mut()
			.spawn((
				Text2d::default(),
				position,
				Localized::<Text2d, _>::from(message.clone()),
			))
			.id();
		let row = app
			.world_mut()
			.spawn((
				Text::default(),
				TextColor(color),
				Localized::<Text, _>::from(message.clone()),
			))
			.id();

		for (locale, title) in [
			(Locale::En, "Product catalog"),
			(Locale::Ru, "Каталог товаров"),
		] {
			set_locale(&mut app, locale);
			wait(&mut app, |world| {
				world.get::<Text2d>(caption).unwrap().0 == title
					&& world.get::<Text>(row).unwrap().0 == title
			});
			assert_eq!(app.world().get::<Transform>(caption), Some(&position));
			assert_eq!(app.world().get::<TextColor>(row).unwrap().0, color);
		}

		app.world_mut().despawn(row);
		set_locale(&mut app, Locale::Es);
		wait(&mut app, |world| {
			world.get::<Text2d>(caption).unwrap().0 == "Catálogo de productos"
		});
		assert_eq!(app.world().get::<Transform>(caption), Some(&position));

		let reopened = app
			.world_mut()
			.spawn((Text::default(), Localized::<Text, _>::from(message.clone())))
			.id();
		assert_ne!(row, reopened);
		wait(&mut app, |world| {
			world.get::<Text>(reopened).unwrap().0 == "Catálogo de productos"
		});

		// The hidden row is now the sole consumer. The saved Msg alone owns no scope.
		app.world_mut()
			.entity_mut(reopened)
			.insert(Visibility::Hidden);
		app.world_mut().despawn(caption);
		set_locale(&mut app, Locale::En);
		wait(&mut app, |world| {
			world.get::<Text>(reopened).unwrap().0 == "Product catalog"
		});
		assert_eq!(binding_status(app.world()), ModuleStatus::Ready);
		assert!(!app.world().contains_resource::<Catalog>());
		app.world_mut().despawn(reopened);
		wait(&mut app, |world| {
			binding_status(world) == ModuleStatus::Unloaded
		});
	}
}

fn binding_status(world: &World) -> ModuleStatus {
	world
		.resource::<Localization<Translations>>()
		.status::<View<Catalog>>()
}

fn set_locale(app: &mut App, locale: Locale) {
	app.world_mut()
		.resource_mut::<Localization<Translations>>()
		.set_locale(locale);
}

fn wait(app: &mut App, ready: impl Fn(&World) -> bool) {
	let deadline = Instant::now() + Duration::from_secs(10);

	loop {
		app.update();

		if ready(app.world()) {
			return;
		}

		assert!(Instant::now() < deadline, "catalog binding timed out");
		std::thread::sleep(Duration::from_millis(1));
	}
}
