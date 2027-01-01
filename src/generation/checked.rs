//! Borrow either snapshot without exposing a path back to unchecked calls.
use fluent_typed_codegen::{
	Attribute, CatalogSchema, Message, Method, Module, Scope,
	syn::{Expr, ImplItemFn, Item, Type, parse_quote},
};

pub(super) fn implementation(schema: &CatalogSchema<'_>) -> Item {
	let scopes = schema.scopes().iter().map(|scope| {
		let ty = &scope.type_path;
		let calls = if let Some(path) = &scope.module_path {
			let leaf = schema
				.modules()
				.find(|leaf| leaf.path() == path)
				.expect("every leaf has a verified schema");

			methods(leaf)
		} else {
			super::scopes::children(schema.scopes(), scope)
				.map(child)
				.collect()
		};

		let item: Item = parse_quote! {
			impl<'scope> Checked<'scope, super::#ty> {
				/// Language selected for this scope. A child can have its own locale.
				pub fn locale(&self) -> super::Locale {
					match self.0 {
						Source::Full(scope) => scope.locale(),
						Source::Limited(scope) => scope.locale(),
					}
				}

				#(#calls)*
			}
		};

		item
	});

	parse_quote! {
		#[doc(hidden)]
		pub mod __bevy_checked {
			// Verified signatures refer to these types only in some catalogs.
			#[allow(unused_imports)]
			use super::fluent_typed::prelude::{FluentNumber, FluentValue};

			enum Source<'scope, S: super::__PartialScope> {
				Full(&'scope S),
				Limited(&'scope super::Partial<S>),
			}

			/// Methods available through a borrowed runtime view.
			pub struct Checked<'scope, S: super::__PartialScope>(Source<'scope, S>);

			pub(super) fn full<S: super::__PartialScope>(scope: &S) -> Checked<'_, S> {
				Checked(Source::Full(scope))
			}

			pub(super) fn limited<S: super::__PartialScope>(scope: &super::Partial<S>) -> Checked<'_, S> {
				Checked(Source::Limited(scope))
			}

			#(#scopes)*
		}
	}
}

fn child(scope: &Scope) -> ImplItemFn {
	let name = scope.accessors.last().expect("a child has an accessor");
	let ty = &scope.type_path;

	parse_quote! {
		/// Borrow the checked methods of a child in the same snapshot.
		#[allow(clippy::should_implement_trait)]
		pub fn #name(&self) -> super::__fluent_runtime::View<'scope, super::#ty> {
			match self.0 {
				Source::Full(group) => super::__fluent_runtime::View::new(group.#name()),
				Source::Limited(group) => super::__fluent_runtime::View::from_limited(group.#name()),
			}
		}
	}
}

fn methods(module: &Module) -> Vec<ImplItemFn> {
	let mut calls = Vec::new();

	for message in module.messages() {
		if let Some(value) = message.value() {
			calls.push(formatter(message, value, None));
		}

		for attr in message.attributes() {
			calls.push(formatter(message, attr.method(), Some(attr)));
		}
	}

	calls
}

fn formatter(message: &Message, method: &Method, attr: Option<&Attribute>) -> ImplItemFn {
	let getter = message.getter();
	let descriptor: Expr = if let Some(attr) = attr {
		let field = attr.field();
		parse_quote!(__module.#getter().#field)
	} else {
		parse_quote!(__module.#getter())
	};

	let mut signature = method.signature().clone();
	let result = method.result();
	let result: Type = if matches!(result, Type::Path(ty) if ty.path.is_ident("String")) {
		parse_quote!(::std::string::String)
	} else {
		// Structured results use their public path relative to the catalog root.
		parse_quote!(super::#result)
	};
	signature.output =
		parse_quote!(-> ::std::result::Result<#result, super::__fluent_runtime::FormatError>);
	let arguments: Vec<_> = method.arguments().map(|(_, id, _)| id).collect();

	parse_quote! {
		/// Format the selected message or return its exclusion or formatting error.
		pub #signature {
			match self.0 {
				Source::Full(__module) => #descriptor.try_format(#(#arguments),*)
					.map_err(super::__fluent_runtime::FormatError::from),
				Source::Limited(__module) => #descriptor.try_format(#(#arguments),*),
			}
		}
	}
}
