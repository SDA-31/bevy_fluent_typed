//! The only source emitter that knows both generator and Bevy runtime APIs.
use super::{checked, commands, navigation, provider, scopes};

use fluent_typed_codegen::{
	BuildError, CatalogBuildOptions, CatalogSchema, Extension, Scope, Settings,
	syn::{Item, ItemStruct, ItemUse, parse_quote},
};
use std::{error::Error, path::Path, process::ExitCode};

/// Build-time typed-syntax adapter emitting Bevy providers and borrowed navigation.
/// Generation remains an explicit build.rs operation, separate from translations macro expansion.
struct BevyExtension;

impl Extension for BevyExtension {
	fn filename(&self) -> &str {
		"bevy_catalog.rs"
	}

	fn root_imports(&self) -> Vec<ItemUse> {
		vec![
			parse_quote!(
				use __fluent_runtime::__fluent_codegen;
			),
			parse_quote!(
				use __fluent_runtime::fluent_typed;
			),
			parse_quote! {
				#[allow(unused_imports)]
				use __fluent_runtime::bevy::ecs as bevy_ecs;
			},
		]
	}

	fn scope_imports(&self) -> Vec<ItemUse> {
		vec![
			parse_quote!(
				use super::__fluent_runtime;
			),
			parse_quote! {
				#[allow(unused_imports)]
				use __fluent_runtime::bevy::ecs as bevy_ecs;
			},
		]
	}

	fn type_declaration(&self, declaration: ItemStruct) -> Item {
		parse_quote! {
			__fluent_runtime::__localized_resource! { #declaration }
		}
	}

	fn reserved_names(&self) -> &[&str] {
		&["bevy_ecs"]
	}

	fn root_items(&self, metadata: &[Scope]) -> Vec<Item> {
		let mut items = scopes::implementations(metadata);
		items.extend(commands::implementations(metadata));
		items.push(provider::manifest());
		items.push(provider::implementation(metadata));
		items.push(navigation::implementation(metadata));
		items
	}

	fn schema_items(&self, schema: &CatalogSchema<'_>) -> Result<Vec<Item>, Box<dyn Error>> {
		Ok(vec![checked::implementation(schema)])
	}
}

/// Check the translations and generate Bevy resources from `build.rs`.
///
/// Enable only `build` on the build dependency, with default features disabled.
/// Return the exit code from `main` so Cargo stops if generation fails.
///
/// ```no_run
/// fn main() -> std::process::ExitCode {
///     bevy_fluent_typed::build()
/// }
/// ```
///
/// This prints diagnostics to stderr. Use [`try_build`] to handle the
/// error yourself. In the application, call
/// `bevy_fluent_typed::translations!(mod texts)` to include the result.
/// To customize generation, pass [`CatalogBuildOptions`] to [`build_with_options`].
#[must_use = "return this exit code from build.rs main"]
pub fn build() -> ExitCode {
	build_with_options(CatalogBuildOptions::default())
}

/// Generate the same files as [`build`] and return a typed [`BuildError`].
///
/// ```no_run
/// fn main() -> Result<(), bevy_fluent_typed::BuildError> {
///     bevy_fluent_typed::try_build()
/// }
/// ```
///
/// Cargo supplies `CARGO_MANIFEST_DIR` and `OUT_DIR`. The generator writes
/// the Rust modules and `bevy_catalog.rs`, and prints Cargo rerun directives.
/// Use [`generate`] to supply both directories yourself.
///
/// # Errors
/// Reports missing Cargo environment, invalid catalogs/settings, generated-name
/// or syntax errors, and filesystem failures.
pub fn try_build() -> Result<(), BuildError> {
	try_build_with_options(CatalogBuildOptions::default())
}

/// Generate Bevy resources with settings for this build only.
///
/// [`CatalogBuildOptions::with_output_directory`] groups artifacts under
/// `OUT_DIR` and keeps the usual `translations!` declaration working.
/// To review the generated Rust in your editor, set
/// [`CatalogBuildOptions::with_output_file_path`] to `src/texts.rs` and
/// declare `mod texts;` in the application instead.
///
/// To also write a single FTL bundle, pass [`crate::FtlOutputOptions`] to
/// [`CatalogBuildOptions::with_ftl_output`]. The generated
/// `locale.ftl_bytes(path, bytes)` selects a module for a custom loader.
/// The default asset source still reads one file per module.
///
/// ```no_run
/// use bevy_fluent_typed::{CatalogBuildOptions, FtlOutputOptions, build_with_options};
///
/// fn main() -> std::process::ExitCode {
///     let options = CatalogBuildOptions::default()
///         .with_ftl_output(FtlOutputOptions::single_file("gen/all.ftl"));
///     build_with_options(options)
/// }
/// ```
///
/// Use [`try_build_with_options`] to handle errors in the build script.
#[must_use = "return this exit code from build.rs main"]
pub fn build_with_options(options: CatalogBuildOptions) -> ExitCode {
	fluent_typed_codegen::build_with_extension(options, &BevyExtension)
}

/// Apply the given options and preserve the original error.
///
/// # Errors
/// Returns the same errors as [`try_build`]. If a custom compressor fails,
/// [`BuildError::Compression`] retains its original error.
pub fn try_build_with_options(options: CatalogBuildOptions) -> Result<(), BuildError> {
	fluent_typed_codegen::try_build_with_extension(options, &BevyExtension)
}

/// Generate a Bevy catalog in a directory chosen by your build tool.
///
/// Pass the directory containing the application's `Cargo.toml` as `package`.
/// The catalog path in [`Settings`] is relative to this directory. The
/// following tool reads the package in the current working directory.
///
/// ```no_run
/// use bevy_fluent_typed::{Settings, generate};
/// use std::{env, fs};
///
/// fn main() -> Result<(), Box<dyn std::error::Error>> {
///     let package = env::current_dir()?;
///     let manifest = fs::read_to_string(package.join("Cargo.toml"))?;
///     let settings = Settings::from_manifest(&manifest)?;
///     let output = package.join("target/generated");
///
///     generate(&package, &output, &settings)?;
///     Ok(())
/// }
/// ```
///
/// The generator creates the output directory, updates the files it owns
/// and leaves unrelated files untouched. It emits Cargo rerun directives
/// and retains staging files for later builds. Discard partial output after
/// an error. To use `translations!`, write to the application's `OUT_DIR`
/// from `build.rs` with [`build`] or [`try_build`].
///
/// # Errors
/// Reports the same validation and I/O failures as [`try_build`].
pub fn generate(package: &Path, output: &Path, settings: &Settings) -> Result<(), BuildError> {
	fluent_typed_codegen::generate_with_extension(package, output, settings, &BevyExtension)
}
