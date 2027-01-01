use super::{Hud, app};
use bevy_fluent_typed::{Localized, bevy::prelude::*};
use std::time::{Duration, Instant};

const LOAD_TIMEOUT: Duration = Duration::from_secs(15);

#[test]
fn the_bound_entity_displays_the_title_before_exit() {
	let mut app = app();
	app.finish();
	app.cleanup();

	let deadline = Instant::now() + LOAD_TIMEOUT;

	loop {
		app.update();

		if let Some(exit) = app.should_exit() {
			assert_eq!(exit, AppExit::Success);
			break;
		}

		assert!(Instant::now() < deadline, "HUD did not load");
		std::thread::yield_now();
	}

	let world = app.world_mut();
	let title = world
		.query_filtered::<&Text, With<Localized<Text, Hud>>>()
		.single(world)
		.expect("one bound title");
	assert_eq!(title.0, "Ready");
}
