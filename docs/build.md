## Explicit build-script API

For the Cargo entries, translation files and application, follow the
[quickstart](https://github.com/SDA-31/bevy_fluent_typed/blob/main/README.md#setup).

[fluent-typed](https://docs.rs/fluent-typed/) generates typed message methods
and formats Fluent messages. [fluent_typed_codegen](https://docs.rs/fluent_typed_codegen/)
extends it with module discovery, translation checks and locale inheritance.
`bevy_fluent_typed::build()` uses both to generate the catalog and its Bevy provider.

The generator supplies both `texts::manifest()` and `texts::embed_manifest!()`.
The Bevy plugin maps package paths to the asset root for installed files.
Neither helper needs the `manifest` feature. Enable it to parse TOML at runtime.

Call `build()` to use the manifest as written. For a single build, pass
`CatalogBuildOptions` to `build_with_options()`. The `try_build()` and
`try_build_with_options()` variants return a `Result`. Custom tools can
use `generate()` and `Settings`. All these APIs use the `build` feature.

In build-dependencies, disable default features and enable **only `build`**.
This configuration compiles the generator, not Bevy or the localization runtime.
Select a Bevy backend on the normal dependency. Use Cargo
resolver 2 or 3 so host and target features remain separate.

```no_run
fn main() -> std::process::ExitCode {
    bevy_fluent_typed::build()
}
```

Generation and Cargo file/directory tracking run exclusively in this explicit
call. The application's `translations!` macro only includes the prepared output
under `OUT_DIR`; macro expansion never runs the generator or writes files.

Use `try_build()` to handle generation errors in your build script.
Use `generate()` with `Settings` for explicit package and output paths.
Stop the build on error to avoid compiling stale output.

```no_run
fn main() -> Result<(), bevy_fluent_typed::BuildError> {
    bevy_fluent_typed::try_build()
}
```

Both functions return the generator's `BuildError`. Inspect the variant
to decide which details to show.

- `BuildError::Io` identifies the operation, path and original I/O error.
- `BuildError::Config` preserves the setting error and the filename when available.
- `BuildError::Validation` carries a `CatalogReport`. Call `report.causes()`
  for individual errors or `report.render("check", None)` for grouped diagnostics.

`Settings::from_manifest` and `CatalogConfig::parse` return `ConfigError` for
invalid settings. `LocalizationManifest::from_package` returns the same error
type for invalid package paths. Use `ConfigField`, `FieldError` and `PathError`
to identify the field or path that failed validation.

`LocalizationManifest::parse` and `from_file` wrap configuration failures in
`ManifestError::Config`. Enable `manifest` for these explicit TOML readers.

Cargo feature forwarding such as `bevy_fluent_typed/bevy-0-17` can enable a feature
on both dependency kinds when they share a name. Select the backend directly in
the **normal dependency's** `features` array, not through application feature
forwarding. Cargo also requires the same dependency name in both sections; if
renaming the crate, use that alias in both, as in the integration example.

Use the same `bevy_fluent_typed` version for both dependency sections.
Applications handle number formatting and plural categories at runtime.

### Element markers in translations

With `fluent-typed` 0.11.0, moving a marked `(Element)` variable or term into a
select expression can pass generation and runtime validation, then panic when
the direct accessor formats the message. Use checked views in bindings
to propagate formatting errors. Keep markers in their original
order at the top level of each translation. Test the accessor on every
translation you distribute, including replacements loaded after compilation.

## Features

| Feature selection | Available API and dependencies |
| --- | --- |
| Defaults | Bevy 0.20 with lazy loading |
| One backend | Generated resources, `translations!`, both manifest helpers, custom providers and byte sources |
| `build` alone, defaults disabled | Host generation without Bevy |
| `manifest` with a backend | Read a TOML document explicitly with `parse` or `from_file` |
| `watch` | Bevy asset-source file watching; does not watch custom byte loaders |

Loading counters and passive per-scope `progress` queries are available with
every runtime backend, including the minimal byte-source configuration. Native
tracking is enabled with `LocalizationProgressPlugin<Scope>` through ordinary
`app.add_plugins` during setup; no Cargo `progress` feature exists. Without a
progress plugin, no native view or recurring tracker is installed. Scopes of one
provider share a dispatcher. Selecting the root includes all registered views;
a group includes its descendants, and a leaf selects itself. Generated providers
supply hierarchy metadata automatically. All backends provide `diagnostics`
queries for [full resources and checked views](https://github.com/SDA-31/bevy_fluent_typed/blob/main/GUIDE.md#optional-module-details).
Remove the former `diagnostics` feature from Cargo dependencies and commands.
Calling a diagnostic method leaves tracking and loading unchanged.

Every backend uses the runtime types from `fluent_typed_codegen`.
The build script chooses how to generate the typed methods.
The [direct fluent-typed example](https://github.com/SDA-31/bevy_fluent_typed/tree/main/examples/fluent_typed)
keeps typed message generation by calling `fluent-typed` in the application's
build script. It uses the runtime re-export `bevy_fluent_typed::fluent_typed`.

## Override the startup language

The application can change the startup language for one build. Leave
`build.rs` unchanged if the manifest already has the settings you want.

```no_run
use bevy_fluent_typed::{CatalogBuildOptions, build_with_options};

fn main() -> std::process::ExitCode {
    let options = CatalogBuildOptions::default().with_startup_language("es");
    build_with_options(options)
}
```

Use `try_build_with_options(options)` to handle a build error yourself.
Both functions install the Bevy extension. The compiled configuration
applies to files and embedded bytes. The original TOML stays unchanged.

## Choose generated files

By default, `build()` writes to Cargo's `OUT_DIR`. Keep
`bevy_fluent_typed::translations!(mod texts);` when you use
`with_output_directory("app/texts")` to group files under that directory.

To review the generated Rust in your editor, use
`with_output_file_path("src/texts.rs")` and replace the macro with
`#[rustfmt::skip] mod texts;`. The file includes the Bevy provider.
Keep `build.rs` and use the same dependency name in both Cargo sections.

### Load a combined FTL file

If your application ships translations as a single file, use the
`FtlOutputOptions` re-export in `build.rs`. The relative path below starts at the
application package. Choose a dedicated file outside the input tree.

```no_run
use bevy_fluent_typed::{CatalogBuildOptions, FtlOutputOptions, build_with_options};

fn main() -> std::process::ExitCode {
    let options = CatalogBuildOptions::default()
        .with_ftl_output(FtlOutputOptions::single_file("gen/all.ftl"));
    build_with_options(options)
}
```

The default Bevy asset loader still requests one file per module.
For a combined file, pass the requested locale and module path to
`ftl_bytes`. In the quickstart's `src/main.rs`, keep the `texts` module
and replace `LocalizationPlugin::<texts::Translations>::new(texts::manifest())`
with `bundled_translations()`.

```rust,ignore
fn bundled_translations() -> LocalizationPlugin<texts::Translations> {
    const BUNDLE: &[u8] = include_bytes!("../gen/all.ftl");

    LocalizationPlugin::from_loader(|locale: texts::Locale, path| async move {
        locale.ftl_bytes(path, BUNDLE).ok_or("missing module")
    })
}
```

Here `include_bytes!` keeps the whole file in memory. If you only need to
embed translations, `texts::embed_manifest!()` already handles module selection.

Ship the file and Rust code from the same build. The byte ranges depend
on the exact file contents. For a compressed file, decompress it before
calling `ftl_bytes`. The [generator guide](https://github.com/SDA-31/fluent_typed_codegen/blob/a7059f7df13585cb7fe4fe3c1186607d07dfca2a/docs/build.md#choose-where-to-write-ftl)
also covers one file per language and custom compression.

Create `CatalogBuildOptions` on the thread running generation. The optional
compressor can capture thread-local state, so the options implement neither
`Send` nor `Sync`. This restriction applies only to the build script.

## Manifest configuration

In `Cargo.toml`, the `manifest` field under `[package.metadata.localization]`
points to `localization.toml` relative to the package directory. This path
can use `..` to reach shared sources. See the generator guides for
[`localization.toml` settings](https://github.com/SDA-31/fluent_typed_codegen/blob/main/docs/configuration.md#catalog-settings),
[locale inheritance](https://github.com/SDA-31/fluent_typed_codegen/blob/main/docs/locale-inheritance.md)
and [translation rules](https://github.com/SDA-31/fluent_typed_codegen/blob/main/docs/translation-rules.md).

The app starts in `source-language` by default. To launch it in Spanish,
add `assets/localizations/es/presentation/hud.ftl` with
`title = Listo`, set `default-language = "es"` in `localization.toml` and rebuild.
The startup locale must have a translation directory or a locale table.
Here `texts::Locale::default()` selects Spanish. `texts::Locale::SOURCE`
still selects the language that defines the typed API.

`LocalizationPlugin::new` reads the startup language from the supplied
manifest. A custom manifest can select another compiled language.
`from_bytes` and `from_loader` use the provider's `default_locale()`.
If the application already inserted a `Localization` resource for that
provider and loading mode, the plugin keeps its selection.

The generated `MANIFEST_CONFIG` contains the TOML text. `MANIFEST_PATH` keeps
its package-relative location. At startup the plugin maps the directory
containing the languages to [Bevy's asset root](asset-sources.md#file-paths).
The application can ship the FTL files without the TOML file.

Generated `Locale::iter()` and `Translations::locales()` list the build-time
languages. Parse a language tag such as `"es-AR"` into `texts::Locale` for
an external pack. Match `Locale::Custom(_)` as well as the generated variants.
Use [byte sources](https://github.com/SDA-31/bevy_fluent_typed/blob/main/GUIDE.md#install-an-external-language)
to install that language without rebuilding. The application owns its list
of installed packs. Manifest loading uses the build-time languages.

Generating a bundle does not embed it automatically.
For selective embedding, use `embed_manifest!` with a declaration such as
`texts::embed_manifest! { const HUD = presentation::Hud; }`.
The Bevy facade re-exports the same `LocalizationManifest` type used by the
generator; declared constants require no additional import, adapter or conversion.

## Verify a language pack

For translations that inherit entries at build time, [export the prepared files](https://github.com/SDA-31/fluent_typed_codegen/blob/main/docs/cli.md#export-complete-files)
before packaging them as assets. `embed_manifest!` includes prepared files
directly. Ship each locale with a complete FTL file for every module the game may request.
For example, a request for `es/ui/hud.ftl` reads that file alone. An installed
`en/ui/hud.ftl` is used only if the application selects English or sets
an explicit language fallback. Use the typed failure
stage to tell an unavailable file (`Load`) from invalid text (`Parse`).

Keep exported `# @arg` comments with the translated entries. A conflicting
type fails strict validation. With [partial acceptance](https://github.com/SDA-31/bevy_fluent_typed/blob/main/GUIDE.md#accept-an-incomplete-translation)
it can exclude the message and its dependents. Older files without markers
may still load, but a change of argument type under the same name can go
undetected. Check the [exported argument types](https://github.com/SDA-31/fluent_typed_codegen/blob/main/docs/cli.md#argument-types-in-exported-files)
and rebuild when changing the Rust contract.

From the [asset source example](https://github.com/SDA-31/bevy_fluent_typed/tree/main/examples/asset_source)
directory, run this headless test to exercise both failures.

```sh
cargo test --locked --test loading asset_server_requests_only
```

The test loads the Spanish title, removes the Spanish file and then supplies
a replacement with an unexpected argument. Changing the required arguments
of a message requires a matching build of the application. See the
[asset source guide](https://github.com/SDA-31/bevy_fluent_typed/blob/main/docs/asset-sources.md)
for switching revisions and reloading a pack.

## Work on local checkouts

To test the runtime from source, replace the quickstart's two dependency
entries with paths to your checkout. Keep the other dependencies, metadata,
`build.rs` and source files.

```toml
[dependencies]
bevy_fluent_typed = { path = "/absolute/path/to/bevy_fluent_typed" }

[build-dependencies]
bevy_fluent_typed = { path = "/absolute/path/to/bevy_fluent_typed", default-features = false, features = ["build"] }
```

The runtime checkout includes the Bevy build adapter. Cargo fetches the
generator automatically. To test local edits to the generator too, override
the Git dependency in your application's root `Cargo.toml`. For repository
examples, use a local `.cargo/config.toml` in the runtime checkout instead.

```toml
[patch."https://github.com/SDA-31/fluent_typed_codegen.git"]
fluent_typed_codegen = { path = "/absolute/path/to/fluent_typed_codegen" }
```

Run `cargo tree --manifest-path examples/codegen/Cargo.toml --edges normal,build`
from the runtime checkout to verify that the example uses your local copy.
Switching sources changes the lockfile. Keep local paths and any resulting
lockfile changes out of commits.

## Local API reference

From the repository root, build the API reference with the same features
as docs.rs. This includes the runtime, `translations!`, build functions,
file watching and module diagnostics for Bevy 0.20.

```sh
cargo doc --locked --no-deps --features manifest,watch,build --open
```

To browse it again, open `target/doc/bevy_fluent_typed/index.html`.
To see only the functions available to a build script, run
`cargo doc --locked --no-deps --no-default-features --features build --open`.
