//! Scope contracts assemble parents from already parsed child snapshots.
use fluent_typed_codegen::{
	Scope,
	syn::{Expr, Item, parse_quote},
};

pub(super) fn children<'a>(
	scopes: &'a [Scope],
	scope: &'a Scope,
) -> impl Iterator<Item = &'a Scope> {
	scopes
		.iter()
		.filter(move |candidate| candidate.is_child_of(scope))
}

pub(super) fn implementations(scopes: &[Scope]) -> Vec<Item> {
	scopes
		.iter()
		.map(|scope| implementation(scopes, scope))
		.collect()
}

fn implementation(scopes: &[Scope], scope: &Scope) -> Item {
	let ty = &scope.type_path;
	// Publish leaves in schema order, including when raw identifiers change
	// the order relative to the sorted filenames used for lookup.
	let paths = scopes
		.iter()
		.filter(|candidate| {
			candidate.module_path.is_some() && candidate.accessors.starts_with(&scope.accessors)
		})
		.map(|candidate| &candidate.type_path);

	let (assembly, limited): (Expr, Expr) = if scope.module_path.is_some() {
		(
			parse_quote!(modules.get::<Self>().ok().cloned()),
			parse_quote!(modules.limited::<Self>().cloned()),
		)
	} else {
		let children: Vec<_> = children(scopes, scope)
			.map(|child| &child.type_path)
			.collect();

		(
			parse_quote!(::std::option::Option::Some(Self::__from_selected_parts(
				modules.locale(), #(modules.get::<#children>().ok()?.clone(),)*
			))),
			parse_quote!(::std::option::Option::Some(Self::__from_selected_partial_parts(
				modules.locale(), #(modules.limited::<#children>()?.clone(),)*
			))),
		)
	};

	parse_quote! {
		impl __fluent_runtime::FluentScope for #ty {
			type Catalog = Translations;
			const SEPARATE_VIEW: bool = true;
			type Limited = Partial<Self>;
			type Checked<'a> = __bevy_checked::Checked<'a, Self>;

			fn checked(&self) -> Self::Checked<'_> {
				__bevy_checked::full(self)
			}

			fn checked_limited(value: &Self::Limited) -> Self::Checked<'_> {
				__bevy_checked::limited::<Self>(value)
			}

			fn limit(&self) -> Self::Limited {
				self.__as_partial()
			}

			fn module_paths() -> &'static [&'static str] {
				&[#(#paths::PATH,)*]
			}

			fn assemble(modules: &__fluent_runtime::ModuleStore<Translations>) -> ::std::option::Option<Self> {
				#assembly
			}

			fn assemble_limited(modules: &__fluent_runtime::ModuleStore<Translations>) -> ::std::option::Option<Self::Limited> {
				#limited
			}
		}
	}
}
