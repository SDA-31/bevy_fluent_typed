//! Multi-leaf byte sources: completion ordering, overlapping demand and locale isolation.
use super::{Gate, pump};
use crate::bevy::{ecs as bevy_ecs, prelude::*};
use crate::{
	CatalogUpdate, CatalogUpdateReader, CommitLocaleError, FluentCatalog, FluentScope,
	Localization, LocalizationPlugin, Manual, Module, ModuleStatus, ModuleStore, PreparationStatus,
	ScopeRegistration,
};
use std::sync::{
	Arc, Mutex,
	atomic::{AtomicBool, AtomicUsize, Ordering},
};

#[path = "tree/automatic.rs"]
mod automatic;
#[path = "tree/automatic_progress.rs"]
mod automatic_progress;
#[path = "tree/cache_policy.rs"]
mod cache_policy;
#[path = "tree/composition.rs"]
mod composition;
#[path = "tree/lease_preparation.rs"]
mod lease_preparation;
#[path = "tree/progress.rs"]
mod progress;
#[path = "tree/registration.rs"]
mod registration;
#[path = "tree/scope_progress.rs"]
mod scope_progress;
#[path = "tree/switching.rs"]
mod switching;

#[derive(Resource, Clone)]
struct Root {
	presentation: Presentation,
	other: Other,
}

#[derive(Resource, Clone)]
struct Presentation {
	hud: Hud,
	panel: Panel,
}

macro_rules! leaf {
	($name:ident, $path:literal) => {
		#[derive(Resource, Clone)]
		struct $name(Arc<String>);

		impl FluentScope for $name {
			type Catalog = Root;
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
				&[$path]
			}

			fn assemble(modules: &ModuleStore<Root>) -> Option<Self> {
				modules.get::<Self>().ok().cloned()
			}
		}
	};
}

leaf!(Hud, "presentation/hud.ftl");
leaf!(Panel, "presentation/panel.ftl");
leaf!(Other, "other.ftl");

#[derive(Resource, Clone)]
struct Singleton {
	_hud: Hud,
}

impl FluentScope for Singleton {
	type Catalog = Root;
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
		Hud::module_paths()
	}

	fn assemble(modules: &ModuleStore<Root>) -> Option<Self> {
		Some(Self {
			_hud: modules.get::<Hud>().ok()?.clone(),
		})
	}
}

impl FluentScope for Presentation {
	type Catalog = Root;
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
		&["presentation/hud.ftl", "presentation/panel.ftl"]
	}

	fn assemble(modules: &ModuleStore<Root>) -> Option<Self> {
		Some(Self {
			hud: modules.get::<Hud>().ok()?.clone(),
			panel: modules.get::<Panel>().ok()?.clone(),
		})
	}
}

impl FluentScope for Root {
	type Catalog = Self;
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
		&[
			"presentation/hud.ftl",
			"presentation/panel.ftl",
			"other.ftl",
		]
	}

	fn assemble(modules: &ModuleStore<Self>) -> Option<Self> {
		Some(Self {
			presentation: modules.get::<Presentation>().ok()?.clone(),
			other: modules.get::<Other>().ok()?.clone(),
		})
	}
}

fn parse(bytes: &[u8]) -> Result<Arc<String>, String> {
	String::from_utf8(bytes.to_vec())
		.map(Arc::new)
		.map_err(|error| error.to_string())
}

impl FluentCatalog for Root {
	type Locale = &'static str;
	type Modules<'a> = &'a ModuleStore<Self>;

	fn locales() -> &'static [Self::Locale] {
		&["en", "es"]
	}

	fn default_locale() -> Self::Locale {
		"en"
	}

	fn modules() -> Vec<Module<Self>> {
		vec![
			Module::new::<Hud>(Hud::module_paths()[0], |_, bytes| parse(&bytes).map(Hud)),
			Module::new::<Panel>(Panel::module_paths()[0], |_, bytes| {
				parse(&bytes).map(Panel)
			}),
			Module::new::<Other>(Other::module_paths()[0], |_, bytes| {
				parse(&bytes).map(Other)
			}),
		]
	}

	fn scopes() -> Vec<ScopeRegistration<Self>> {
		vec![
			ScopeRegistration::new::<Root>(),
			ScopeRegistration::new::<Presentation>().with_parent::<Root>(),
			ScopeRegistration::new::<Singleton>().with_parent::<Presentation>(),
			ScopeRegistration::new::<Hud>().with_parent::<Singleton>(),
			ScopeRegistration::new::<Panel>().with_parent::<Presentation>(),
			ScopeRegistration::new::<Other>().with_parent::<Root>(),
		]
	}

	fn view(modules: &ModuleStore<Self>) -> Self::Modules<'_> {
		modules
	}
}

struct Attempt {
	locale: &'static str,
	path: &'static str,
	gate: Arc<Gate>,
	payload: String,
	failed: Arc<AtomicBool>,
}

#[derive(Clone, Default)]
struct Source(Arc<Mutex<Vec<Attempt>>>);

impl Source {
	fn count(&self) -> usize {
		self.0.lock().unwrap().len()
	}

	fn fail<S: FluentScope<Catalog = Root>>(&self, locale: &str, attempt: usize) {
		self.complete::<S>(locale, attempt, true);
	}

	fn release<S: FluentScope<Catalog = Root>>(&self, locale: &str, attempt: usize) -> String {
		self.complete::<S>(locale, attempt, false)
	}

	fn complete<S: FluentScope<Catalog = Root>>(
		&self,
		locale: &str,
		attempt: usize,
		failed: bool,
	) -> String {
		let requests = self.0.lock().unwrap();
		let request = requests
			.iter()
			.filter(|request| request.locale == locale && request.path == S::module_paths()[0])
			.nth(attempt)
			.expect("requested leaf attempt");
		request.failed.store(failed, Ordering::Release);
		request.gate.release();
		request.payload.clone()
	}
}

fn configured() -> (App, Source) {
	configured_mode::<Manual>()
}

fn configured_mode<M: crate::LoadingMode>() -> (App, Source) {
	let source = Source::default();
	let observed = source.clone();
	let plugin = LocalizationPlugin::<Root, M>::from_loader(move |locale, path| {
		let gate = Arc::new(Gate::default());
		let mut requests = observed.0.lock().unwrap();
		let payload = format!("{locale}:{path}:{}", requests.len());
		let failed = Arc::new(AtomicBool::new(false));

		requests.push(Attempt {
			failed: failed.clone(),
			locale,
			path,
			gate: gate.clone(),
			payload: payload.clone(),
		});

		async move {
			gate.wait().await;

			if failed.load(Ordering::Acquire) {
				return Err("offline".to_owned());
			}

			Ok::<_, String>(payload.into_bytes())
		}
	});
	let mut app = App::new();
	app.add_plugins((MinimalPlugins, plugin));
	(app, source)
}

fn controlled() -> (App, Source) {
	controlled_mode::<Manual>()
}

fn controlled_mode<M: crate::LoadingMode>() -> (App, Source) {
	let (mut app, source) = configured_mode::<M>();
	app.finish();
	app.cleanup();
	assert!(!app.world().contains_resource::<AssetServer>());
	(app, source)
}

#[test]
fn out_of_order_leaves_gate_native_resources_and_release_only_unrequested_scopes() {
	let (mut app, source) = controlled();
	let group_runs = Arc::new(AtomicUsize::new(0));
	let root_runs = Arc::new(AtomicUsize::new(0));
	let group_observed = group_runs.clone();
	let root_observed = root_runs.clone();
	app.add_systems(
		Update,
		(
			(move |_: Res<Presentation>| {
				group_observed.fetch_add(1, Ordering::Relaxed);
			})
			.run_if(resource_exists::<Presentation>),
			(move |_: Res<Root>| {
				root_observed.fetch_add(1, Ordering::Relaxed);
			})
			.run_if(resource_exists::<Root>),
		),
	);
	{
		let mut state = app.world_mut().resource_mut::<Localization<Root, Manual>>();
		state.load::<Root>();
		state.load::<Presentation>();
		state.load::<Hud>();
		state.load::<Root>();
	}

	pump(&mut app, |_| source.count() == 3);
	assert_eq!(
		app.world().resource::<Localization<Root, Manual>>().pending,
		3
	);
	source.release::<Panel>("en", 0);
	pump(&mut app, |world| world.contains_resource::<Panel>());
	assert!(!app.world().contains_resource::<Presentation>());
	assert_eq!(group_runs.load(Ordering::Relaxed), 0);
	assert_eq!(root_runs.load(Ordering::Relaxed), 0);
	source.release::<Hud>("en", 0);
	pump(&mut app, |_| group_runs.load(Ordering::Relaxed) > 0);
	assert!(!app.world().contains_resource::<Root>());
	assert_eq!(root_runs.load(Ordering::Relaxed), 0);
	assert_eq!(
		app.world().resource::<Localization<Root, Manual>>().pending,
		1
	);
	source.release::<Other>("en", 0);
	pump(&mut app, |_| root_runs.load(Ordering::Relaxed) > 0);
	let retained = app.world().resource::<Root>().clone();
	let hud = Arc::downgrade(&retained.presentation.hud.0);
	let panel = Arc::downgrade(&retained.presentation.panel.0);
	let other = Arc::downgrade(&retained.other.0);
	assert_eq!(
		app.world().resource::<Localization<Root, Manual>>().pending,
		0
	);
	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.unload::<Root>();
	let before = root_runs.load(Ordering::Relaxed);
	app.update();
	assert_eq!(root_runs.load(Ordering::Relaxed), before);
	assert!(!app.world().contains_resource::<Root>());
	assert!(!app.world().contains_resource::<Other>());
	assert!(app.world().contains_resource::<Presentation>());
	drop(retained);
	assert!(other.upgrade().is_none());
	assert!(panel.upgrade().is_some());
	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.unload::<Presentation>();
	let before = group_runs.load(Ordering::Relaxed);
	app.update();
	assert_eq!(group_runs.load(Ordering::Relaxed), before);
	assert!(!app.world().contains_resource::<Presentation>());
	assert!(!app.world().contains_resource::<Panel>());
	assert!(app.world().contains_resource::<Hud>());
	assert!(panel.upgrade().is_none());
	assert!(hud.upgrade().is_some());
	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.unload::<Hud>();
	app.update();
	assert!(hud.upgrade().is_none());
	assert!(!app.world().contains_resource::<Hud>());
	assert_eq!(
		source.count(),
		3,
		"overlapping requests must share leaf loads"
	);
}

#[test]
fn parent_unload_discards_pending_siblings_without_refetching_the_retained_leaf() {
	let (mut app, source) = controlled();
	{
		let mut state = app.world_mut().resource_mut::<Localization<Root, Manual>>();
		state.load::<Root>();
		state.load::<Hud>();
	}

	pump(&mut app, |_| source.count() == 3);
	let hud = source.release::<Hud>("en", 0);
	pump(&mut app, |world| world.contains_resource::<Hud>());
	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.unload::<Root>();
	app.update();
	assert_eq!(
		app.world().resource::<Localization<Root, Manual>>().pending,
		0
	);
	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.load::<Root>();
	pump(&mut app, |_| source.count() == 5);
	source.release::<Panel>("en", 0);
	source.release::<Other>("en", 0);
	let other = source.release::<Other>("en", 1);
	pump(&mut app, |world| world.contains_resource::<Other>());
	assert!(!app.world().contains_resource::<Root>());
	assert!(!app.world().contains_resource::<Presentation>());
	assert!(!app.world().contains_resource::<Panel>());
	assert_eq!(
		app.world().resource::<Localization<Root, Manual>>().pending,
		1
	);
	let panel = source.release::<Panel>("en", 1);
	pump(&mut app, |world| world.contains_resource::<Root>());
	let root = app.world().resource::<Root>();
	assert_eq!(*root.presentation.hud.0, hud);
	assert_eq!(*root.presentation.panel.0, panel);
	assert_eq!(*root.other.0, other);
	assert_eq!(source.count(), 5);
}

#[test]
fn locale_change_during_partial_loading_never_assembles_a_mixed_language_tree() {
	let (mut app, source) = controlled();
	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.load::<Root>();
	pump(&mut app, |_| source.count() == 3);
	source.release::<Hud>("en", 0);
	source.release::<Panel>("en", 0);
	pump(&mut app, |world| world.contains_resource::<Presentation>());
	let old = app.world().resource::<Presentation>().clone();
	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.set_locale("es");
	pump(&mut app, |_| source.count() == 6);
	assert!(app.world().contains_resource::<Presentation>());
	assert!(app.world().resource::<Hud>().0.starts_with("en:"));
	assert!(app.world().resource::<Panel>().0.starts_with("en:"));
	source.release::<Other>("en", 0);
	let panel = source.release::<Panel>("es", 0);
	let other = source.release::<Other>("es", 0);
	pump(&mut app, |world| {
		world
			.resource::<Localization<Root, Manual>>()
			.preparation
			.as_ref()
			.unwrap()
			.pending
			== 1
	});
	assert_eq!(
		app.world()
			.resource::<Localization<Root, Manual>>()
			.locale(),
		"en"
	);
	assert!(
		app.world()
			.resource::<Presentation>()
			.hud
			.0
			.starts_with("en:")
	);
	let hud = source.release::<Hud>("es", 0);
	pump(&mut app, |world| {
		world.resource::<Localization<Root, Manual>>().locale() == "es"
	});
	let root = app.world().resource::<Root>();
	assert_eq!(*root.presentation.hud.0, hud);
	assert_eq!(*root.presentation.panel.0, panel);
	assert_eq!(*root.other.0, other);
	assert!(old.hud.0.starts_with("en:"));
	assert!(old.panel.0.starts_with("en:"));
	assert_eq!(
		app.world().resource::<Localization<Root, Manual>>().pending,
		0
	);
}

#[test]
fn full_byte_collection_publishes_complete_groups_despite_a_missing_sibling() {
	let plugin = LocalizationPlugin::<Root, crate::Full>::from_bytes([
		("en", Hud::module_paths()[0], b"en hud".as_slice()),
		("en", Panel::module_paths()[0], b"en panel".as_slice()),
		("es", Hud::module_paths()[0], b"es hud".as_slice()),
		("es", Panel::module_paths()[0], b"es panel".as_slice()),
		("es", Other::module_paths()[0], b"es other".as_slice()),
	])
	.unwrap();
	let mut app = App::new();
	app.add_plugins((MinimalPlugins, plugin));
	app.finish();
	app.cleanup();
	pump(&mut app, |world| {
		world.contains_resource::<Presentation>()
			&& matches!(
				world
					.resource::<Localization<Root, crate::Full>>()
					.status::<Other>(),
				ModuleStatus::Failed(_)
			)
	});
	assert!(!app.world().contains_resource::<Root>());
	assert!(!app.world().contains_resource::<Other>());
	app.world_mut()
		.resource_mut::<Localization<Root, crate::Full>>()
		.set_locale("es");
	pump(&mut app, |world| world.contains_resource::<Root>());
	let root = app.world().resource::<Root>();
	assert_eq!(*root.presentation.hud.0, "es hud");
	assert_eq!(*root.presentation.panel.0, "es panel");
	assert_eq!(*root.other.0, "es other");
}

#[test]
fn preparation_keeps_active_tree_and_commits_all_target_leaves_together() {
	let (mut app, source) = controlled();
	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.load::<Root>();
	pump(&mut app, |_| source.count() == 3);
	let hud = source.release::<Hud>("en", 0);
	let panel = source.release::<Panel>("en", 0);
	let other = source.release::<Other>("en", 0);
	pump(&mut app, |world| world.contains_resource::<Root>());
	let old = app.world().resource::<Root>().clone();
	let label = app
		.world_mut()
		.spawn((
			Text::default(),
			crate::Localized::<Text, Presentation>::new(|presentation| {
				Ok(format!("{}|{}", presentation.hud.0, presentation.panel.0))
			}),
		))
		.id();
	app.update();
	let old_text = app.world().get::<Text>(label).unwrap().0.clone();
	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.prepare_locale("es");
	pump(&mut app, |_| source.count() == 6);
	let next_panel = source.release::<Panel>("es", 0);
	pump(&mut app, |world| {
		world
			.resource::<Localization<Root, Manual>>()
			.preparation
			.as_ref()
			.unwrap()
			.store
			.status::<Panel>()
			== ModuleStatus::Ready
	});
	assert_eq!(app.world().resource::<Panel>().0.as_str(), panel);
	assert_eq!(app.world().get::<Text>(label).unwrap().0, old_text);
	assert!(Arc::ptr_eq(
		&old.presentation.panel.0,
		&app.world().resource::<Root>().presentation.panel.0
	));
	assert_eq!(
		app.world_mut()
			.resource_mut::<Localization<Root, Manual>>()
			.commit_locale(),
		Err(crate::CommitLocaleError::Pending)
	);
	let next_hud = source.release::<Hud>("es", 0);
	pump(&mut app, |world| {
		world
			.resource::<Localization<Root, Manual>>()
			.preparation
			.as_ref()
			.unwrap()
			.store
			.status::<Hud>()
			== ModuleStatus::Ready
	});
	assert_eq!(app.world().resource::<Hud>().0.as_str(), hud);
	assert_eq!(app.world().resource::<Other>().0.as_str(), other);
	let next_other = source.release::<Other>("es", 0);
	pump(&mut app, |world| {
		world
			.resource::<Localization<Root, Manual>>()
			.preparation_status()
			== crate::PreparationStatus::Ready
	});
	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.commit_locale()
		.unwrap();
	app.update();
	let root = app.world().resource::<Root>();
	assert_eq!(root.presentation.hud.0.as_str(), next_hud);
	assert_eq!(root.presentation.panel.0.as_str(), next_panel);
	assert_eq!(root.other.0.as_str(), next_other);
	assert_eq!(
		app.world().get::<Text>(label).unwrap().0,
		format!("{next_hud}|{next_panel}")
	);
	assert_eq!(old.presentation.hud.0.as_str(), hud);
}

#[test]
fn changing_demand_releases_staged_siblings_and_preserves_a_queued_commit() {
	let (mut app, source) = controlled();
	{
		let mut localization = app.world_mut().resource_mut::<Localization<Root, Manual>>();
		localization.load::<Presentation>();
		localization.load::<Hud>();
	}
	pump(&mut app, |_| source.count() == 2);
	source.release::<Hud>("en", 0);
	source.release::<Panel>("en", 0);
	pump(&mut app, |world| world.contains_resource::<Presentation>());
	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.prepare_locale("es");
	pump(&mut app, |_| source.count() == 4);
	let target_hud = source.release::<Hud>("es", 0);
	pump(&mut app, |world| {
		world
			.resource::<Localization<Root, Manual>>()
			.preparation
			.as_ref()
			.unwrap()
			.store
			.status::<Hud>()
			== ModuleStatus::Ready
	});
	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.unload::<Presentation>();
	assert_eq!(
		app.world()
			.resource::<Localization<Root, Manual>>()
			.preparation_status(),
		crate::PreparationStatus::Ready
	);
	source.release::<Panel>("es", 0);
	app.update();
	assert!(!app.world().contains_resource::<Panel>());
	{
		let mut localization = app.world_mut().resource_mut::<Localization<Root, Manual>>();
		localization.commit_locale().unwrap();
		localization.load::<Other>();
		assert_eq!(
			localization.preparation_status(),
			PreparationStatus::CommitPending
		);
		assert_eq!(
			localization.commit_locale(),
			Err(CommitLocaleError::AlreadyScheduled)
		);
	}
	pump(&mut app, |_| source.count() == 6);
	assert_eq!(
		app.world()
			.resource::<Localization<Root, Manual>>()
			.locale(),
		"en"
	);
	source.release::<Other>("en", 0);
	source.release::<Other>("es", 0);
	pump(&mut app, |world| {
		world.resource::<Localization<Root, Manual>>().locale() == "es"
	});
	assert_eq!(app.world().resource::<Hud>().0.as_str(), target_hud);
	assert!(!app.world().contains_resource::<Panel>());
	assert!(!app.world().contains_resource::<Presentation>());
	assert!(app.world().contains_resource::<Other>());
}

#[test]
fn canceled_byte_preparation_cannot_satisfy_a_later_target_attempt() {
	let (mut app, source) = controlled();
	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.load::<Hud>();
	pump(&mut app, |_| source.count() == 1);
	let active = source.release::<Hud>("en", 0);
	pump(&mut app, |world| world.contains_resource::<Hud>());
	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.prepare_locale("es");
	pump(&mut app, |_| source.count() == 2);
	{
		let mut localization = app.world_mut().resource_mut::<Localization<Root, Manual>>();
		localization.cancel_preparation();
		localization.prepare_locale("es");
	}
	pump(&mut app, |_| source.count() == 3);
	source.release::<Hud>("es", 0);
	app.update();
	assert_eq!(
		app.world()
			.resource::<Localization<Root, Manual>>()
			.preparation_status(),
		crate::PreparationStatus::Preparing
	);
	assert_eq!(app.world().resource::<Hud>().0.as_str(), active);
	let target = source.release::<Hud>("es", 1);
	pump(&mut app, |world| {
		world
			.resource::<Localization<Root, Manual>>()
			.preparation_status()
			== crate::PreparationStatus::Ready
	});
	let weak = Arc::downgrade(
		&app.world()
			.resource::<Localization<Root, Manual>>()
			.preparation
			.as_ref()
			.unwrap()
			.store
			.get::<Hud>()
			.unwrap()
			.0,
	);
	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.cancel_preparation();
	assert!(weak.upgrade().is_none());
	assert_eq!(app.world().resource::<Hud>().0.as_str(), active);
	assert!(target.starts_with("es:"));
}

#[test]
fn physical_demand_changes_synchronize_target_without_changing_scope_ownership() {
	let (mut app, source) = controlled();
	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.load::<Hud>();
	pump(&mut app, |_| source.count() == 1);
	source.release::<Hud>("en", 0);
	pump(&mut app, |world| world.contains_resource::<Hud>());
	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.prepare_locale("es");
	pump(&mut app, |_| source.count() == 2);
	source.release::<Hud>("es", 0);
	pump(&mut app, |world| {
		world
			.resource::<Localization<Root, Manual>>()
			.preparation_status()
			== crate::PreparationStatus::Ready
	});
	let requested = app
		.world()
		.resource::<Localization<Root, Manual>>()
		.requested
		.clone();
	{
		let mut state = app.world_mut().resource_mut::<Localization<Root, Manual>>();
		Arc::make_mut(&mut state.desired).insert(Panel::module_paths()[0]);
		state.requests_changed = true;
	}
	pump(&mut app, |_| source.count() == 4);
	assert_eq!(
		app.world()
			.resource::<Localization<Root, Manual>>()
			.requested,
		requested
	);
	assert_eq!(
		app.world()
			.resource::<Localization<Root, Manual>>()
			.preparation_status(),
		crate::PreparationStatus::Preparing
	);
	source.release::<Panel>("en", 0);
	source.release::<Panel>("es", 0);
	pump(&mut app, |world| {
		world
			.resource::<Localization<Root, Manual>>()
			.preparation_status()
			== crate::PreparationStatus::Ready
	});
	app.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.commit_locale()
		.unwrap();
	{
		let mut state = app.world_mut().resource_mut::<Localization<Root, Manual>>();
		Arc::make_mut(&mut state.desired).remove(Panel::module_paths()[0]);
		state.requests_changed = true;
	}
	app.update();
	let state = app.world().resource::<Localization<Root, Manual>>();
	assert_eq!(state.locale(), "es");
	assert_eq!(state.preparation_status(), PreparationStatus::Idle);
	assert!(state.store.get::<Panel>().is_err());
	assert!(!app.world().contains_resource::<Panel>());
}

#[test]
fn group_and_leaf_leases_share_io_and_discard_released_pending_siblings() {
	let (mut app, source) = controlled();
	let (group, hud) = {
		let mut state = app.world_mut().resource_mut::<Localization<Root, Manual>>();
		(state.hold::<Presentation>(), state.hold::<Hud>())
	};

	pump(&mut app, |_| source.count() == 2);
	let value = source.release::<Hud>("en", 0);
	pump(&mut app, |world| world.contains_resource::<Hud>());

	drop(group);
	app.update();
	assert!(!app.world().contains_resource::<Panel>());
	assert_eq!(
		app.world().resource::<Localization<Root, Manual>>().pending,
		0
	);

	let group = app
		.world_mut()
		.resource_mut::<Localization<Root, Manual>>()
		.hold::<Presentation>();
	pump(&mut app, |_| source.count() == 3);
	source.release::<Panel>("en", 0);
	app.update();
	assert!(!app.world().contains_resource::<Panel>());

	let panel = source.release::<Panel>("en", 1);
	pump(&mut app, |world| world.contains_resource::<Presentation>());
	assert_eq!(*app.world().resource::<Presentation>().hud.0, value);
	assert_eq!(*app.world().resource::<Presentation>().panel.0, panel);
	assert_eq!(source.count(), 3);

	drop(group);
	app.update();
	assert!(!app.world().contains_resource::<Presentation>());
	assert!(!app.world().contains_resource::<Panel>());
	assert!(app.world().contains_resource::<Hud>());

	drop(hud);
	app.update();
	assert!(!app.world().contains_resource::<Hud>());
}

#[path = "tree/multilocale.rs"]
mod multilocale;

#[test]
fn rejected_belongs_to_each_attempt_even_when_a_sibling_has_already_failed() {
	for automatic in [false, true] {
		exercise_rejections::<Hud, Panel>(automatic);
		exercise_rejections::<Panel, Hud>(automatic);
	}
}

fn exercise_rejections<A: FluentScope<Catalog = Root>, B: FluentScope<Catalog = Root>>(
	automatic: bool,
) {
	type State = Localization<Root, Manual>;

	let (mut app, source) = controlled();
	let rejected = Arc::new(Mutex::new(Vec::new()));
	let journal = rejected.clone();

	app.add_systems(Update, move |mut reader: CatalogUpdateReader<Root>| {
		for update in reader.read() {
			if let CatalogUpdate::Rejected {
				locale: Some("es"),
				path,
				..
			} = update
			{
				journal.lock().unwrap().push(path.clone());
			}
		}
	});

	app.update();
	{
		let mut state = app.world_mut().resource_mut::<State>();

		if automatic {
			state.set_locale("es");
		} else {
			state.prepare_locale("es");
			state.commit_locale().unwrap();
		}

		state.load::<Presentation>();
		assert_eq!(state.preparation_status(), PreparationStatus::CommitPending);
		assert_eq!(
			state.commit_locale(),
			Err(CommitLocaleError::AlreadyScheduled)
		);
	}

	pump(&mut app, |_| source.count() == 4);
	source.release::<Hud>("en", 0);
	source.release::<Panel>("en", 0);
	pump(&mut app, |world| world.contains_resource::<Presentation>());
	source.fail::<A>("es", 0);
	pump(&mut app, |world| {
		matches!(
			world.resource::<State>().preparation_status(),
			PreparationStatus::Failed(_)
		)
	});

	for _ in 0..3 {
		app.update();
	}

	assert_eq!(source.count(), 4);
	assert_eq!(*rejected.lock().unwrap(), [A::module_paths()[0]]);
	app.world_mut().resource_mut::<State>().prepare_locale("es");
	pump(&mut app, |_| source.count() == 5);
	source.fail::<B>("es", 0);
	pump(&mut app, |world| {
		matches!(
			world.resource::<State>().preparation_status(),
			PreparationStatus::Failed(_)
		)
	});
	source.fail::<A>("es", 1);
	pump(&mut app, |world| {
		world
			.resource::<State>()
			.preparation_progress::<Presentation>()
			.unwrap()
			.failed
			== 2
	});

	app.update();
	assert_eq!(
		*rejected.lock().unwrap(),
		[A::module_paths()[0], B::module_paths()[0]]
	);
	assert_eq!(app.world().resource::<State>().locale(), "en");
	app.world_mut().resource_mut::<State>().prepare_locale("es");
	pump(&mut app, |_| source.count() == 7);
	source.release::<A>("es", 2);
	source.release::<B>("es", 1);
	pump(&mut app, |world| {
		world.resource::<State>().preparation_status() == PreparationStatus::Ready
	});
	app.update();
	assert_eq!(app.world().resource::<State>().locale(), "en");
	app.world_mut()
		.resource_mut::<State>()
		.commit_locale()
		.unwrap();
	app.update();
	assert_eq!(app.world().resource::<State>().locale(), "es");
	assert_eq!(rejected.lock().unwrap().len(), 2);
}

#[test]
fn two_providers_publish_independently_and_fixed_text_keeps_its_locale() {
	use crate::tests::TestCatalog;
	use crate::{Full, LocalizationSystems, Localized};

	type State = Localization<Root, Manual>;
	let (mut app, source) = configured();
	app.add_plugins(
		LocalizationPlugin::<TestCatalog, Full>::from_bytes([
			("ja", "ui.ftl", b"ja".as_slice()),
			("es", "ui.ftl", b"es".as_slice()),
		])
		.unwrap(),
	);

	let label = app
		.world_mut()
		.spawn((
			Text::default(),
			Localized::<Text, TestCatalog>::new(|value| Ok(value.0.clone())).with_locale("ja"),
		))
		.id();
	app.world_mut()
		.resource_mut::<State>()
		.load::<Presentation>();
	pump(&mut app, |world| {
		source.count() == 2 && world.contains_resource::<TestCatalog>()
	});
	source.release::<Hud>("en", 0);
	source.release::<Panel>("en", 0);
	pump(&mut app, |world| world.contains_resource::<Presentation>());

	app.add_systems(
		PreUpdate,
		(|state: Res<State>, hud: Res<Hud>, panel: Res<Panel>| {
			assert!(hud.0.starts_with(state.locale()));
			assert!(panel.0.starts_with(state.locale()));
		})
		.after(LocalizationSystems::Publish),
	);
	app.add_systems(
		PostUpdate,
		(move |world: &World| {
			assert_eq!(world.get::<Text>(label).unwrap().0, "ja");
		})
		.after(LocalizationSystems::Refresh),
	);

	app.world_mut().resource_mut::<State>().set_locale("es");
	app.world_mut()
		.resource_mut::<Localization<TestCatalog, Full>>()
		.set_locale("es");
	pump(&mut app, |world| {
		source.count() == 4 && world.resource::<TestCatalog>().0 == "es"
	});
	assert_eq!(app.world().resource::<State>().locale(), "en");
	source.release::<Hud>("es", 0);
	pump(&mut app, |world| {
		world
			.resource::<State>()
			.preparation_progress::<Presentation>()
			.unwrap()
			.ready
			== 1
	});
	assert_eq!(app.world().resource::<State>().locale(), "en");
	source.release::<Panel>("es", 0);
	pump(&mut app, |world| world.resource::<State>().locale() == "es");
}
