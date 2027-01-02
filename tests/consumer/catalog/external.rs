//! Exercise independent language packs with controlled completion order.
use localization_runtime::{
	BindingFailure, BindingStatus, CatalogUpdate, CatalogUpdateReader, FluentCatalog, FormatError,
	LoaderFailure, Localization, LocalizationPlugin, LocalizationProgress,
	LocalizationProgressPlugin, Localized, Manual, ModuleFailureStage, ModuleStatus,
	ReloadCatalogs, UpdateTarget, View,
	bevy::{ecs as bevy_ecs, prelude::*},
	binding_summary, partial,
};
use std::{
	future::poll_fn,
	sync::{Arc, Mutex},
	task::{Poll, Waker},
	time::{Duration, Instant},
};

#[allow(dead_code, clippy::derivable_impls, clippy::too_many_arguments)]
mod texts {
	use super::instrumented as __fluent_runtime;

	include!(concat!(env!("OUT_DIR"), "/external/bevy_catalog.rs"));
}

use texts::{Locale, Menu, Translations};

// Count contract checks independently of I/O. Only the test with this private
// source comment contributes, even while the other consumer tests run in parallel.
mod instrumented {
	pub use localization_runtime::*;

	pub mod __fluent_codegen {
		pub use localization_runtime::__fluent_codegen::*;
		use std::sync::atomic::{AtomicUsize, Ordering};

		pub static VALIDATIONS: AtomicUsize = AtomicUsize::new(0);

		pub fn __accept_module(
			path: &'static str,
			bytes: &[u8],
			expected: &[(&str, &[&str])],
			messages: &'static [MessageInfo],
			contracts: &[fluent_typed::MessageContract],
		) -> Result<PartialReport, ModuleLoadError> {
			if bytes.starts_with(b"# count-checks\n") {
				VALIDATIONS.fetch_add(1, Ordering::Relaxed);
			}

			localization_runtime::__fluent_codegen::__accept_module(
				path, bytes, expected, messages, contracts,
			)
		}

		pub fn __validate_module(
			bytes: &[u8],
			expected: &[(&str, &[&str])],
			messages: &'static [MessageInfo],
			contracts: &[fluent_typed::MessageContract],
		) -> Result<(), ModuleLoadError> {
			if bytes.starts_with(b"# count-checks\n") {
				VALIDATIONS.fetch_add(1, Ordering::Relaxed);
			}

			localization_runtime::__fluent_codegen::__validate_module(
				bytes, expected, messages, contracts,
			)
		}
	}
}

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

	#[track_caller]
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
	assert_eq!(Locale::SOURCE, Locale::En);
	assert_eq!(Translations::default_locale(), Locale::default());
	assert_eq!(Translations::source_locale(), Locale::SOURCE);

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

#[test]
fn external_language_is_selected_on_demand_without_registration() {
	use localization_runtime::ByteSourceError;

	let locale = "es-ar".parse::<Locale>().unwrap();
	let bytes = include_bytes!("../external/es/menu.ftl").as_slice();
	let input = (locale, Menu::PATH, bytes);
	type Plugin = LocalizationPlugin<Translations, Manual>;
	type State = Localization<Translations, Manual>;

	assert!(matches!(
		Plugin::from_bytes([input, ("ES-AR".parse().unwrap(), Menu::PATH, bytes)]),
		Err(ByteSourceError::DuplicateModule { .. })
	));

	let mut app = App::new();
	app.add_plugins((MinimalPlugins, Plugin::from_bytes([input]).unwrap()));
	app.finish();
	app.cleanup();
	app.update();

	let state = app.world().resource::<State>();
	let preview = state.for_locale(locale);
	assert_eq!(preview.locale(), locale);
	assert_eq!(preview.status::<Menu>(), ModuleStatus::Unloaded);
	assert_eq!(preview.progress::<Translations>().unloaded, 5);
	assert_eq!(preview.menu().unwrap_err().locale, "es-AR");
	assert!(preview.catalog().is_none());

	let mut state = app.world_mut().resource_mut::<State>();
	state.for_locale_mut(locale).load::<Menu>();
	let clock = Loader::default();
	clock.until(&mut app, |world, _| {
		world.resource::<State>().for_locale(locale).menu().is_ok()
	});
	assert!(!app.world().contains_resource::<Menu>());

	let mut state = app.world_mut().resource_mut::<State>();
	state.set_locale(locale);
	state.load::<Menu>();
	clock.until(&mut app, |world, _| world.contains_resource::<Menu>());
	assert_eq!(app.world().resource::<Menu>().locale(), locale);
	assert_eq!(Locale::iter().count(), 2);
	assert_eq!(State::new(locale).locale(), locale);
}

#[test]
fn a_pinned_external_label_survives_a_language_switch() {
	let locale = "es-AR".parse().unwrap();
	let loader = Loader::default();
	let source = loader.clone();
	let mut app = App::new();
	app.add_plugins((
		MinimalPlugins,
		LocalizationPlugin::<Translations>::from_loader(move |locale, path| {
			source.clone().read(locale, path)
		}),
	));
	let entity = app
		.world_mut()
		.spawn((
			Text::default(),
			Localized::<Text, Menu>::new(|menu| menu.msg_play()).with_locale(locale),
		))
		.id();
	app.finish();
	app.cleanup();

	loader.until(&mut app, |_, reads| !reads.is_empty());
	loader.complete(0, Ok("play = Empezar\nsettings = Ajustes\n"));
	loader.until(&mut app, |world, _| {
		world.get::<Text>(entity).unwrap().0 == "Empezar"
	});
	app.world_mut()
		.resource_mut::<Localization<Translations>>()
		.set_locale(Locale::En);
	loader.until(&mut app, |world, _| {
		world.resource::<Localization<Translations>>().locale() == Locale::En
	});
	assert_eq!(app.world().get::<Text>(entity).unwrap().0, "Empezar");
	assert_eq!(loader.0.lock().unwrap().reads.len(), 1);
}

type State = Localization<Translations>;
type Button = Localized<Text, Menu>;
const OLD_MENU: &str = "play = Empezar\n";
const NEW_MENU: &str = "play = Empezar\nsettings = Ajustes\n";
const SPANISH: &str = include_str!("../external/es/menu.ftl");

#[derive(Resource, Default)]
struct Publications(Vec<(UpdateTarget, Arc<[LoaderFailure]>)>);

fn capture(mut events: CatalogUpdateReader<Translations>, mut publications: ResMut<Publications>) {
	for event in events.read() {
		if let CatalogUpdate::Loaded {
			path,
			target,
			failures,
			..
		} = event
			&& path == Menu::PATH
		{
			assert!(event.affects::<Menu>() || event.affects::<View<Menu>>());
			assert!(!event.affects::<texts::Ui>());
			assert!(!event.affects::<View<texts::Ui>>());
			assert_eq!(
				event.affects::<Translations>(),
				*target != UpdateTarget::View
			);
			assert_eq!(
				event.affects::<View<Translations>>(),
				*target != UpdateTarget::Module
			);
			publications.0.push((*target, failures.clone()));
		}
	}
}

fn controlled_menu(locale: Locale, next_source: bool) -> (App, Loader) {
	let loader = Loader::default();
	let source = loader.clone();
	let mut plugin =
		LocalizationPlugin::<Translations>::from_loader(partial(move |locale, path| {
			source.clone().read(locale, path)
		}));

	if next_source {
		let second = loader.clone();
		plugin = plugin
			.with_fallback_loader_for::<Menu>(move |locale, path| second.clone().read(locale, path))
			.unwrap();
	}

	let mut app = App::new();
	app.insert_resource(State::new(locale))
		.add_plugins((
			MinimalPlugins,
			plugin,
			LocalizationProgressPlugin::<Translations>::new(),
		))
		.init_resource::<Publications>()
		// Both PreUpdate and PostUpdate can publish before the frame ends.
		.add_systems(Last, capture);
	app.finish();
	app.cleanup();
	(app, loader)
}

fn reload(app: &mut App) {
	app.world_mut()
		.write_message(ReloadCatalogs::<Translations>::default());
}

fn text(world: &World, entity: Entity) -> &str {
	&world.get::<Text>(entity).unwrap().0
}

#[test]
fn an_installed_menu_recovers_from_an_old_pack_even_when_the_fallback_text_is_identical() {
	let locale = "es-AR".parse().unwrap();
	let (mut app, loader) = controlled_menu(locale, false);
	let play = app
		.world_mut()
		.spawn((
			Text::default(),
			Button::new(|menu| menu.msg_play()).with_fallback_locale(Locale::Es),
		))
		.id();
	let settings = app
		.world_mut()
		.spawn((
			Text::default(),
			Button::new(|menu| menu.msg_settings())
				.with_fallback_locale(Locale::Es)
				.with_placeholder("—"),
		))
		.id();

	loader.until(&mut app, |_, reads| !reads.is_empty());
	assert_eq!(loader.0.lock().unwrap().reads[0].locale, locale);
	loader.complete(0, Ok(OLD_MENU));
	loader.until(&mut app, |world, reads| {
		reads.len() >= 2 && text(world, play) == "Empezar"
	});
	assert_eq!(loader.0.lock().unwrap().reads[1].locale, Locale::Es);
	assert_eq!(text(app.world(), settings), "—");
	assert_eq!(
		app.world().get::<Button>(settings).unwrap().status(),
		BindingStatus::Waiting
	);

	loader.complete(1, Ok(SPANISH));
	loader.until(&mut app, |world, _| text(world, settings) == "Ajustes");
	let world = app.world();
	let state = world.resource::<State>();
	assert_eq!(state.locale(), locale);
	assert_eq!(state.status::<Menu>(), ModuleStatus::Unloaded);
	assert_eq!(state.status::<View<Menu>>(), ModuleStatus::Ready);
	assert!(state.diagnostics::<View<Menu>>()[0].usable);
	assert!(state.for_locale(Locale::Es).diagnostics::<View<Menu>>()[0].usable);
	let summary =
		binding_summary([play, settings].map(|id| (id, world.get::<Button>(id).unwrap())));
	assert_eq!(summary.groups.len(), 1);
	let group = &summary.groups[0];
	assert_eq!(group.entities, [settings]);
	assert_eq!(group.requested_locale, locale);
	let BindingStatus::Ready {
		locale: Locale::Es,
		fallback_cause:
			Some(BindingFailure::Message {
				locale: failed,
				error: FormatError::Excluded(request),
			}),
	} = group.status
	else {
		panic!("{group:?}")
	};
	assert_eq!(*failed, locale);
	assert_eq!((request.path, request.key), (Menu::PATH, "settings"));
	assert!(request.issues().any(|issue| issue.key == "settings"));

	reload(&mut app);
	loader.until(&mut app, |_, reads| {
		reads[2..].iter().any(|read| read.locale == locale)
	});
	let index = loader
		.0
		.lock()
		.unwrap()
		.reads
		.iter()
		.rposition(|read| read.locale == locale)
		.unwrap();
	loader.complete(index, Ok(NEW_MENU));
	loader.until(&mut app, |world, _| {
		assert_eq!(text(world, settings), "Ajustes");
		assert_eq!(text(world, play), "Empezar");
		matches!(world.get::<Button>(settings).unwrap().status(), BindingStatus::Ready { locale: actual, fallback_cause: None } if actual == locale)
	});

	let world = app.world();
	let summary =
		binding_summary([play, settings].map(|id| (id, world.get::<Button>(id).unwrap())));
	assert!(summary.groups.is_empty());
	assert_eq!(
		world.resource::<State>().status::<Menu>(),
		ModuleStatus::Unloaded
	);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Order {
	Together,
	ResourceFirst,
	ButtonFirst,
}

fn play_button(app: &mut App) -> Entity {
	app.world_mut()
		.spawn((Text::default(), Button::new(|menu| menu.msg_play())))
		.id()
}

fn checked_pack(text: &str) -> String {
	format!("# count-checks\n{text}")
}

#[test]
fn one_pass_serves_both_orders_without_rechecking_a_saved_menu() {
	use instrumented::__fluent_codegen::VALIDATIONS;
	use std::sync::atomic::Ordering;

	for order in [Order::Together, Order::ResourceFirst, Order::ButtonFirst] {
		for split in [false, true] {
			VALIDATIONS.store(0, Ordering::Relaxed);
			let (mut app, loader) = controlled_menu(Locale::Es, true);
			let mut button = (order != Order::ResourceFirst).then(|| play_button(&mut app));

			if order != Order::ButtonFirst {
				app.world_mut().resource_mut::<State>().load::<Menu>();
			}

			loader.until(&mut app, |_, reads| !reads.is_empty());
			let primary = if split { OLD_MENU } else { NEW_MENU };
			loader.complete(0, Ok(&checked_pack(primary)));

			if let Some(button) = button {
				loader.until(&mut app, |world, _| text(world, button) == "Empezar");
			}

			if order == Order::ButtonFirst {
				assert!(!app.world().contains_resource::<Menu>());
				assert_eq!(loader.0.lock().unwrap().reads.len(), 1);
				assert_eq!(VALIDATIONS.load(Ordering::Relaxed), 1);
				app.world_mut().resource_mut::<State>().load::<Menu>();
			}

			if split {
				loader.until(&mut app, |_, reads| reads.len() >= 2);
				let state = app.world().resource::<State>();
				assert_eq!(state.status::<Menu>(), ModuleStatus::Loading);
				assert_eq!(state.progress::<Menu>().available, 0);

				if let Some(button) = button {
					assert_eq!(text(app.world(), button), "Empezar");
					assert_eq!(state.progress::<View<Menu>>().ready, 1);
					let active = app
						.world()
						.resource::<LocalizationProgress<Translations>>()
						.active();
					assert_eq!((active.total, active.loading, active.available), (1, 1, 0));
				}

				loader.complete(1, Ok(&checked_pack(SPANISH)));
			}

			loader.until(&mut app, |world, _| world.contains_resource::<Menu>());
			let full = app.world().resource::<Menu>();
			assert_eq!(full.msg_play(), if split { "Jugar" } else { "Empezar" });

			if order == Order::ResourceFirst {
				if split {
					let state = app.world().resource::<State>();
					assert_eq!(state.status::<View<Menu>>(), ModuleStatus::Unloaded);
					assert_eq!(
						state
							.for_locale(Locale::Es)
							.progress::<View<Menu>>()
							.unloaded,
						1
					);
					assert!(!state.diagnostics::<View<Menu>>()[0].usable);
					let notices = &app.world().resource::<Publications>().0;
					assert_eq!(notices.len(), 1);
					assert_eq!(notices[0].0, UpdateTarget::Module);
				}

				button = Some(play_button(&mut app));
			}

			let button = button.unwrap();
			loader.until(&mut app, |world, _| text(world, button) == "Empezar");
			let expected = if split { 2 } else { 1 };
			let active = app
				.world()
				.resource::<LocalizationProgress<Translations>>()
				.active();
			assert_eq!((active.total, active.ready, active.available), (1, 1, 1));
			assert_eq!(loader.0.lock().unwrap().reads.len(), expected);
			assert_eq!(VALIDATIONS.load(Ordering::Relaxed), expected);

			let notices = &app.world().resource::<Publications>().0;
			if split {
				assert_eq!(notices.len(), 2);
				let (view, full) = if order == Order::ResourceFirst {
					(&notices[1], &notices[0])
				} else {
					(&notices[0], &notices[1])
				};
				assert_eq!(view.0, UpdateTarget::View);
				assert!(view.1.is_empty());
				assert_eq!(full.0, UpdateTarget::Module);
				assert_eq!(full.1.len(), 1);
				assert_eq!(full.1[0].source, 1);
				assert_eq!(full.1[0].stage(), ModuleFailureStage::Parse);
			} else if order == Order::Together {
				assert_eq!(notices.len(), 1);
				assert_eq!(notices[0].0, UpdateTarget::Both);
				assert!(notices[0].1.is_empty());
			}
		}
	}
}

#[test]
fn a_missing_key_does_not_consume_another_source_in_the_same_language() {
	let (mut app, loader) = controlled_menu(Locale::Es, true);
	let button = app
		.world_mut()
		.spawn((
			Text::default(),
			Button::new(|menu| menu.msg_settings())
				.without_fallback_locale()
				.with_placeholder("—"),
		))
		.id();

	loader.until(&mut app, |_, reads| !reads.is_empty());
	loader.complete(0, Ok(OLD_MENU));
	loader.until(&mut app, |world, reads| {
		assert_eq!(reads.len(), 1);
		matches!(
			world.get::<Button>(button).unwrap().status(),
			BindingStatus::Failed { .. }
		)
	});
	assert_eq!(text(app.world(), button), "—");
	assert_eq!(
		app.world().resource::<State>().status::<View<Menu>>(),
		ModuleStatus::Ready
	);
	assert_eq!(
		app.world().resource::<State>().status::<Menu>(),
		ModuleStatus::Unloaded
	);
}

#[test]
fn reload_and_unload_invalidate_a_saved_but_unpublished_view() {
	for unload in [false, true] {
		let (mut app, loader) = controlled_menu(Locale::Es, true);
		app.world_mut().resource_mut::<State>().load::<Menu>();
		loader.until(&mut app, |_, reads| !reads.is_empty());
		loader.complete(0, Ok(OLD_MENU));
		loader.until(&mut app, |_, reads| reads.len() >= 2);
		loader.complete(1, Ok(SPANISH));
		loader.until(&mut app, |world, _| world.contains_resource::<Menu>());

		if unload {
			app.world_mut().resource_mut::<State>().unload::<Menu>();
			loader.until(&mut app, |world, _| !world.contains_resource::<Menu>());
			app.world_mut().resource_mut::<State>().load::<Menu>();
		} else {
			reload(&mut app);
		}

		loader.until(&mut app, |_, reads| reads.len() >= 3);
		let button = play_button(&mut app);
		app.update();
		assert_ne!(text(app.world(), button), "Empezar");
		loader.complete(2, Ok("play = Iniciar\n"));
		loader.until(&mut app, |world, reads| {
			reads.len() >= 4 && text(world, button) == "Iniciar"
		});
		loader.complete(3, Ok(SPANISH));
		loader.until(&mut app, |world, _| {
			world.resource::<State>().status::<Menu>() == ModuleStatus::Ready
		});
		assert_eq!(app.world().resource::<Menu>().msg_play(), "Jugar");
		assert_eq!(text(app.world(), button), "Iniciar");
		assert_eq!(loader.0.lock().unwrap().reads.len(), 4);
	}
}

#[test]
fn a_partial_replacement_can_update_the_view_while_the_full_copy_survives_failure() {
	let (mut app, loader) = controlled_menu(Locale::Es, true);
	app.world_mut().resource_mut::<State>().load::<Menu>();
	let button = play_button(&mut app);
	loader.until(&mut app, |_, reads| !reads.is_empty());
	loader.complete(0, Ok(SPANISH));
	loader.until(&mut app, |world, _| {
		world.contains_resource::<Menu>() && text(world, button) == "Jugar"
	});
	let previous = app.world().resource::<Menu>().clone();

	reload(&mut app);
	loader.until(&mut app, |_, reads| reads.len() >= 2);
	loader.complete(1, Ok(OLD_MENU));
	loader.until(&mut app, |world, reads| {
		reads.len() >= 3 && text(world, button) == "Empezar"
	});
	loader.complete(2, Err("offline"));
	loader.until(&mut app, |world, _| {
		matches!(
			world.resource::<State>().status::<Menu>(),
			ModuleStatus::Failed(_)
		)
	});

	let state = app.world().resource::<State>();
	assert_eq!(state.status::<View<Menu>>(), ModuleStatus::Ready);
	assert!(state.diagnostics::<Menu>()[0].usable);
	assert!(state.diagnostics::<View<Menu>>()[0].usable);
	assert_eq!(state.progress::<Menu>().available, 1);
	assert!(std::ptr::eq(&*previous, &**app.world().resource::<Menu>()));
	assert_eq!(text(app.world(), button), "Empezar");
	let counts = app
		.world()
		.resource::<LocalizationProgress<Translations>>()
		.active();
	assert_eq!((counts.total, counts.failed, counts.available), (1, 1, 1));
}

fn staged_app<M: localization_runtime::LoadingMode>(held: &'static str) -> (App, Loader) {
	let loader = Loader::default();
	let source = loader.clone();
	let embedded = texts::embed_manifest!();
	let mut app = App::new();

	app.add_plugins((
		MinimalPlugins,
		LocalizationPlugin::<Translations, M>::from_loader(move |locale, path| {
			let source = source.clone();
			let bytes = embedded
				.read(locale.as_ref(), path)
				.map(|data| data.into_owned());

			async move {
				if locale == Locale::En && path == held {
					return source.read(locale, path).await;
				}

				if locale.as_ref() == "fr" && path == texts::story::dialogue::Subtitles::PATH {
					return Ok(b"line = Bonjour\n".to_vec());
				}

				bytes.map_err(|error| error.to_string())
			}
		}),
	));
	app.finish();
	app.cleanup();

	(app, loader)
}

#[test]
fn newly_requested_hud_delays_a_confirmed_switch_and_failure_requires_confirmation_again() {
	use localization_runtime::{CommitLocaleError, PreparationStatus};
	use texts::ui::Hud;

	type State = Localization<Translations, Manual>;

	let (mut app, loader) = staged_app::<Manual>(Hud::PATH);
	app.world_mut().resource_mut::<State>().load::<Menu>();
	loader.until(&mut app, |world, _| world.contains_resource::<Menu>());

	app.world_mut()
		.resource_mut::<State>()
		.prepare_locale(Locale::En);
	loader.until(&mut app, |world, _| {
		world.resource::<State>().preparation_status() == PreparationStatus::Ready
	});
	{
		let mut state = app.world_mut().resource_mut::<State>();
		state.commit_locale().unwrap();
		assert_eq!(
			state.commit_locale(),
			Err(CommitLocaleError::AlreadyScheduled)
		);
		state.load::<Hud>();
		assert_eq!(state.preparation_status(), PreparationStatus::CommitPending);
	}

	loader.until(&mut app, |world, reads| {
		assert_eq!(world.resource::<Menu>().msg_play(), "Jugar");
		!reads.is_empty() && world.contains_resource::<Hud>()
	});
	loader.complete(0, Err("HUD unavailable"));
	loader.until(&mut app, |world, _| {
		matches!(
			world.resource::<State>().preparation_status(),
			PreparationStatus::Failed(_)
		)
	});
	let state = app.world().resource::<State>();
	assert_eq!(state.locale(), Locale::Es);
	assert_eq!(state.preparation_progress::<Hud>().unwrap().failed, 1);
	assert_eq!(
		state.preparation_diagnostics::<Hud>().unwrap(),
		state.for_locale(Locale::En).diagnostics::<Hud>()
	);
	assert_eq!(app.world().resource::<Hud>().locale(), Locale::Es);

	app.world_mut()
		.resource_mut::<State>()
		.prepare_locale(Locale::En);
	loader.until(&mut app, |_, reads| reads.len() == 2);
	loader.complete(1, Ok(include_str!("../external/en/ui/hud.ftl")));
	loader.until(&mut app, |world, _| {
		world.resource::<State>().preparation_status() == PreparationStatus::Ready
	});
	app.update();
	assert_eq!(app.world().resource::<Menu>().locale(), Locale::Es);
	assert_eq!(app.world().resource::<Hud>().locale(), Locale::Es);

	app.world_mut()
		.resource_mut::<State>()
		.commit_locale()
		.unwrap();
	loader.until(&mut app, |world, _| {
		world.resource::<State>().locale() == Locale::En
	});
	assert_eq!(app.world().resource::<Menu>().locale(), Locale::En);
	assert_eq!(app.world().resource::<Hud>().locale(), Locale::En);
}

#[test]
fn changing_subtitles_survives_cancellation_and_late_results_in_lazy_mode() {
	subtitle_switch::<localization_runtime::Lazy>();
}

#[test]
fn changing_subtitles_survives_cancellation_and_late_results_in_manual_mode() {
	subtitle_switch::<Manual>();
}

#[test]
fn changing_subtitles_survives_cancellation_and_late_results_in_full_mode() {
	subtitle_switch::<localization_runtime::Full>();
}

fn subtitle_switch<M: localization_runtime::LoadingMode>() {
	use localization_runtime::PreparationStatus;
	use texts::story::dialogue::Subtitles;

	let (mut app, loader) = staged_app::<M>(Subtitles::PATH);
	let french = "fr".parse::<Locale>().unwrap();
	{
		let mut commands = app.world_mut().commands();
		commands.queue(Menu::load());
		commands.queue(Subtitles::load());
	}

	app.world_mut().flush();
	loader.until(&mut app, |world, _| {
		world.contains_resource::<Menu>()
			&& world.contains_resource::<Subtitles>()
			&& (!M::FULL || world.contains_resource::<Translations>())
	});
	app.world_mut()
		.resource_mut::<Localization<Translations, M>>()
		.prepare_locale(Locale::En);
	loader.until(&mut app, |world, reads| {
		let state = world.resource::<Localization<Translations, M>>();
		!reads.is_empty() && state.preparation_progress::<Menu>().unwrap().available == 1
	});
	assert_eq!(app.world().resource::<Subtitles>().msg_line(), "Hola");
	assert_eq!(app.world().resource::<Menu>().msg_play(), "Jugar");

	app.world_mut()
		.commands()
		.queue(Subtitles::with_locale(french));
	app.world_mut().flush();
	loader.until(&mut app, |world, _| {
		let state = world.resource::<Localization<Translations, M>>();
		assert_eq!(world.resource::<Menu>().locale(), Locale::Es);
		state.preparation_status() == PreparationStatus::Ready
			&& world.resource::<Subtitles>().locale() == french
	});
	app.world_mut()
		.resource_mut::<Localization<Translations, M>>()
		.cancel_preparation();
	loader.complete(0, Ok("line = Stale\n"));
	app.update();
	assert_eq!(app.world().resource::<Menu>().msg_play(), "Jugar");
	assert_eq!(app.world().resource::<Subtitles>().msg_line(), "Bonjour");

	app.world_mut()
		.resource_mut::<Localization<Translations, M>>()
		.prepare_locale(Locale::En);
	loader.until(&mut app, |world, _| {
		assert_eq!(world.resource::<Subtitles>().msg_line(), "Bonjour");
		world
			.resource::<Localization<Translations, M>>()
			.preparation_status()
			== PreparationStatus::Ready
	});
	app.world_mut()
		.resource_mut::<Localization<Translations, M>>()
		.commit_locale()
		.unwrap();
	loader.until(&mut app, |world, _| {
		world.resource::<Menu>().locale() == Locale::En
	});
	assert_eq!(app.world().resource::<Subtitles>().msg_line(), "Bonjour");
	assert_eq!(loader.0.lock().unwrap().reads.len(), 1);

	if M::FULL {
		let root = app.world().resource::<Translations>();
		assert_eq!(root.locale(), Locale::En);
		assert_eq!(root.menu().locale(), Locale::En);
		assert_eq!(root.story().dialogue().subtitles().locale(), french);
	}
}
