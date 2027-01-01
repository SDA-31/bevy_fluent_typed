//! World-owned consumer demand, independent of controller and catalog lifetimes.
use crate::bevy::{ecs as bevy_ecs, prelude::*};
use crate::state::BindingOwner;
use crate::{FluentCatalog, FluentScope, LoadingMode, Localization};
use std::{
	any::{Any, TypeId},
	collections::{BTreeSet, HashMap},
	sync::{
		Arc, Weak,
		atomic::{AtomicBool, Ordering},
	},
};

/// Preserve the identity of the requesting scope and its language policy until
/// preparation and fallback have been resolved. Only physical reads are merged.
pub(crate) struct Consumer {
	root: TypeId,
	binding: Option<Box<dyn Any + Send + Sync>>,
	paths: &'static [&'static str],
	active: AtomicBool,
	dirty: Arc<AtomicBool>,
}

impl Consumer {
	pub(crate) fn matches_locale<C: FluentCatalog>(
		&self,
		locale: Option<C::Locale>,
		fallback: Option<Option<C::Locale>>,
	) -> bool {
		self.binding
			.as_ref()
			.and_then(|owner| owner.downcast_ref::<BindingOwner<C::Locale>>())
			.is_some_and(|owner| owner.locale == locale && owner.fallback == fallback)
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

#[derive(PartialEq, Eq, Hash)]
struct Selection {
	scope: TypeId,
	locale: Option<Arc<str>>,
	fallback: Option<Option<Arc<str>>>,
}

#[derive(Resource, Default)]
struct Demands {
	consumers: Vec<Weak<Consumer>>,
	bindings: HashMap<Selection, Weak<Consumer>>,
	dirty: Arc<AtomicBool>,
	revision: u64,
}

impl Demands {
	fn synchronize(&mut self) {
		if !self.dirty.swap(false, Ordering::AcqRel) {
			return;
		}

		self.consumers.retain(|owner| {
			owner
				.upgrade()
				.is_some_and(|owner| owner.active.load(Ordering::Acquire))
		});
		self.bindings.retain(|_, owner| owner.strong_count() != 0);
		self.revision = self.revision.wrapping_add(1);
	}

	fn acquire<S: FluentScope>(
		&mut self,
		binding: Option<Box<dyn Any + Send + Sync>>,
	) -> Arc<Consumer> {
		let consumer = Arc::new(Consumer {
			root: TypeId::of::<S::Catalog>(),
			binding,
			paths: S::module_paths(),
			active: AtomicBool::new(true),
			dirty: self.dirty.clone(),
		});
		self.consumers.push(Arc::downgrade(&consumer));
		self.dirty.store(true, Ordering::Release);
		consumer
	}
}

pub(crate) fn acquire<S: FluentScope>(world: &mut World) -> Arc<Consumer> {
	world.init_resource::<Demands>();
	world.resource_mut::<Demands>().acquire::<S>(None)
}

type Locale<S> = <<S as FluentScope>::Catalog as FluentCatalog>::Locale;

pub(crate) fn acquire_binding<S: FluentScope>(
	world: &mut World,
	locale: Option<Locale<S>>,
	fallback: Option<Option<Locale<S>>>,
) -> Arc<Consumer> {
	let tag = |lang: Locale<S>| Arc::<str>::from(lang.as_ref());
	let key = Selection {
		scope: TypeId::of::<S>(),
		locale: locale.map(tag),
		fallback: fallback.map(|rule| rule.map(tag)),
	};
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
	let owner = BindingOwner {
		scope: key.scope,
		paths: S::module_paths(),
		locale,
		fallback,
	};
	let consumer = demands.acquire::<S>(Some(Box::new(owner)));
	demands.bindings.insert(key, Arc::downgrade(&consumer));
	consumer
}

pub(crate) fn synchronize<C: FluentCatalog, M: LoadingMode>(world: &mut World) {
	world.flush();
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

	let mut selectors = Vec::new();
	let mut resources = BTreeSet::new();
	let mut automatic = BTreeSet::new();

	for owner in world
		.resource::<Demands>()
		.consumers
		.iter()
		.filter_map(Weak::upgrade)
	{
		if owner.root != TypeId::of::<C>() || !owner.active.load(Ordering::Acquire) {
			continue;
		}

		if let Some(binding) = owner
			.binding
			.as_ref()
			.and_then(|value| value.downcast_ref::<BindingOwner<C::Locale>>())
		{
			selectors.push(*binding);

			if M::AUTOMATIC && binding.locale.is_none() {
				automatic.extend(binding.paths.iter().copied());
			}
		} else if M::AUTOMATIC {
			resources.extend(owner.paths.iter().copied());
			automatic.extend(owner.paths.iter().copied());
		}
	}

	let mut state = world.resource_mut::<Localization<C, M>>();

	if state.bindings != selectors || state.following_resources != resources {
		state.bindings = selectors;
		state.following_resources = resources;
		state.requests_changed = true;
		state.fixed_dirty = true;
		state.views_changed = true;
	}

	state.set_automatic(Arc::new(automatic), revision);
}
