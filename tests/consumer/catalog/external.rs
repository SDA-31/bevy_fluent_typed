//! Exercise independent language packs with controlled completion order.
use localization_runtime::{Localization, LocalizationPlugin, Manual, bevy::prelude::*};
use std::{
	future::poll_fn,
	sync::{Arc, Mutex},
	task::{Poll, Waker},
	time::{Duration, Instant},
};

#[allow(dead_code, clippy::derivable_impls, clippy::too_many_arguments)]
mod texts {
	use localization_runtime as __fluent_runtime;

	include!(concat!(env!("OUT_DIR"), "/external/bevy_catalog.rs"));
}

use texts::{Locale, Menu, Translations};

#[derive(Debug, PartialEq, Eq)]
struct Read {
	locale: Locale,
	path: &'static str,
	generation: usize,
	frame: usize,
}

#[derive(Default)]
struct Reply {
	bytes: Option<Result<Vec<u8>, String>>,
	waker: Option<Waker>,
}

#[derive(Default)]
struct History {
	frame: usize,
	generation: usize,
	reads: Vec<Read>,
	replies: Vec<Reply>,
}

#[derive(Clone, Default)]
struct Loader(Arc<Mutex<History>>);

impl Loader {
	async fn read(self, locale: Locale, path: &'static str) -> Result<Vec<u8>, String> {
		let index = {
			let mut history = self.0.lock().unwrap();
			let History {
				frame, generation, ..
			} = *history;
			let index = history.reads.len();
			history.reads.push(Read {
				locale,
				path,
				generation,
				frame,
			});
			history.replies.push(Reply::default());
			index
		};

		poll_fn(|cx| {
			let mut history = self.0.lock().unwrap();
			let reply = &mut history.replies[index];

			let Some(result) = reply.bytes.take() else {
				reply.waker = Some(cx.waker().clone());
				return Poll::Pending;
			};

			Poll::Ready(result)
		})
		.await
	}

	fn complete(&self, index: usize, result: Result<&str, &str>) {
		let wake = {
			let mut history = self.0.lock().unwrap();
			let reply = &mut history.replies[index];
			assert!(reply.bytes.is_none());
			reply.bytes = Some(
				result
					.map(|text| text.as_bytes().to_vec())
					.map_err(str::to_owned),
			);
			reply.waker.take()
		};

		if let Some(waker) = wake {
			waker.wake();
		}
	}

	fn until(&self, app: &mut App, ready: impl Fn(&World, &[Read]) -> bool) {
		let timeout = Instant::now() + Duration::from_secs(15);

		loop {
			self.0.lock().unwrap().frame += 1;
			app.update();

			if ready(app.world(), &self.0.lock().unwrap().reads) {
				return;
			}

			assert!(
				Instant::now() < timeout,
				"timed out waiting for catalog state"
			);
			std::thread::yield_now();
		}
	}
}

#[test]
fn external_catalog_waits_for_its_own_request() {
	assert_eq!(Locale::iter().as_slice(), &[Locale::En, Locale::Es]);
	assert_eq!(Locale::default(), Locale::Es);
	let loader = Loader::default();
	let source = loader.clone();
	let mut app = App::new();

	app.add_plugins((
		MinimalPlugins,
		LocalizationPlugin::<Translations, Manual>::from_loader(move |locale, path| {
			source.clone().read(locale, path)
		}),
	));
	app.finish();
	app.cleanup();
	app.world_mut()
		.resource_mut::<Localization<Translations, Manual>>()
		.load::<Menu>();
	loader.until(&mut app, |_, reads| !reads.is_empty());
	assert!(!app.world().contains_resource::<Menu>());

	loader.complete(0, Ok(include_str!("../external/es/menu.ftl")));
	loader.until(&mut app, |world, _| world.contains_resource::<Menu>());
	assert_eq!(app.world().resource::<Menu>().msg_play(), "Jugar");

	let history = loader.0.lock().unwrap();
	assert_eq!(history.reads.len(), 1);
	let read = &history.reads[0];
	assert_eq!((read.locale, read.path), (Locale::Es, Menu::PATH));
	assert_eq!(read.generation, 0);
	assert!((1..history.frame).contains(&read.frame));
}
