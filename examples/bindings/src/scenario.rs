//! Advance the demo after the binding systems have refreshed the text.
mod inventory;

use crate::{
	texts::{Locale, Translations, ui::Greeting},
	widgets::{
		Widgets, pilot,
		targets::{Badge, Caption, CaptionMirror, CaptionPaused, Title},
	},
};
use bevy_fluent_typed::bevy::{
	a11y::AccessibilityNode, ecs::schedule::common_conditions::resource_exists, prelude::*,
};
use bevy_fluent_typed::{
	CachePolicy, CatalogUpdate, CatalogUpdateReader, Localization, Localized, ModuleStatus, View,
};
use std::time::Duration;

pub(super) fn cache_policy() -> Result<CachePolicy, String> {
	let arguments: Vec<_> = std::env::args().skip(1).collect();

	match arguments.as_slice() {
		[] => Ok(CachePolicy::Rendered),
		[argument] if argument == "--no-cache" => Ok(CachePolicy::None),
		_ => Err("usage: localization-bindings-example [--no-cache]".into()),
	}
}

pub(super) fn demo(app: &mut App) {
	app.add_systems(Update, report_failure)
		.add_systems(Last, show_widgets.run_if(resource_exists::<Widgets>))
		.add_systems(
			Last,
			inventory::update.run_if(resource_exists::<inventory::Inventory>),
		);
}

#[derive(Default)]
enum Step {
	#[default]
	Languages,
	Updated(String),
	Paused(String),
	Resumed,
	TitleOnly,
	Unloading,
}

// Read the world without retaining the catalog after the last binding is gone.
fn show_widgets(world: &World, mut commands: Commands, mut step: Local<Step>) {
	let language = world.resource::<Localization<Translations>>();

	if language.prepared_locale().is_some() {
		return;
	}

	let widgets = world.resource::<Widgets>();
	let caption = widgets.caption;

	match &*step {
		Step::Languages => {
			if language.status::<View<Greeting>>() != ModuleStatus::Ready {
				return;
			}

			let names = widgets
				.menu
				.map(|id| world.get::<Text>(id).unwrap().0.as_str());

			if names.iter().any(|name| name.is_empty()) {
				return;
			}

			verify_native_targets(world);
			print!("{}: ", language.locale());
			report(world);
			println!("languages: {}", names.join(" | "));

			match language.locale() {
				Locale::Custom(_) => unreachable!("this example cycles through bundled languages"),
				Locale::En => select(&mut commands, Locale::Es),
				Locale::Es => select(&mut commands, Locale::Ru),
				Locale::Ru => {
					for option in widgets.menu {
						commands.entity(option).despawn();
					}

					let message = pilot("Grace");
					commands
						.entity(caption)
						.insert(Localized::<Caption, _>::from(message.clone()));
					commands
						.entity(widgets.badge)
						.insert(Localized::<Badge, _>::from(message));
					*step = Step::Updated(world.get::<Text>(widgets.ui).unwrap().0.clone());
				}
			}
		}
		Step::Updated(original) => {
			assert_eq!(&world.get::<Text>(widgets.ui).unwrap().0, original);
			print!("updated: ");
			report(world);

			// The filter pauses writes until the marker is removed.
			let saved = world.get::<Caption>(caption).unwrap().text.clone();
			commands
				.entity(caption)
				.insert((CaptionPaused, Localized::<Caption, _>::from(pilot("Lin"))));
			*step = Step::Paused(saved);
		}
		Step::Paused(saved) => {
			assert_eq!(&world.get::<Caption>(caption).unwrap().text, saved);
			commands.entity(caption).remove::<CaptionPaused>();
			*step = Step::Resumed;
		}
		Step::Resumed => {
			let resumed = &world.get::<Caption>(caption).unwrap().text;

			assert!(resumed.contains("Lin"));
			assert_eq!(resumed, &world.get::<CaptionMirror>(caption).unwrap().0);

			for entity in [widgets.ui, widgets.world, widgets.button, widgets.badge] {
				commands.entity(entity).despawn();
			}

			commands
				.entity(caption)
				.remove::<Localized<Caption, Greeting>>();
			*step = Step::TitleOnly;
		}
		Step::TitleOnly => {
			assert!(world.get::<Caption>(caption).is_some());
			println!(
				"remaining: {}",
				world.get::<Title>(widgets.title).unwrap().text
			);
			commands.entity(widgets.title).despawn();
			*step = Step::Unloading;
		}
		Step::Unloading if language.status::<View<Greeting>>() == ModuleStatus::Unloaded => {
			println!("unloaded");
			commands.remove_resource::<Widgets>();
			commands.run_system_cached(inventory::open);
		}
		Step::Unloading => {}
	}
}

fn select(commands: &mut Commands, locale: Locale) {
	commands.queue(move |world: &mut World| {
		world
			.resource_mut::<Localization<Translations>>()
			.set_locale(locale);
	});
}

fn verify_native_targets(world: &World) {
	let widgets = world.resource::<Widgets>();
	let expected = world.get::<Text>(widgets.ui).unwrap().0.as_str();

	assert!(expected.contains("Ada"));
	assert_eq!(world.get::<Text2d>(widgets.world).unwrap().0, expected);
	assert_eq!(world.get::<TextSpan>(widgets.span).unwrap().0, expected);
	assert_eq!(world.get::<Text>(widgets.button_text).unwrap().0, expected);
	assert_eq!(world.get::<Badge>(widgets.badge).unwrap().text, expected);
	assert_eq!(
		world.get::<AccessibleLabel>(widgets.button).unwrap().0,
		expected
	);
	assert_eq!(
		world
			.get::<AccessibilityNode>(widgets.button)
			.unwrap()
			.label(),
		Some(expected)
	);
	assert_eq!(
		world.get::<TextColor>(widgets.ui).unwrap().0,
		Color::srgb(0.2, 0.8, 0.9)
	);
	assert!(world.get::<AccessibleLabel>(widgets.ui).is_none());
	assert!(world.get::<Text>(widgets.world).is_none());
	assert!(world.get::<Text>(widgets.span).is_none());
	assert!(world.get::<Text2d>(widgets.span).is_none());
	assert_eq!(
		world.get::<Caption>(widgets.caption).unwrap().text,
		expected
	);
	assert_eq!(
		world.get::<CaptionMirror>(widgets.caption).unwrap().0,
		expected
	);
}

fn report(world: &World) {
	let widgets = world.resource::<Widgets>();
	let caption = world.get::<Caption>(widgets.caption).unwrap();
	let title = world.get::<Title>(widgets.title).unwrap();
	let badge = world.get::<Badge>(widgets.badge).unwrap();
	println!("{} | {} | {}", caption.text, title.text, badge.text);
}

fn report_failure(
	mut updates: CatalogUpdateReader<Translations>,
	time: Res<Time<Real>>,
	mut exit: MessageWriter<AppExit>,
) {
	for update in updates.read() {
		if let CatalogUpdate::Rejected { path, error, .. } = update {
			eprintln!("{path}: {error}");
			exit.write(AppExit::error());
			return;
		}
	}

	if time.elapsed() >= Duration::from_secs(10) {
		eprintln!("Timed out waiting for translations");
		exit.write(AppExit::error());
	}
}
