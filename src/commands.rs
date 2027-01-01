//! World-local language settings and queued scope requests.
use crate::bevy::prelude::{Command, World};
use crate::{FluentCatalog, FluentScope, Full, Lazy, LoadingMode, Localization, Manual};
use std::{any::TypeId, collections::HashMap};

type Locale<S> = <<S as FluentScope>::Catalog as FluentCatalog>::Locale;

/// Rules are attached to a nominal scope even if it and its parent cover identical paths.
#[derive(Clone)]
pub(crate) struct ScopeRules<L> {
	primary: HashMap<TypeId, L>,
	fallback: HashMap<TypeId, Option<L>>,
	pub(crate) revision: u64,
}

impl<L> Default for ScopeRules<L> {
	fn default() -> Self {
		Self {
			primary: HashMap::new(),
			fallback: HashMap::new(),
			revision: 0,
		}
	}
}

impl<L: Copy + Eq> ScopeRules<L> {
	pub(crate) fn primary(&self, scope: TypeId) -> Option<L> {
		self.primary.get(&scope).copied()
	}

	/// Absence inherits, a stored None prohibits fallback, and Some(locale) selects it.
	pub(crate) fn fallback(&self, scope: TypeId) -> Option<Option<L>> {
		self.fallback.get(&scope).copied()
	}

	fn update(&mut self, scope: TypeId, rule: Rule<L>) -> bool {
		match rule {
			Rule::Primary(next) if self.primary(scope) != next => {
				set(&mut self.primary, scope, next)
			}
			Rule::Fallback(next) if self.fallback(scope) != next => {
				set(&mut self.fallback, scope, next)
			}
			_ => return false,
		}

		self.revision = self.revision.wrapping_add(1);
		true
	}
}

fn set<T>(rules: &mut HashMap<TypeId, T>, scope: TypeId, value: Option<T>) {
	if let Some(value) = value {
		rules.insert(scope, value);
	} else {
		rules.remove(&scope);
	}
}

enum Rule<L> {
	Primary(Option<L>),
	Fallback(Option<Option<L>>),
}

enum Request {
	Load,
	Unload,
}

/// An owned command for one catalog scope in the receiving Bevy world.
///
/// Queue the result of a generated function such as `Hud::with_locale(fr)`
/// or an instance method from [`ScopeCommands`]. The command does not keep
/// the snapshot or the entity that produced it alive.
#[must_use = "queue the scope command with commands.queue(...)"]
pub struct ScopeCommand<S: FluentScope> {
	rule: Option<Rule<Locale<S>>>,
	request: Option<Request>,
}

impl<S: FluentScope> ScopeCommand<S> {
	/// Apply the language choice first and retain this scope with one manual pin.
	/// This is the same pin as the controller’s `load` method.
	/// Repeating this command retries a failed request.
	pub fn load(mut self) -> Self {
		self.request = Some(Request::Load);
		self
	}

	#[doc(hidden)]
	pub fn __primary(locale: Option<Locale<S>>) -> Self {
		Self::setting(Rule::Primary(locale), locale)
	}

	#[doc(hidden)]
	pub fn __fallback(locale: Option<Option<Locale<S>>>) -> Self {
		Self::setting(Rule::Fallback(locale), locale.flatten())
	}

	fn setting(rule: Rule<Locale<S>>, locale: Option<Locale<S>>) -> Self {
		if let Some(locale) = locale {
			assert!(
				S::Catalog::accepts_locale(locale),
				"locale must belong to the provider"
			);
		}

		Self {
			rule: Some(rule),
			request: None,
		}
	}

	#[doc(hidden)]
	pub fn __load() -> Self {
		Self {
			rule: None,
			request: Some(Request::Load),
		}
	}

	#[doc(hidden)]
	pub fn __unload() -> Self {
		Self {
			rule: None,
			request: Some(Request::Unload),
		}
	}

	fn configure<M: LoadingMode>(self, state: &mut Localization<S::Catalog, M>) -> Option<Request> {
		if let Some(rule) = self.rule
			&& state.rules.update(TypeId::of::<S>(), rule)
		{
			state.requests_changed = true;
			state.views_changed = true;
			state.fixed_dirty = true;
		}

		self.request
	}
}

impl<S: FluentScope> Command for ScopeCommand<S> {
	#[cfg(any(feature = "bevy-0-19", feature = "bevy-0-20"))]
	type Out = ();

	fn apply(self, world: &mut World) {
		// The plugin allows a single loading mode per root in this world.
		if let Some(mut state) = world.get_resource_mut::<Localization<S::Catalog, Lazy>>() {
			match self.configure(&mut state) {
				Some(Request::Load) => state.load::<S>(),
				Some(Request::Unload) => state.unload::<S>(),
				None => {}
			}
		} else if let Some(mut state) = world.get_resource_mut::<Localization<S::Catalog, Manual>>()
		{
			match self.configure(&mut state) {
				Some(Request::Load) => state.load::<S>(),
				Some(Request::Unload) => state.unload::<S>(),
				None => {}
			}
		} else {
			// Full always owns the complete root, independently of explicit pins.
			let mut state = world.resource_mut::<Localization<S::Catalog, Full>>();
			let _ = self.configure(&mut state);
		}
	}
}

/// Generated spelling of one instance method, based on direct child names.
#[doc(hidden)]
pub struct CommandSpelling<const ESCAPED: bool>;

macro_rules! instance_method {
	($kind:ident, $normal:ident, $escaped:ident, $description:literal, ($($arg:ident),*) => $command:expr) => {
		#[doc(hidden)]
		type $kind;

		#[doc = $description]
		fn $normal(&self, $($arg: Locale<Self>),*) -> ScopeCommand<Self>
		where
			Self: ScopeCommands<$kind = CommandSpelling<false>>,
		{
			$command
		}

		#[doc = $description]
		#[doc = "This spelling is available only when a direct child uses the unprefixed name."]
		fn $escaped(&self, $($arg: Locale<Self>),*) -> ScopeCommand<Self>
		where
			Self: ScopeCommands<$kind = CommandSpelling<true>>,
		{
			$command
		}
	};
}

/// Queue commands through a loaded instance of a generated scope.
///
/// The equivalent functions on the scope type also work before loading.
/// If a child uses the name `load`, the accessor remains `inventory.load()`
/// and the command becomes `inventory._load()` on that scope alone.
/// The root's primary locale is controlled by [`Localization::set_locale`].
pub trait ScopeCommands: FluentScope {
	instance_method!(
		WithLocale, with_locale, _with_locale,
		"Select a language for this group or leaf.",
		(locale) => ScopeCommand::__primary(Some(locale))
	);

	instance_method!(
		ResetLocale, reset_locale, _reset_locale,
		"Inherit the primary language from the nearest configured parent.",
		() => ScopeCommand::__primary(None)
	);

	instance_method!(
		WithFallback, with_fallback_locale, _with_fallback_locale,
		"Set a fallback language for this scope.",
		(locale) => ScopeCommand::__fallback(Some(Some(locale)))
	);

	instance_method!(
		WithoutFallback, without_fallback_locale, _without_fallback_locale,
		"Prohibit fallback at this scope.",
		() => ScopeCommand::__fallback(Some(None))
	);

	instance_method!(
		ResetFallback, reset_fallback_locale, _reset_fallback_locale,
		"Inherit the fallback rule from the parent.",
		() => ScopeCommand::__fallback(None)
	);

	instance_method!(
		Load, load, _load,
		"Request this scope or retry a failed request.",
		() => ScopeCommand::__load()
	);

	instance_method!(
		Unload, unload, _unload,
		"Release the manual request without changing language settings.",
		() => ScopeCommand::__unload()
	);
}
