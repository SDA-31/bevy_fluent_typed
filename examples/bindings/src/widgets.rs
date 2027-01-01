pub(crate) mod targets;

use crate::texts::{Items, Locale, ui::Greeting};
use bevy_fluent_typed::bevy::{
	prelude::{
		AccessibleLabel, Bundle, ChildOf, Color, Commands, Entity, Node, Resource, Text, Text2d,
		TextColor, TextSpan, Transform,
	},
	ui_widgets::Button,
};
use bevy_fluent_typed::{Localized, Msg, View};
use targets::{Badge, Caption, CaptionMirror, Title};

#[derive(Resource)]
pub(crate) struct Widgets {
	pub menu: [Entity; 3],
	pub ui: Entity,
	pub world: Entity,
	pub span: Entity,
	pub button: Entity,
	pub button_text: Entity,
	pub caption: Entity,
	pub badge: Entity,
	pub title: Entity,
}

pub(crate) fn spawn_widgets(mut commands: Commands) {
	let message = pilot("Ada");

	// Explicit Text preserves the application's style and other components.
	let ui = commands
		.spawn((
			Text::default(),
			TextColor(Color::srgb(0.2, 0.8, 0.9)),
			Localized::<Text, Greeting>::from(message.clone()),
		))
		.id();

	let world = commands
		.spawn((
			Text2d::default(),
			Localized::<Text2d, Greeting>::from(message.clone()),
		))
		.id();
	let span = commands
		.spawn((
			ChildOf(world),
			TextSpan::default(),
			Localized::<TextSpan, Greeting>::from(message.clone()),
		))
		.id();

	// Button behavior and layout stay in Bevy. Name and visible caption are explicit.
	let button_text = commands
		.spawn((
			Text::default(),
			Localized::<Text, Greeting>::from(message.clone()),
		))
		.id();
	let button = commands
		.spawn((
			Button,
			Node::default(),
			AccessibleLabel::default(),
			Localized::<AccessibleLabel, Greeting>::from(message.clone()),
		))
		.add_child(button_text)
		.id();

	// Custom components use the same companion binding as native text.
	let caption = commands
		.spawn((
			Caption::default(),
			CaptionMirror::default(),
			Localized::<Caption, _>::from(message.clone()),
		))
		.id();

	// A single-field component implements the public target trait directly.
	let badge = commands
		.spawn((
			Badge::default(),
			Localized::<Badge, _>::from(message.clone()),
		))
		.id();

	// An apply-only component needs no Default implementation or registration.
	let title = commands
		.spawn((
			Title {
				text: String::new(),
			},
			Localized::<Title, Greeting>::new(|greeting| greeting.msg_title()),
		))
		.id();

	let menu = language_menu(&mut commands);
	commands.insert_resource(Widgets {
		menu,
		ui,
		world,
		span,
		button,
		button_text,
		caption,
		badge,
		title,
	});
}

pub(crate) fn pilot(name: &str) -> Msg<Greeting> {
	let name = name.to_owned();

	Msg::new(move |greeting: &View<'_, Greeting>| greeting.msg_detail(&name))
}

pub(crate) fn item_label(name: Msg<Items>, position: Transform) -> impl Bundle {
	(
		Text2d::default(),
		position,
		Localized::<Text2d, _>::from(name),
	)
}

pub(crate) fn inventory_row(name: Msg<Items>, color: Color) -> impl Bundle {
	(
		Text::default(),
		TextColor(color),
		Localized::<Text, _>::from(name),
	)
}

fn language_menu(commands: &mut Commands) -> [Entity; 3] {
	let name = Msg::<Greeting>::new(|greeting| greeting.msg_language_name());

	[Locale::En, Locale::Es, Locale::Ru].map(|locale| {
		commands
			.spawn((
				Text::default(),
				Localized::<Text, _>::from(name.clone()).with_locale(locale),
			))
			.id()
	})
}
