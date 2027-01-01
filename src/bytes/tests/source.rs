use crate::bevy::prelude::*;
use crate::tests::{TestCatalog, pump};
use crate::{
	ByteSourceError, Localization, LocalizationPlugin, Localized, Manual, ModuleFailureStage,
	ModuleStatus,
};
use std::{
	any::TypeId,
	sync::{
		Arc, Mutex,
		atomic::{AtomicUsize, Ordering},
	},
	task::{Poll, Waker},
};

#[path = "source/owned.rs"]
mod owned;
#[path = "source/progress.rs"]
mod progress;
#[path = "source/tree.rs"]
mod tree;

fn app<M: crate::LoadingMode>(plugin: LocalizationPlugin<TestCatalog, M>) -> App {
	let mut app = App::new();
	app.add_plugins((MinimalPlugins, plugin));
	app.finish();
	app.cleanup();
	assert!(!app.world().contains_resource::<AssetServer>());
	app
}

fn reload(app: &mut App) {
	#[cfg(feature = "bevy-0-16")]
	app.world_mut()
		.send_event(crate::ReloadCatalogs::<TestCatalog>::default());
	#[cfg(not(feature = "bevy-0-16"))]
	app.world_mut()
		.write_message(crate::ReloadCatalogs::<TestCatalog>::default());
}

#[test]
fn bytes_publish_checked_resources_and_bindings_without_asset_plugin() {
	let plugin = LocalizationPlugin::<TestCatalog>::from_bytes([
		("ja", "ui.ftl", b"Japanese".as_slice()),
		("es", "ui.ftl", b"Spanish".as_slice()),
	])
	.unwrap();
	let mut app = app(plugin);
	let label = app
		.world_mut()
		.spawn((
			Text::default(),
			Localized::<Text, TestCatalog>::new(|text| Ok(text.0.clone())),
		))
		.id();
	let runs = Arc::new(AtomicUsize::new(0));
	let observed = runs.clone();
	app.add_systems(
		Update,
		(move |text: Res<TestCatalog>| {
			assert!(!text.0.is_empty());
			observed.fetch_add(1, Ordering::Relaxed);
		})
		.run_if(resource_exists::<TestCatalog>),
	);

	for (locale, value) in [("ja", "Japanese"), ("es", "Spanish"), ("ja", "Japanese")] {
		let before = runs.load(Ordering::Relaxed);
		app.world_mut()
			.resource_mut::<Localization<TestCatalog>>()
			.set_locale(locale);
		pump(&mut app, |world| {
			world
				.get_resource::<TestCatalog>()
				.is_some_and(|text| text.0 == value)
				&& runs.load(Ordering::Relaxed) > before
		});
		assert_eq!(app.world().get::<Text>(label).unwrap().0, value);
	}

	assert!(runs.load(Ordering::Relaxed) > 0);
	app.world_mut()
		.resource_mut::<Localization<TestCatalog>>()
		.set_locale("de");
	pump(&mut app, |world| {
		matches!(
			world
				.resource::<Localization<TestCatalog>>()
				.preparation_status(),
			crate::PreparationStatus::Failed(_)
		)
	});
	assert_eq!(app.world().resource::<TestCatalog>().0, "Japanese");
	assert_eq!(app.world().get::<Text>(label).unwrap().0, "Japanese");
}

#[test]
fn byte_source_rejects_unknown_and_duplicate_keys() {
	let valid = ("ja", "ui.ftl", b"data".as_slice());

	for (modules, expected) in [
		(
			vec![("xx", valid.1, valid.2)],
			ByteSourceError::UnknownLocale {
				locale: "xx".into(),
				path: valid.1,
			},
		),
		(
			vec![(valid.0, "typo.ftl", valid.2)],
			ByteSourceError::UnknownPath {
				locale: valid.0.into(),
				path: "typo.ftl",
			},
		),
		(
			vec![valid, valid],
			ByteSourceError::DuplicateModule {
				locale: valid.0.into(),
				path: valid.1,
			},
		),
	] {
		let error = LocalizationPlugin::<TestCatalog>::from_bytes(modules).unwrap_err();
		assert_eq!(error, expected);
		assert!(error.to_string().contains(".ftl"));
		assert!(std::error::Error::source(&error).is_none());
	}

	let plugin = LocalizationPlugin::<TestCatalog>::from_bytes([valid]).unwrap();
	assert!(!format!("{plugin:?}").contains("data"));
}

#[derive(Default)]
struct Gate(Mutex<(bool, Option<Waker>)>);

impl Gate {
	async fn wait(&self) {
		std::future::poll_fn(|cx| {
			let mut state = self.0.lock().unwrap();

			if state.0 {
				Poll::Ready(())
			} else {
				state.1 = Some(cx.waker().clone());
				Poll::Pending
			}
		})
		.await;
	}

	fn release(&self) {
		let mut state = self.0.lock().unwrap();
		state.0 = true;

		if let Some(waker) = state.1.take() {
			waker.wake();
		}
	}
}

type Requests = Arc<Mutex<Vec<(&'static str, Arc<Gate>)>>>;

fn controlled() -> (App, Requests) {
	let requests = Requests::default();
	let observed = requests.clone();
	let plugin = LocalizationPlugin::<TestCatalog, Manual>::from_loader(move |locale, path| {
		assert_eq!(path, "ui.ftl");
		let gate = Arc::new(Gate::default());
		observed.lock().unwrap().push((locale, gate.clone()));

		async move {
			gate.wait().await;
			Ok::<_, String>(locale.as_bytes().to_vec())
		}
	});
	(app(plugin), requests)
}

#[test]
fn manual_loader_waits_for_demand_and_discards_old_locale_completion() {
	let (mut app, requests) = controlled();
	let runs = Arc::new(AtomicUsize::new(0));
	let observed = runs.clone();
	app.add_systems(
		Update,
		(move |_: Res<TestCatalog>| {
			observed.fetch_add(1, Ordering::Relaxed);
		})
		.run_if(resource_exists::<TestCatalog>),
	);

	for _ in 0..3 {
		app.update();
	}

	assert!(requests.lock().unwrap().is_empty());
	assert_eq!(runs.load(Ordering::Relaxed), 0);
	app.world_mut()
		.resource_mut::<Localization<TestCatalog, Manual>>()
		.load::<TestCatalog>();
	pump(&mut app, |_| requests.lock().unwrap().len() == 1);
	app.world_mut()
		.resource_mut::<Localization<TestCatalog, Manual>>()
		.load::<TestCatalog>();
	app.update();
	assert_eq!(requests.lock().unwrap().len(), 1);
	app.world_mut()
		.resource_mut::<Localization<TestCatalog, Manual>>()
		.set_locale("es");
	pump(&mut app, |_| requests.lock().unwrap().len() == 2);
	requests.lock().unwrap()[0].1.release();
	pump(&mut app, |world| world.contains_resource::<TestCatalog>());
	assert_eq!(app.world().resource::<TestCatalog>().0, "ja");
	requests.lock().unwrap()[1].1.release();
	pump(&mut app, |world| {
		world
			.resource::<Localization<TestCatalog, Manual>>()
			.locale()
			== "es"
	});
	assert_eq!(app.world().resource::<TestCatalog>().0, "es");

	for _ in 0..3 {
		app.update();
		assert_eq!(app.world().resource::<TestCatalog>().0, "es");
	}
}

#[test]
fn unloaded_request_cannot_satisfy_a_new_request_for_the_same_leaf() {
	let (mut app, requests) = controlled();
	app.world_mut()
		.resource_mut::<Localization<TestCatalog, Manual>>()
		.load::<TestCatalog>();
	pump(&mut app, |_| requests.lock().unwrap().len() == 1);
	app.world_mut()
		.resource_mut::<Localization<TestCatalog, Manual>>()
		.unload::<TestCatalog>();
	app.update();
	app.world_mut()
		.resource_mut::<Localization<TestCatalog, Manual>>()
		.load::<TestCatalog>();
	pump(&mut app, |_| requests.lock().unwrap().len() == 2);
	requests.lock().unwrap()[0].1.release();
	app.update();
	assert!(!app.world().contains_resource::<TestCatalog>());
	requests.lock().unwrap()[1].1.release();
	pump(&mut app, |world| world.contains_resource::<TestCatalog>());
	assert_eq!(app.world().resource::<TestCatalog>().0, "ja");
}

#[test]
fn pending_reload_requests_coalesce_into_one_fresh_fetch() {
	let (mut app, requests) = controlled();
	app.world_mut()
		.resource_mut::<Localization<TestCatalog, Manual>>()
		.load::<TestCatalog>();
	pump(&mut app, |_| requests.lock().unwrap().len() == 1);

	for _ in 0..3 {
		reload(&mut app);
		app.update();
	}

	assert_eq!(requests.lock().unwrap().len(), 1);
	requests.lock().unwrap()[0].1.release();
	pump(&mut app, |_| requests.lock().unwrap().len() == 2);
	assert_eq!(app.world().resource::<TestCatalog>().0, "ja");
	requests.lock().unwrap()[1].1.release();
	pump(&mut app, |world| {
		world
			.resource::<Localization<TestCatalog, Manual>>()
			.status::<TestCatalog>()
			== ModuleStatus::Ready
	});
	assert_eq!(requests.lock().unwrap().len(), 2);
	assert!(
		app.world()
			.resource::<Localization<TestCatalog, Manual>>()
			.retry
			.is_empty()
	);
}

#[test]
fn load_and_parse_failures_keep_last_good_data_and_can_retry() {
	let data = Arc::new(Mutex::new(Ok(b"first".to_vec())));
	let source = data.clone();
	let mut app = app(LocalizationPlugin::<TestCatalog, Manual>::from_loader(
		move |_, _| std::future::ready(source.lock().unwrap().clone()),
	));
	app.world_mut()
		.resource_mut::<Localization<TestCatalog, Manual>>()
		.load::<TestCatalog>();
	pump(&mut app, |world| world.contains_resource::<TestCatalog>());

	for (candidate, expected) in [
		(Err("offline".to_owned()), ModuleFailureStage::Load),
		(Ok(vec![0xff]), ModuleFailureStage::Parse),
	] {
		*data.lock().unwrap() = candidate;
		reload(&mut app);
		pump(&mut app, |world| {
			let state = world.resource::<Localization<TestCatalog, Manual>>();
			matches!(state.status::<TestCatalog>(), ModuleStatus::Failed(error) if error.stage() == expected)
		});
		assert_eq!(app.world().resource::<TestCatalog>().0, "first");
	}

	*data.lock().unwrap() = Ok(b"repaired".to_vec());
	app.world_mut()
		.resource_mut::<Localization<TestCatalog, Manual>>()
		.load::<TestCatalog>();
	pump(&mut app, |world| {
		world.resource::<TestCatalog>().0 == "repaired"
	});
}

struct Buffer {
	bytes: Vec<u8>,
	live: Arc<AtomicUsize>,
}

impl From<Buffer> for Vec<u8> {
	fn from(mut buffer: Buffer) -> Self {
		std::mem::take(&mut buffer.bytes)
	}
}

impl Drop for Buffer {
	fn drop(&mut self) {
		self.live.fetch_sub(1, Ordering::Relaxed);
	}
}

#[test]
fn loader_releases_input_after_parse_and_unload_releases_its_snapshot() {
	let live = Arc::new(AtomicUsize::new(0));
	let counter = live.clone();
	let mut app = app(LocalizationPlugin::<TestCatalog, Manual>::from_loader(
		move |_, _| {
			counter.fetch_add(1, Ordering::Relaxed);
			std::future::ready(Ok::<_, String>(Buffer {
				bytes: b"temporary".to_vec(),
				live: counter.clone(),
			}))
		},
	));
	app.world_mut()
		.resource_mut::<Localization<TestCatalog, Manual>>()
		.load::<TestCatalog>();
	pump(&mut app, |world| world.contains_resource::<TestCatalog>());
	assert_eq!(live.load(Ordering::Relaxed), 0);
	let weak = Arc::downgrade(
		&app.world()
			.resource::<Localization<TestCatalog, Manual>>()
			.store
			.values[&TypeId::of::<TestCatalog>()]
			.value,
	);
	app.world_mut()
		.resource_mut::<Localization<TestCatalog, Manual>>()
		.unload::<TestCatalog>();
	app.update();
	assert!(weak.upgrade().is_none());
	assert!(!app.world().contains_resource::<TestCatalog>());
	assert_eq!(
		app.world()
			.resource::<Localization<TestCatalog, Manual>>()
			.pending,
		0
	);
}

#[test]
fn source_chain_stops_at_the_first_usable_reply() {
	for success in [1, 2, 3, 8, 32] {
		let calls = Arc::new(Mutex::new(Vec::new()));
		let source = |index: usize| {
			let calls = calls.clone();

			move |_: &'static str, _: &'static str| {
				calls.lock().unwrap().push(index);
				std::future::ready(if index == success {
					Ok(index.to_string())
				} else {
					Err(std::io::Error::other("unavailable"))
				})
			}
		};

		let mut plugin = LocalizationPlugin::<TestCatalog>::from_loader(source(1));

		for index in 2..=32 {
			plugin = plugin.with_fallback_loader(source(index)).unwrap();
		}

		let mut app = app(plugin);
		app.update();
		assert!(calls.lock().unwrap().is_empty());
		app.world_mut()
			.resource_mut::<Localization<TestCatalog>>()
			.load::<TestCatalog>();
		pump(&mut app, |world| world.contains_resource::<TestCatalog>());

		assert_eq!(app.world().resource::<TestCatalog>().0, success.to_string());
		assert_eq!(*calls.lock().unwrap(), (1..=success).collect::<Vec<_>>());
	}
}

#[test]
fn source_chain_waits_for_the_pending_loader_and_retries_after_bad_bytes() {
	let gate = Arc::new(Gate::default());
	let pending = gate.clone();
	let fallback = Arc::new(AtomicUsize::new(0));
	let calls = fallback.clone();
	let plugin = LocalizationPlugin::<TestCatalog>::from_loader(crate::partial(move |_, _| {
		let gate = pending.clone();

		async move {
			gate.wait().await;
			Ok::<_, String>(vec![0xff])
		}
	}))
	.with_fallback_loader_for::<TestCatalog>(move |locale, path| {
		assert_eq!(path, "ui.ftl");
		calls.fetch_add(1, Ordering::Relaxed);
		std::future::ready(Ok::<_, std::io::Error>(locale.as_bytes()))
	})
	.unwrap();

	let mut app = app(plugin);
	app.world_mut()
		.resource_mut::<Localization<TestCatalog>>()
		.load::<TestCatalog>();
	pump(&mut app, |_| gate.0.lock().unwrap().1.is_some());

	for _ in 0..3 {
		app.update();
	}

	assert_eq!(fallback.load(Ordering::Relaxed), 0);
	gate.release();
	pump(&mut app, |world| world.contains_resource::<TestCatalog>());
	assert_eq!(app.world().resource::<TestCatalog>().0, "ja");
	assert_eq!(fallback.load(Ordering::Relaxed), 1);
}

#[test]
fn source_chain_partial_bytes_preserve_validation_and_accept_fallback() {
	let valid = ("ja", "ui.ftl", b"data".as_slice());

	for modules in [
		vec![("xx", valid.1, valid.2)],
		vec![(valid.0, "typo.ftl", valid.2)],
		vec![valid, valid],
	] {
		let strict = LocalizationPlugin::<TestCatalog>::from_bytes(modules.clone()).unwrap_err();
		let partial = LocalizationPlugin::<TestCatalog>::from_bytes_partial(modules).unwrap_err();
		assert_eq!(strict, partial);
	}

	let plugin = LocalizationPlugin::<TestCatalog>::from_bytes_partial([("es", valid.1, valid.2)])
		.unwrap()
		.with_fallback_loader(|locale, _| std::future::ready(Ok::<_, String>(locale.as_bytes())))
		.unwrap();
	let mut app = app(plugin);
	app.world_mut()
		.resource_mut::<Localization<TestCatalog>>()
		.load::<TestCatalog>();
	pump(&mut app, |world| world.contains_resource::<TestCatalog>());
	assert_eq!(app.world().resource::<TestCatalog>().0, "ja");
}

#[test]
fn source_chain_skips_unrelated_filters_and_preserves_original_causes() {
	use crate::bevy::tasks::futures_lite::future::block_on;
	use crate::bytes::ByteLoader;
	use crate::{FluentCatalog, ModuleFailure, partial};

	async fn unavailable(_: &'static str, _: &'static str) -> Result<Vec<u8>, std::io::Error> {
		Err(std::io::Error::other("unavailable"))
	}

	let module = TestCatalog::modules().remove(0);
	let mut loader = ByteLoader::<TestCatalog>::new(unavailable);
	loader.push(
		Some(TypeId::of::<Text>()),
		|_, _| -> std::future::Ready<Result<String, String>> {
			panic!("a different leaf's loader must not run")
		},
	);
	loader.push(
		Some(TypeId::of::<TestCatalog>()),
		partial(|_, _| async { Ok::<_, String>(vec![0xff]) }),
	);
	loader.push(None, |_, _| async { Err::<Vec<u8>, _>("no data") });
	let accept = |partial: bool, bytes| {
		assert!(partial);
		String::from_utf8(bytes)
			.map_err(|error| ModuleFailure::new(ModuleFailureStage::Parse, error))
	};

	let exhausted = block_on(loader.attempt("ja", &module, 0, Vec::new(), accept));
	assert_eq!(exhausted.cursor, 4);
	let failures = exhausted.failures;
	assert_eq!(
		failures.iter().map(|f| f.source).collect::<Vec<_>>(),
		[1, 3, 4]
	);
	assert_eq!(failures[0].stage(), ModuleFailureStage::Load);
	assert!(failures[0].error.as_error().is::<std::io::Error>());
	assert_eq!(failures[1].stage(), ModuleFailureStage::Parse);
	assert!(
		failures[1]
			.error
			.as_error()
			.is::<std::string::FromUtf8Error>()
	);
	assert_eq!(failures[2].stage(), ModuleFailureStage::Load);
	assert_eq!(failures[2].error.to_string(), "no data");
	assert_eq!(exhausted.candidate.unwrap_err(), failures[2].error);

	loader.push(None, |_, _| async { Ok::<_, String>("ready".to_owned()) });
	let resumed = block_on(loader.attempt(
		"ja",
		&module,
		3,
		failures[..2].to_vec(),
		|partial, bytes| {
			assert!(!partial);
			Ok(bytes)
		},
	));
	assert_eq!(resumed.cursor, 5);
	assert_eq!(resumed.candidate.unwrap(), b"ready");
	assert_eq!(resumed.failures.len(), 3);
	assert_eq!(resumed.failures[..2], failures[..2]);
	assert_ne!(resumed.failures[2].error, failures[2].error);
}

#[test]
fn source_chain_rejects_a_group_even_if_its_paths_match_one_leaf() {
	use crate::bevy::ecs as bevy_ecs;
	use crate::{FluentScope, ModuleStore};

	#[derive(Clone, Resource)]
	struct Group;

	impl FluentScope for Group {
		type Catalog = TestCatalog;
		type Limited = Self;
		type Checked<'a> = &'a Self;

		fn checked(&self) -> &Self {
			self
		}

		fn checked_limited(value: &Self) -> &Self {
			value
		}

		fn limit(&self) -> Self {
			self.clone()
		}

		fn module_paths() -> &'static [&'static str] {
			TestCatalog::module_paths()
		}

		fn assemble(_: &ModuleStore<Self::Catalog>) -> Option<Self> {
			None
		}
	}

	let loader = |_, _| std::future::ready(Ok::<_, String>(String::new()));
	let error = LocalizationPlugin::<TestCatalog>::from_loader(loader)
		.with_fallback_loader_for::<Group>(loader)
		.unwrap_err();
	assert_eq!(
		error,
		crate::LoaderRegistrationError::NoParser {
			scope: std::any::type_name::<Group>()
		}
	);
}
