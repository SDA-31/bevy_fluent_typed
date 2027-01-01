use crate::{
	texts::{Items, Locale, Translations},
	widgets::{inventory_row, item_label},
};
use bevy_fluent_typed::bevy::prelude::*;
use bevy_fluent_typed::{Localization, ModuleStatus, Msg, View};

#[derive(Resource)]
pub(super) struct Inventory {
	name: Msg<Items>,
	label: Entity,
	row: Entity,
	stage: Stage,
}

enum Stage {
	Open,
	Closed,
	Hidden(String),
	Removed,
}

const POSITION: Transform = Transform::from_xyz(3.0, 5.0, 7.0);
const COLOR: Color = Color::srgb(0.8, 0.3, 0.2);

pub(super) fn open(mut commands: Commands, mut language: ResMut<Localization<Translations>>) {
	let name = Msg::<Items>::new(|items| items.msg_health_potion());
	let label = commands.spawn(item_label(name.clone(), POSITION)).id();
	let row = commands.spawn(inventory_row(name.clone(), COLOR)).id();

	commands.insert_resource(Inventory {
		name,
		label,
		row,
		stage: Stage::Open,
	});
	language.set_locale(Locale::En);
}

// Only the world label and row own requests. Inspecting View status retains neither.
pub(super) fn update(
	mut commands: Commands,
	mut inventory: ResMut<Inventory>,
	mut language: ResMut<Localization<Translations>>,
	labels: Query<(&Text2d, &Transform)>,
	rows: Query<(&Text, &TextColor)>,
) {
	if language.prepared_locale().is_some() {
		return;
	}

	let status = language.status::<View<Items>>();

	if status != ModuleStatus::Ready {
		if matches!(inventory.stage, Stage::Removed) && status == ModuleStatus::Unloaded {
			commands.write_message(AppExit::Success);
		}

		return;
	}

	match &inventory.stage {
		Stage::Open => {
			let (caption, position) = labels.get(inventory.label).unwrap();
			let (title, color) = rows.get(inventory.row).unwrap();
			assert!(!caption.0.is_empty());
			assert_eq!(caption.0, title.0);
			assert_eq!(position, &POSITION);
			assert_eq!(color.0, COLOR);
			println!("item/{}: {} | {}", language.locale(), caption.0, title.0);

			match language.locale() {
				Locale::Custom(_) => unreachable!("this example cycles through bundled languages"),
				Locale::En => language.set_locale(Locale::Ru),
				Locale::Ru => {
					commands.entity(inventory.row).despawn();
					inventory.stage = Stage::Closed;
					language.set_locale(Locale::Es);
				}
				Locale::Es => {
					commands.entity(inventory.row).insert(Visibility::Hidden);
					commands.entity(inventory.label).despawn();
					inventory.stage = Stage::Hidden(title.0.clone());
					language.set_locale(Locale::En);
				}
			}
		}
		Stage::Closed => {
			let row = commands
				.spawn(inventory_row(inventory.name.clone(), COLOR))
				.id();
			assert_ne!(row, inventory.row);
			inventory.row = row;
			inventory.stage = Stage::Open;
		}
		Stage::Hidden(previous) => {
			let (text, _) = rows.get(inventory.row).unwrap();

			assert!(!text.0.is_empty());
			assert_ne!(&text.0, previous);
			commands.entity(inventory.row).despawn();
			inventory.stage = Stage::Removed;
		}
		Stage::Removed => {}
	}
}
