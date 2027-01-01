use crate::bevy::{ecs as bevy_ecs, prelude::*};
use crate::tests::TestCatalog;
use crate::{
	FluentScope, Full, Localization, Manual, ModuleFailure, ModuleFailureStage, ModuleStatus,
	ModuleStore, ScopeCommand,
};
use std::any::TypeId;

// Intentionally cover exactly the same paths as the root.
#[derive(Resource, Clone)]
struct Child;

impl FluentScope for Child {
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

	fn assemble(_: &ModuleStore<TestCatalog>) -> Option<Self> {
		None
	}
}

type ChildCommand = ScopeCommand<Child>;
type RootCommand = ScopeCommand<TestCatalog>;

#[test]
fn rules_are_per_world_and_per_scope_and_only_real_changes_invalidate_requests() {
	type State = Localization<TestCatalog, Manual>;
	let mut first = World::new();
	let mut other = World::new();
	first.insert_resource(State::default());
	other.insert_resource(State::default());
	first.resource_mut::<State>().requests_changed = false;
	let child = TypeId::of::<Child>();
	let root = TypeId::of::<TestCatalog>();

	first.commands().queue(ChildCommand::__primary(Some("es")));
	first.flush();
	let state = first.resource::<State>();
	assert!(state.requests_changed);
	assert_eq!(state.rules.primary(child), Some("es"));
	assert_eq!(state.rules.primary(root), None);
	assert_eq!(state.rules.revision, 1);
	assert!(state.desired().is_empty());
	assert_eq!(other.resource::<State>().rules.primary(child), None);

	first.resource_mut::<State>().requests_changed = false;
	first.commands().queue(ChildCommand::__primary(Some("es")));
	first.flush();
	let state = first.resource::<State>();
	assert!(!state.requests_changed);
	assert_eq!(state.rules.revision, 1);

	first
		.commands()
		.queue(RootCommand::__fallback(Some(Some("de"))));
	first.commands().queue(ChildCommand::__fallback(Some(None)));
	first.flush();
	let state = first.resource::<State>();
	assert!(state.requests_changed);
	assert_eq!(state.rules.fallback(root), Some(Some("de")));
	assert_eq!(state.rules.fallback(child), Some(None));
	assert_eq!(state.rules.primary(child), Some("es"));
	assert_eq!(state.rules.revision, 3);
	assert!(state.desired().is_empty());

	first.commands().queue(ChildCommand::__fallback(None));
	first.commands().queue(ChildCommand::__primary(None));
	first.flush();
	let state = first.resource::<State>();
	assert_eq!(state.rules.fallback(root), Some(Some("de")));
	assert_eq!(state.rules.fallback(child), None);
	assert_eq!(state.rules.primary(child), None);
	assert_eq!(state.rules.revision, 5);
	assert_eq!(state.locale(), "ja");
	assert!(state.desired().is_empty());
	assert_eq!(other.resource::<State>().rules.revision, 0);
}

#[test]
fn lazy_combined_command_retries_failure_and_unload_keeps_the_rule() {
	type State = Localization<TestCatalog>;
	let mut world = World::new();
	world.insert_resource(State::default());

	let load = || ChildCommand::__primary(Some("es")).load();

	world.commands().queue(load());
	world.flush();
	assert!(world.resource::<State>().desired().contains("ui.ftl"));

	let failure = ModuleFailure::new(ModuleFailureStage::Load, "missing");
	world
		.resource_mut::<State>()
		.store
		.set_status("ui.ftl", ModuleStatus::Failed(failure));
	world.commands().queue(load());
	world.flush();
	let state = world.resource::<State>();
	assert!(state.retry.contains("ui.ftl"));
	assert_eq!(state.rules.revision, 1);

	world.commands().queue(ChildCommand::__unload());
	world.flush();
	let state = world.resource::<State>();
	assert!(state.desired().is_empty());
	assert_eq!(state.rules.primary(TypeId::of::<Child>()), Some("es"));
}

#[test]
fn full_keeps_the_root_required_when_commands_change_settings_or_release_pins() {
	type State = Localization<TestCatalog, Full>;
	let mut world = World::new();
	world.insert_resource(State::default());
	world
		.commands()
		.queue(ChildCommand::__primary(Some("de")).load());
	world.commands().queue(RootCommand::__unload());
	world.flush();
	let state = world.resource::<State>();
	assert!(state.desired().contains("ui.ftl"));
	assert_eq!(state.rules.primary(TypeId::of::<Child>()), Some("de"));
}
