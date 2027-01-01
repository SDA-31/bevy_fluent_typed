//! Give the generated language bundle a Bevy resource and one loadable scope.
use bevy_fluent_typed::bevy::{
	ecs as bevy_ecs,
	prelude::{Deref, Resource},
};
use bevy_fluent_typed::fluent_typed::L10nError;
use bevy_fluent_typed::{FluentCatalog, FluentScope, Module, ModuleStore, ScopeRegistration};
use std::sync::Arc;

// fluent-typed emits a manual Default implementation for L10n.
#[allow(clippy::derivable_impls)]
mod generated {
	use bevy_fluent_typed::fluent_typed;

	include!(concat!(env!("OUT_DIR"), "/l10n.rs"));

	// Keep the handwritten call in sync with the generated method's argument type.
	const _: fn(&L10nLanguage, String) -> String = L10nLanguage::msg_hello;

	// This upstream generator unwraps the result of msg_hello. Keep the fallible
	// adapter next to the include, where it can borrow the same private bundle.
	impl L10nLanguage {
		pub(crate) fn try_hello(&self, name: &str) -> Result<String, L10nError> {
			let mut args = FluentArgs::new();
			args.set("name", name);

			self.0.msg("hello", Some(args))
		}
	}
}

pub(super) use generated::L10n;
use generated::L10nLanguage;

// Clones share the parsed bundle. Deref exposes every generated message method.
#[derive(Resource, Clone, Deref)]
pub(super) struct Texts(Arc<L10nLanguage>);

impl Texts {
	pub(super) const PATH: &str = "ui/greeting.ftl";

	pub(super) fn parse(locale: L10n, bytes: Vec<u8>) -> Result<Self, L10nError> {
		let language = L10nLanguage::new_external(locale, bytes)?;
		Ok(Self(Arc::new(language)))
	}
}

// The binding requests Texts. Its only file already parses into that exact type.
impl FluentScope for Texts {
	type Catalog = Self;
	type Limited = Self;
	type Checked<'a> = &'a Self;

	fn checked(&self) -> Self::Checked<'_> {
		self
	}

	fn checked_limited(value: &Self::Limited) -> Self::Checked<'_> {
		value
	}

	fn limit(&self) -> Self::Limited {
		self.clone()
	}

	fn module_paths() -> &'static [&'static str] {
		&[Self::PATH]
	}

	fn assemble(modules: &ModuleStore<Self>) -> Option<Self> {
		modules.get::<Self>().ok().cloned()
	}
}

// Tell the plugin which languages exist and which parser handles each file.
impl FluentCatalog for Texts {
	type Locale = L10n;
	type Modules<'a> = &'a ModuleStore<Self>;

	fn locales() -> &'static [Self::Locale] {
		L10n::iter().as_slice()
	}

	fn default_locale() -> Self::Locale {
		L10n::default()
	}

	fn modules() -> Vec<Module<Self>> {
		vec![Module::new_with_error::<Self, _>(Self::PATH, Self::parse)]
	}

	fn scopes() -> Vec<ScopeRegistration<Self>> {
		vec![ScopeRegistration::new::<Self>()]
	}

	fn view(modules: &ModuleStore<Self>) -> Self::Modules<'_> {
		modules
	}
}
