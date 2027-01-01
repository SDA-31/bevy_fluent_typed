use super::{Binding, BindingRegistry, dispatch_phase, entry};
use crate::bevy::{
	ecs as bevy_ecs,
	prelude::{Component, Resource, World},
};
use crate::{
	FluentCatalog, FluentScope, Module, ModuleStore, ScopeRegistration, TargetUpdatePhase,
};
use std::{any::TypeId, sync::Arc};

#[derive(Resource, Clone)]
struct Catalog;

impl FluentScope for Catalog {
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
		&[]
	}

	fn assemble(_: &ModuleStore<Self>) -> Option<Self> {
		Some(Self)
	}
}

impl FluentCatalog for Catalog {
	type Locale = &'static str;
	type Modules<'a> = ();

	fn locales() -> &'static [Self::Locale] {
		&["en"]
	}

	fn default_locale() -> Self::Locale {
		"en"
	}

	fn modules() -> Vec<Module<Self>> {
		vec![]
	}

	fn scopes() -> Vec<ScopeRegistration<Self>> {
		vec![ScopeRegistration::new::<Self>()]
	}

	fn view(_: &ModuleStore<Self>) -> Self::Modules<'_> {}
}

#[derive(Component)]
struct RemovesSibling;

#[derive(Component)]
struct RemovedSibling;

#[derive(Resource, Default)]
struct RemovedJobRuns(usize);

impl Binding for RemovesSibling {
	type Scope = Catalog;

	fn refresh(world: &mut World) {
		world
			.resource_mut::<BindingRegistry>()
			.entries
			.remove(&TypeId::of::<RemovedSibling>());
	}

	fn unregister(_: &mut World) {}
}

impl Binding for RemovedSibling {
	type Scope = Catalog;

	fn refresh(world: &mut World) {
		world.resource_mut::<RemovedJobRuns>().0 += 1;
	}

	fn unregister(_: &mut World) {}
}

#[test]
fn removed_jobs_are_not_run_from_an_earlier_dispatch_snapshot() {
	let mut world = World::new();
	world.init_resource::<BindingRegistry>();
	world.init_resource::<RemovedJobRuns>();
	let mut first = entry::<RemovesSibling>();
	first.users = 1;
	let mut second = entry::<RemovedSibling>();
	second.users = 1;
	let mut registry = world.resource_mut::<BindingRegistry>();
	registry.enabled.insert(TypeId::of::<Catalog>());
	registry
		.entries
		.insert(TypeId::of::<RemovesSibling>(), first);
	registry
		.entries
		.insert(TypeId::of::<RemovedSibling>(), second);
	registry.active = Arc::from([
		super::ActiveBinding {
			key: TypeId::of::<RemovesSibling>(),
			phase: TargetUpdatePhase::BeforeLayout,
			refresh: RemovesSibling::refresh,
			root: TypeId::of::<Catalog>(),
			synchronize_consumers: |_| {},
		},
		super::ActiveBinding {
			key: TypeId::of::<RemovedSibling>(),
			phase: TargetUpdatePhase::BeforeLayout,
			refresh: RemovedSibling::refresh,
			root: TypeId::of::<Catalog>(),
			synchronize_consumers: |_| {},
		},
	]);
	dispatch_phase(&mut world, TargetUpdatePhase::BeforeLayout);
	assert_eq!(world.resource::<RemovedJobRuns>().0, 0);
}

#[test]
fn passive_observer_follows_two_independent_owners_without_retaining_the_catalog() {
	use crate::bevy::prelude::{App, MinimalPlugins, ResMut, Text, Update};
	use crate::tests::{TestCatalog, pump};
	use crate::{Localization, LocalizationPlugin, Localized, PassiveCatalog};
	use std::sync::atomic::{AtomicUsize, Ordering};

	#[derive(Resource, Default)]
	struct Observed(Vec<Option<String>>);

	let reads = Arc::new(AtomicUsize::new(0));
	let requests = reads.clone();
	let plugin = LocalizationPlugin::<TestCatalog>::from_loader(move |locale, _| {
		requests.fetch_add(1, Ordering::Relaxed);
		std::future::ready(Ok::<_, String>(locale.as_bytes().to_vec()))
	});
	let mut app = App::new();
	app.add_plugins((MinimalPlugins, plugin))
		.init_resource::<Observed>()
		.add_systems(
			Update,
			|catalog: Option<PassiveCatalog<TestCatalog>>, mut seen: ResMut<Observed>| {
				let current = catalog.map(|scope| scope.0.clone());

				if seen.0.last() != Some(&current) {
					seen.0.push(current);
				}
			},
		);

	app.update();
	assert_eq!(reads.load(Ordering::Relaxed), 0);
	assert_eq!(app.world().resource::<Observed>().0, [None]);

	let lease = app
		.world_mut()
		.resource_mut::<Localization<TestCatalog>>()
		.hold::<TestCatalog>();
	let label = app
		.world_mut()
		.spawn((
			Text::default(),
			Localized::<Text, TestCatalog>::new(|catalog| Ok(catalog.0.clone())),
		))
		.id();
	pump(&mut app, |world| world.resource::<Observed>().0.len() == 2);

	drop(lease);
	app.update();
	assert!(app.world().contains_resource::<TestCatalog>());
	assert_eq!(app.world().get::<Text>(label).unwrap().0, "ja");

	app.world_mut().despawn(label);
	app.update();
	assert_eq!(
		app.world().resource::<Observed>().0,
		[None, Some("ja".to_owned()), None]
	);
	assert_eq!(reads.load(Ordering::Relaxed), 1);
	assert!(!app.world().contains_resource::<TestCatalog>());
}
