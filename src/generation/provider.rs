//! Root provider descriptors and file-source contracts, without FTL payloads.
use fluent_typed_codegen::{
	Scope,
	syn::{Expr, Item, parse_quote},
};

pub(super) fn manifest() -> Item {
	parse_quote! {
		/// Use the file-source contract configured in this application's build metadata.
		///
		/// The plugin maps the package translation directory to Bevy's asset root.
		/// This helper reads no files and includes no FTL bytes. For another storage
		/// layout, pass an explicit LocalizationManifest to the plugin.
		pub fn manifest() -> __fluent_runtime::LocalizationManifest {
			let config = __fluent_runtime::CatalogConfig {
					translations_directory: TRANSLATIONS_DIRECTORY.into(),
					source_language: SOURCE_LANGUAGE.into(),
					default_language: DEFAULT_LANGUAGE.into(),
				};
			__fluent_runtime::LocalizationManifest::from_package(config, MANIFEST_PATH)
				.expect("build-validated catalog path")
		}
	}
}

pub(super) fn implementation(scopes: &[Scope]) -> Item {
	let modules: Vec<Expr> = scopes
		.iter()
		.filter_map(|scope| {
			let path = scope.module_path.as_deref()?;
			let ty = &scope.type_path;
			Some(parse_quote!(
				__fluent_runtime::Module::new_with_error::<#ty, _>(#path, #ty::new)
					.with_partial::<#ty, _>(#ty::__accept, |limited| limited.report().clone())
			))
		})
		.collect();
	let registrations: Vec<Expr> = scopes
		.iter()
		.map(|scope| {
			let ty = &scope.type_path;
			let Some((_, ancestors)) = scope.accessors.split_last() else {
				return parse_quote!(__fluent_runtime::ScopeRegistration::new::<#ty>());
			};
			let parent = scopes
				.iter()
				.find(|candidate| {
					candidate.module_path.is_none() && candidate.accessors == ancestors
				})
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

			fn default_locale() -> Locale { DEFAULT_LANGUAGE.parse().expect("build-validated default locale") }

			fn source_locale() -> Locale { SOURCE_LANGUAGE.parse().expect("build-validated source locale") }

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
