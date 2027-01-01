//! Generate type functions and choose the matching instance method per scope.
use fluent_typed_codegen::{
	Scope,
	syn::{Attribute, Ident, ImplItem, Item, parse_quote},
};

pub(super) fn implementations(scopes: &[Scope]) -> Vec<Item> {
	let mut items = Vec::with_capacity(scopes.len() * 2);

	for scope in scopes {
		let ty = &scope.type_path;
		let children: Vec<_> = scopes
			.iter()
			.filter(|child| {
				child.accessors.len() == scope.accessors.len() + 1
					&& child.accessors.starts_with(&scope.accessors)
			})
			.filter_map(|child| child.accessors.last())
			.collect();
		let mut methods = Vec::<ImplItem>::new();
		let mut spellings = Vec::<ImplItem>::new();

		macro_rules! command {
			($kind:ident, $normal:ident($($arg:tt)*), $make:ident($($body:tt)*), $doc:literal) => {{
				let normal: Ident = parse_quote!($normal);
				let escaped = children.contains(&&normal);
				let name = if escaped {
					Ident::new(concat!("_", stringify!($normal)), normal.span())
				} else {
					normal
				};

				let same_name: Option<Attribute> = ty.segments.last()
					.filter(|scope| scope.ident.to_string().eq_ignore_ascii_case(
						&name.to_string().replace('_', "")
					))
					.map(|_| parse_quote! {
						#[allow(
							clippy::self_named_constructors,
							reason = "Load::load and similar commands return a request, never a catalog."
						)]
					});

				spellings.push(parse_quote! {
					type $kind = __fluent_runtime::__CommandSpelling<#escaped>;
				});
				methods.push(parse_quote! {
					#same_name
					#[doc = $doc]
					pub fn #name($($arg)*) -> __fluent_runtime::ScopeCommand<Self> {
						__fluent_runtime::ScopeCommand::$make($($body)*)
					}
				});
			}};
		}

		if scope.accessors.is_empty() {
			// Root primary selection belongs to the locale controller.
			spellings.push(parse_quote!(
				type WithLocale = ();
			));
			spellings.push(parse_quote!(
				type ResetLocale = ();
			));
		} else {
			command!(
				WithLocale,
				with_locale(locale: Locale),
				__primary(::std::option::Option::Some(locale)),
				"Select a language for this scope."
			);
			command!(
				ResetLocale,
				reset_locale(),
				__primary(::std::option::Option::None),
				"Inherit the primary language from the parent."
			);
		}

		command!(
			WithFallback,
			with_fallback_locale(locale: Locale),
			__fallback(::std::option::Option::Some(::std::option::Option::Some(
				locale
			))),
			"Set a fallback language for this scope."
		);
		command!(
			WithoutFallback,
			without_fallback_locale(),
			__fallback(::std::option::Option::Some(::std::option::Option::None)),
			"Prohibit fallback at this scope."
		);
		command!(
			ResetFallback,
			reset_fallback_locale(),
			__fallback(::std::option::Option::None),
			"Restore the inherited fallback rule."
		);
		command!(
			Load,
			load(),
			__load(),
			"Request this scope or retry a failed request."
		);
		command!(
			Unload,
			unload(),
			__unload(),
			"Release the manual request without changing language settings."
		);

		items.push(parse_quote! {
			impl #ty {
				#(#methods)*
			}
		});
		items.push(parse_quote! {
			impl __fluent_runtime::ScopeCommands for #ty {
				#(#spellings)*
			}
		});
	}

	items
}
