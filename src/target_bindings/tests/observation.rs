//! Adapter observations follow Bevy's component tick aging without acknowledging other writes.
use super::state::State;
use crate::bevy::{
	ecs::{self as bevy_ecs, change_detection::MAX_CHANGE_AGE},
	prelude::{Component, DetectChanges, DetectChangesMut, Entity, EntityWorldMut, Mut, World},
};
use crate::bindings::Binding;
use crate::cache_policy::ProviderCachePolicy;
use crate::compatibility::Tick;
use crate::state::LocaleSnapshots;
use crate::tests::TestCatalog;
use crate::{
	CachePolicy, LocalizationTarget, LocalizationUpdate, Localized, TargetItem, TargetReadItem,
	UpdateResult,
};
use std::sync::{
	Arc,
	atomic::{AtomicUsize, Ordering},
};

#[derive(Component, Default)]
struct Caption<const DIRECT: bool>(String);

impl<const DIRECT: bool> LocalizationTarget for Caption<DIRECT> {
	type Data = Mut<'static, Self>;
	type Filter = ();

	fn needs_update(data: &TargetItem<'_, '_, Self>, update: &LocalizationUpdate<'_>) -> bool {
		update.is_changed() || update.component_changed(data)
	}

	fn update(
		target: TargetItem<'_, '_, Self>,
		update: &mut LocalizationUpdate<'_>,
	) -> UpdateResult {
		if !DIRECT {
			return UpdateResult::Deferred;
		}

		update.set_text(target.map_unchanged(|target| &mut target.0));
		UpdateResult::Done
	}

	fn apply(entity: &mut EntityWorldMut<'_>, update: &mut LocalizationUpdate<'_>) {
		let Some(target) = entity.get_mut::<Self>() else {
			return;
		};

		if !update.is_changed() && !update.component_changed(&target) {
			return;
		}

		update.set_text(target.map_unchanged(|target| &mut target.0));
	}

	fn matches(target: TargetReadItem<'_, '_, Self>, text: &str) -> bool {
		target.0 == text
	}
}

fn scene<const DIRECT: bool>(policy: CachePolicy) -> (World, Entity, Arc<AtomicUsize>) {
	let mut world = World::new();
	world.insert_resource(ProviderCachePolicy::<TestCatalog>::new(policy));
	let scope: crate::catalog::SharedScope = Arc::new(TestCatalog("translated".into()));
	LocaleSnapshots::<TestCatalog>::publish(&mut world, "es", Some(&scope));
	let calls = Arc::new(AtomicUsize::new(0));
	let observed = calls.clone();
	let owner = world
		.spawn((
			Caption::<DIRECT>::default(),
			Localized::<Caption<DIRECT>, TestCatalog>::new(move |scope| {
				observed.fetch_add(1, Ordering::Relaxed);
				Ok(scope.0.clone())
			})
			.with_locale("es"),
		))
		.id();
	world.flush();
	<Localized<Caption<DIRECT>, TestCatalog> as Binding>::refresh(&mut world);
	assert_eq!(world.get::<Caption<DIRECT>>(owner).unwrap().0, "translated");
	assert_eq!(calls.load(Ordering::Relaxed), 1);
	(world, owner, calls)
}

fn repair_after_tick_aging<const DIRECT: bool>(policy: CachePolicy) {
	let (mut world, owner, calls) = scene::<DIRECT>(policy);
	let observed = world
		.entity(owner)
		.get_ref::<State<TestCatalog, Caption<DIRECT>>>()
		.unwrap()
		.last_changed()
		.get();
	let now = world.change_tick().get();
	// Emulate the component tick produced by Bevy's periodic aging after a full
	// counter cycle, without advancing the test World billions of times.
	world
		.get_mut::<State<TestCatalog, Caption<DIRECT>>>(owner)
		.unwrap()
		.set_last_changed(Tick::new(now.wrapping_sub(MAX_CHANGE_AGE)));
	let mut target = world.get_mut::<Caption<DIRECT>>(owner).unwrap();
	target.0 = "application edit".into();
	// This edit is newer in absolute time, but its raw u32 tick precedes the
	// original observation. An unaged observation would incorrectly skip it.
	target.set_last_changed(Tick::new(observed.wrapping_sub(1)));
	<Localized<Caption<DIRECT>, TestCatalog> as Binding>::refresh(&mut world);
	assert_eq!(world.get::<Caption<DIRECT>>(owner).unwrap().0, "translated");
	let repaired_calls = 1 + usize::from(matches!(policy, CachePolicy::None));
	assert_eq!(calls.load(Ordering::Relaxed), repaired_calls);
	<Localized<Caption<DIRECT>, TestCatalog> as Binding>::refresh(&mut world);
	assert_eq!(calls.load(Ordering::Relaxed), repaired_calls);
}

#[test]
fn fixed_bindings_repair_edits_after_observation_ticks_age_and_wrap() {
	for policy in [CachePolicy::Rendered, CachePolicy::None] {
		repair_after_tick_aging::<true>(policy);
		repair_after_tick_aging::<false>(policy);
	}
}

fn synchronize_without_acknowledging_edits<const DIRECT: bool>(policy: CachePolicy) {
	let (mut world, owner, calls) = scene::<DIRECT>(policy);
	let observed = world
		.entity(owner)
		.get_ref::<State<TestCatalog, Caption<DIRECT>>>()
		.unwrap()
		.last_changed();
	world.increment_change_tick();
	world.get_mut::<Caption<DIRECT>>(owner).unwrap().0 = "application edit".into();
	<Localized<Caption<DIRECT>, TestCatalog> as Binding>::synchronize_consumers(&mut world);
	assert_eq!(
		world
			.entity(owner)
			.get_ref::<State<TestCatalog, Caption<DIRECT>>>()
			.unwrap()
			.last_changed(),
		observed
	);
	<Localized<Caption<DIRECT>, TestCatalog> as Binding>::refresh(&mut world);
	assert_eq!(world.get::<Caption<DIRECT>>(owner).unwrap().0, "translated");
	assert_eq!(
		calls.load(Ordering::Relaxed),
		1 + usize::from(matches!(policy, CachePolicy::None))
	);
}

#[test]
fn demand_synchronization_does_not_acknowledge_target_edits() {
	for policy in [CachePolicy::Rendered, CachePolicy::None] {
		synchronize_without_acknowledging_edits::<true>(policy);
		synchronize_without_acknowledging_edits::<false>(policy);
	}
}

#[derive(crate::bevy::prelude::Resource, Default)]
struct Failures(Vec<crate::BindingFailed<TestCatalog>>);

fn collect(
	mut reader: crate::BindingFailedReader<TestCatalog>,
	mut events: crate::bevy::prelude::ResMut<Failures>,
) {
	events.0.extend(reader.read().cloned());
}

#[test]
fn a_repeated_failure_has_one_notification_until_the_call_site_changes() {
	use crate::bevy::prelude::{App, MinimalPlugins, Update};
	use crate::{BindingStatus, LocalizationPlugin, fluent_typed::L10nError, tests::pump};

	for policy in [CachePolicy::Rendered, CachePolicy::None] {
		let mut app = App::new();
		let plugin = LocalizationPlugin::<TestCatalog>::from_loader(|lang, _| {
			std::future::ready(Ok::<_, String>(lang.as_bytes().to_vec()))
		})
		.with_cache_policy(policy);
		app.add_plugins((MinimalPlugins, plugin))
			.init_resource::<Failures>()
			.add_systems(Update, collect);

		type Label = Localized<Caption<false>, TestCatalog>;
		let label = |key: &'static str| {
			Label::new(move |_| Err(L10nError::MessageNotFound { id: key.to_owned() }.into()))
				.with_locale("es")
				.with_default_fallback()
				.with_placeholder("pending")
		};

		let owner = app
			.world_mut()
			.spawn((Caption::<false>("10".into()), label("ammo")))
			.id();
		app.update();
		assert_eq!(
			app.world().get::<Caption<false>>(owner).unwrap().0,
			"pending"
		);

		pump(&mut app, |world| !world.resource::<Failures>().0.is_empty());
		let first = &app.world().resource::<Failures>().0[0];
		let current = app.world().get::<Label>(owner).unwrap();
		assert_eq!(current.requested_locale(), Some("es"));
		let BindingStatus::Failed { failures } = current.status() else {
			panic!("expected two failures")
		};
		assert_eq!(failures.len(), 2);
		assert_eq!(failures[0].locale(), "es");
		assert_eq!(failures[1].locale(), "ja");
		assert!(std::ptr::eq(failures, first.failures.as_ref()));
		assert_eq!(first.entity, owner);
		assert!(failures.iter().all(|e| e.l10n_error().is_some()));

		app.world_mut().entity_mut(owner).insert(label("ammo"));
		for _ in 0..4 {
			app.update();
		}

		assert_eq!(app.world().resource::<Failures>().0.len(), 1);
		app.world_mut().entity_mut(owner).insert(label("settings"));
		pump(&mut app, |world| world.resource::<Failures>().0.len() == 2);
		assert_eq!(
			app.world().get::<Caption<false>>(owner).unwrap().0,
			"pending"
		);

		app.world_mut()
			.entity_mut(owner)
			.insert(Label::new(|_| Ok("0".into())));
		pump(&mut app, |world| {
			world.get::<Caption<false>>(owner).unwrap().0 == "0"
		});
		assert!(matches!(
			app.world().get::<Label>(owner).unwrap().status(),
			BindingStatus::Ready {
				locale: "ja",
				fallback_cause: None
			}
		));
		assert_eq!(app.world().resource::<Failures>().0.len(), 2);
	}
}

#[test]
fn one_hundred_live_failures_notify_once_each_and_recover_in_two_steps() {
	use crate::bevy::prelude::{App, Last, MinimalPlugins, Text};
	use crate::{LocalizationPlugin, binding_summary, fluent_typed::L10nError, tests::pump};
	use std::collections::HashSet;

	type Label = Localized<Text, TestCatalog>;

	for policy in [CachePolicy::Rendered, CachePolicy::None] {
		let mut app = App::new();
		let plugin = LocalizationPlugin::<TestCatalog>::from_loader(|lang, _| {
			std::future::ready(Ok::<_, String>(lang.as_bytes().to_vec()))
		})
		.with_cache_policy(policy);
		app.add_plugins((MinimalPlugins, plugin))
			.init_resource::<Failures>()
			.add_systems(Last, collect);

		let missing = || {
			Label::new(|catalog| {
				if catalog.0 == "es" {
					return Ok("Ajustes".into());
				}

				Err(L10nError::MessageNotFound {
					id: "settings".into(),
				}
				.into())
			})
			.with_placeholder("—")
		};

		let ids: Vec<_> = (0..100)
			.map(|_| app.world_mut().spawn((Text::default(), missing())).id())
			.collect();

		let group_sizes = |world: &World| {
			let summary =
				binding_summary(ids.iter().map(|&id| (id, world.get::<Label>(id).unwrap())));
			summary
				.groups
				.iter()
				.map(|group| group.entities.len())
				.collect::<Vec<_>>()
		};

		pump(&mut app, |world| {
			world.resource::<Failures>().0.len() >= ids.len()
		});
		assert_eq!(group_sizes(app.world()), [100]);
		let failures = &app.world().resource::<Failures>().0;
		let notified: HashSet<_> = failures.iter().map(|event| event.entity).collect();
		assert_eq!(notified, ids.iter().copied().collect());

		for _ in 0..10 {
			app.update();
		}

		assert_eq!(app.world().resource::<Failures>().0.len(), ids.len());

		for &id in &ids[..70] {
			app.world_mut()
				.entity_mut(id)
				.insert(missing().with_fallback_locale("es"));
		}

		pump(&mut app, |world| group_sizes(world) == [70, 30]);

		for &id in &ids {
			app.world_mut()
				.entity_mut(id)
				.insert(Label::new(|_| Ok("Ajustes".into())));
		}

		app.update();
		assert!(group_sizes(app.world()).is_empty());
		assert_eq!(app.world().resource::<Failures>().0.len(), ids.len());
		assert!(
			ids.iter()
				.all(|&id| app.world().get::<Text>(id).unwrap().0 == "Ajustes")
		);
	}
}
