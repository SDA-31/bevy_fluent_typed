//! World-owned consumer demand, independent of controller and catalog lifetimes.
use crate::bevy::{ecs as bevy_ecs, prelude::*};
use crate::{FluentCatalog, FluentScope, LoadingMode, Localization};
use std::{
	any::{Any, TypeId},
	collections::{BTreeSet, HashMap},
	sync::{
		Arc, Weak,
		atomic::{AtomicBool, Ordering},
	},
};

/// Lifetime token for one automatically retained scope.
/// Release and Drop are idempotent; a shared dirty flag invalidates provider unions.
pub(crate) struct Consumer {
	root: TypeId,
	view: bool,
	locale: Option<Arc<str>>,
	selected: Option<Box<dyn Any + Send + Sync>>,
	paths: &'static [&'static str],
	active: AtomicBool,
	dirty: Arc<AtomicBool>,
}

impl Consumer {
	/// Compare a binding's selection with the token's normalized locale tag.
	pub(crate) fn matches_locale<C: FluentCatalog>(&self, locale: Option<C::Locale>) -> bool {
		self.locale.as_deref() == locale.as_ref().map(AsRef::as_ref)
	}

	pub(crate) fn release(&self) {
		if self.active.swap(false, Ordering::AcqRel) {
			self.dirty.store(true, Ordering::Release);
		}
	}
}

impl Drop for Consumer {
	fn drop(&mut self) {
		self.release();
	}
}

type Selection = (TypeId, Option<Arc<str>>);

/// World-owned weak registry of active consumer tokens.
/// Cached per-provider leaf unions rebuild only after ownership changes, without
/// extending system or entity lifetimes.
#[derive(Resource, Default)]
struct Demands {
	consumers: Vec<Weak<Consumer>>,
	paths: HashMap<Selection, Arc<BTreeSet<&'static str>>>,
	bindings: HashMap<Selection, Weak<Consumer>>,
	dirty: Arc<AtomicBool>,
	revision: u64,
}

impl Demands {
	fn synchronize(&mut self) {
		if !self.dirty.swap(false, Ordering::AcqRel) {
			return;
		}

		let mut paths: HashMap<Selection, BTreeSet<&'static str>> = HashMap::new();
		self.consumers.retain(|owner| {
			let Some(owner) = owner.upgrade() else {
				return false;
			};

			if !owner.active.load(Ordering::Acquire) {
				return false;
			}

			paths
				.entry((owner.root, owner.locale.clone()))
				.or_default()
				.extend(owner.paths.iter().copied());
			true
		});
		self.paths = paths
			.into_iter()
			.map(|(root, paths)| (root, Arc::new(paths)))
			.collect();
		self.revision += 1;
	}
}

pub(crate) fn acquire<S: FluentScope>(world: &mut World) -> Arc<Consumer> {
	world.init_resource::<Demands>();
	let mut demands = world.resource_mut::<Demands>();
	let consumer = Arc::new(Consumer {
		root: TypeId::of::<S::Catalog>(),
		view: false,
		locale: None,
		selected: None,
		paths: S::module_paths(),
		active: AtomicBool::new(true),
		dirty: demands.dirty.clone(),
	});
	demands.consumers.push(Arc::downgrade(&consumer));
	demands.dirty.store(true, Ordering::Release);
	consumer
}

pub(crate) fn acquire_binding<S: FluentScope>(
	world: &mut World,
	locale: Option<<S::Catalog as FluentCatalog>::Locale>,
) -> Arc<Consumer> {
	let tag = locale.map(|selected| Arc::<str>::from(selected.as_ref()));
	let key = (TypeId::of::<S>(), tag.clone());
	world.init_resource::<Demands>();

	if let Some(consumer) = world
		.resource::<Demands>()
		.bindings
		.get(&key)
		.and_then(Weak::upgrade)
	{
		return consumer;
	}

	let mut demands = world.resource_mut::<Demands>();
	let consumer = Arc::new(Consumer {
		root: TypeId::of::<S::Catalog>(),
		view: S::SEPARATE_VIEW,
		locale: tag,
		selected: locale.map(|value| Box::new(value) as Box<dyn Any + Send + Sync>),
		paths: S::module_paths(),
		active: AtomicBool::new(true),
		dirty: demands.dirty.clone(),
	});
	demands.consumers.push(Arc::downgrade(&consumer));
	demands.bindings.insert(key, Arc::downgrade(&consumer));
	demands.dirty.store(true, Ordering::Release);
	consumer
}

pub(crate) fn synchronize<C: FluentCatalog, M: LoadingMode>(world: &mut World) {
	world.flush();

	if !M::AUTOMATIC && !M::FULL {
		return;
	}

	crate::bindings::synchronize_consumers::<C>(world);

	let Some(mut demands) = world.get_resource_mut::<Demands>() else {
		return;
	};
	demands.synchronize();
	let revision = demands.revision;
	let localization = world.resource::<Localization<C, M>>();

	if localization.automatic_revision == revision {
		return;
	}

	let paths = world
		.resource::<Demands>()
		.paths
		.get(&(TypeId::of::<C>(), None))
		.cloned()
		.unwrap_or_default();
	// Keep provider values alongside their stable tags. A new pack has no
	// index in the build-time list and does not require a global registry.
	let demands = world.resource::<Demands>();
	let mut fixed = std::collections::BTreeMap::new();
	let mut resources = BTreeSet::new();
	let mut views = BTreeSet::new();

	for owner in demands.consumers.iter().filter_map(Weak::upgrade) {
		if owner.root != TypeId::of::<C>() || !owner.active.load(Ordering::Acquire) {
			continue;
		}

		let Some(tag) = owner.locale.as_ref() else {
			if owner.view {
				views.extend(owner.paths.iter().copied());
			} else {
				resources.extend(owner.paths.iter().copied());
			}
			continue;
		};
		let Some(locale) = owner
			.selected
			.as_ref()
			.and_then(|value| value.downcast_ref::<C::Locale>())
		else {
			continue;
		};

		if let Some(paths) = demands.paths.get(&(owner.root, Some(tag.clone()))) {
			fixed.insert(tag.clone(), (*locale, paths.clone()));
		}
	}

	let mut localization = world.resource_mut::<Localization<C, M>>();
	if localization.following_views != views || localization.following_resources != resources {
		localization.following_views = views;
		localization.following_resources = resources;
		localization.requests_changed = true;
		localization.fixed_dirty = true;
	}
	localization.set_automatic(paths, revision);
	localization.set_fixed_automatic(fixed.into_values());
}
