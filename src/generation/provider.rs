//! Register the generated catalog and its typed loaders with Bevy.
use fluent_typed_codegen::{
	Scope,
	syn::{Expr, Item, parse_quote},
};

pub(super) fn implementation(scopes: &[Scope]) -> Item {
	let modules: Vec<Expr> = scopes
		.iter()
		.filter(|scope| scope.module_path.is_some())
		.map(|scope| {
			let ty = &scope.type_path;

			parse_quote!(
				__fluent_runtime::Module::new_with_error::<#ty, _>(#ty::PATH, #ty::new)
					.with_partial::<#ty, _>(#ty::__accept, |limited| limited.report().clone())
			)
		})
		.collect();
	let registrations: Vec<Expr> = scopes
		.iter()
		.map(|scope| {
			let ty = &scope.type_path;

			if scope.accessors.is_empty() {
				return parse_quote!(__fluent_runtime::ScopeRegistration::new::<#ty>());
			}

			let parent = scopes
				.iter()
				.find(|candidate| scope.is_child_of(candidate))
				.expect("generated scope has its immediate parent");
			let parent = &parent.type_path;

			parse_quote!(__fluent_runtime::ScopeRegistration::new::<#ty>().with_parent::<#parent>())
		})
		.collect();

	parse_quote! {
		impl __fluent_runtime::FluentCatalog for Translations {
			type Locale = Locale;
			type Modules<'a> = __bevy_views::Scope0<'a>;

			fn locales() -> &'static [Locale] { Locale::iter().as_slice() }

			fn default_locale() -> Locale { Locale::default() }

			fn source_locale() -> Locale { Locale::SOURCE }

			fn modules() -> ::std::vec::Vec<__fluent_runtime::Module<Self>> { ::std::vec![#(#modules,)*] }

			fn scopes() -> ::std::vec::Vec<__fluent_runtime::ScopeRegistration<Self>> {
				::std::vec![#(#registrations,)*]
			}

			fn view(modules: &__fluent_runtime::ModuleStore<Self>) -> Self::Modules<'_> {
				__bevy_views::Scope0 { modules: Some(modules), locale: modules.locale() }
			}

			fn external_view<'a>(locale: Locale) -> ::std::option::Option<Self::Modules<'a>> {
				matches!(locale, Locale::Custom(_)).then_some(__bevy_views::Scope0 {
					modules: ::std::option::Option::None,
					locale,
				})
			}
		}
	}
}
