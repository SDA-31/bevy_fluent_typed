## Explicit build-script API

For the Cargo entries, translation files and application, follow the
[quickstart](https://github.com/SDA-31/bevy_fluent_typed/blob/main/README.md#setup).
This section explains the optional custom build entrypoints.

The `build` feature exposes `build()`, `from_cargo()`, `generate()` and
`Settings` and `BuildError` through the same crate used by the application. Its private build
module emits the Bevy provider; no separate bridge package is needed.
Discovery and the typed module tree come from
[fluent_typed_codegen](https://docs.rs/fluent_typed_codegen/); message accessors
and Fluent resolution come from [fluent-typed](https://docs.rs/fluent-typed/).

In build-dependencies, disable default features and enable **only `build`**.
This configuration compiles the generator, not Bevy or the localization runtime.
Normal dependencies enable a Bevy backend and `codegen`, not `build`. Use Cargo
resolver 2 or 3 so host and target features remain separate.

```no_run
fn main() -> std::process::ExitCode {
    bevy_fluent_typed::build()
}
```

Generation and Cargo file/directory tracking run exclusively in this explicit
call. The application's `translations!` macro only includes the prepared output
under `OUT_DIR`; macro expansion never runs the generator or writes files.

For custom diagnostics use `from_cargo()` and handle its error; for explicit
package/output paths use `generate()` with `Settings`. Do not ignore generation
failures or compile stale output after an error.

```no_run
fn main() -> Result<(), bevy_fluent_typed::BuildError> {
    bevy_fluent_typed::from_cargo()
}
```

Both `from_cargo()` and `generate()` return the generator's `BuildError`,
re-exported by this facade. Match `BuildError::Io` for the operation, filesystem
path and original I/O error; `BuildError::Config` preserves the typed configuration
cause and available filename. `BuildError::Validation` groups catalog diagnostics
and identifies affected locales. Upstream failures keep their original typed error. All variants print
readable diagnostics with `Display` and expose their original causes through
`std::error::Error::source()` where applicable.

`Settings::from_manifest` and `CatalogConfig::parse` return `ConfigError`;
`LocalizationManifest` wraps configuration failures in `ManifestError::Config`.
Use `ConfigField`, `FieldError` and `PathError` for matching invalid known fields
or paths. Runtime-only consumers
without `manifest` or `codegen` still have no generator dependency. Build-only
errors are available only with `build`; they do not enable an engine backend.

Cargo feature forwarding such as `bevy_fluent_typed/bevy-0-17` can enable a feature
on both dependency kinds when they share a name. Select the backend directly in
the **normal dependency's** `features` array, not through application feature
forwarding. Cargo also requires the same dependency name in both sections; if
renaming the crate, use that alias in both, as in the integration example.

Use the same `bevy_fluent_typed` version for both dependency sections.
Applications handle number formatting and plural categories at runtime.

### Element markers in translations

With `fluent-typed` 0.10.1, moving a marked `(Element)` variable or term into a
select expression can pass generation and runtime validation, then panic when
the generated accessor formats the message. Keep markers in their original
order at the top level of each translation. Test the accessor on every
translation you distribute, including replacements loaded after compilation.

## Features

| Feature selection | Available API and dependencies |
| --- | --- |
| Defaults | Bevy 0.20 runtime and `manifest` support; runtime loading defaults to Lazy |
| `codegen` on the normal dependency | `translations!`, generated resources and manifest helpers; enables `manifest`, not generation |
| `build` alone, defaults disabled | Explicit generation in build.rs; generator build dependencies, no Bevy |
| `manifest` with a backend | Manifest constructors and the generator's runtime manifest API; no generation |
| One backend alone, defaults disabled | Byte sources and custom providers without `fluent_typed_codegen` |
| `watch` | Bevy asset-source file watching; does not watch custom byte loaders |
| `diagnostics` with a backend | Explicit per-module detail queries only; disabled by default, no additional dependencies |

Loading counters and passive per-scope `progress` queries are available with
every runtime backend, including the minimal byte-source configuration. Native
tracking is enabled with `LocalizationProgressPlugin<Scope>` through ordinary
`app.add_plugins` during setup; no Cargo `progress` feature exists. Without a
progress plugin, no native view or recurring tracker is installed. Scopes of one
provider share a dispatcher. Selecting the root includes all registered views;
a group includes its descendants, and a leaf selects itself. Generated providers
supply hierarchy metadata automatically. The `diagnostics` feature only enables
on-demand module details and does not activate tracking.

`codegen` and `manifest` are independent of how you obtain runtime bytes.
Generated providers currently include manifest helpers, so `codegen` enables
those types even when the application chooses `from_bytes` or `from_loader`.
Disabling only `codegen` leaves the default `manifest` feature enabled. Use
`default-features = false` and select a backend to supply your own Bevy provider.
The [direct fluent-typed example](https://github.com/SDA-31/bevy_fluent_typed/tree/main/examples/fluent_typed)
keeps typed message generation by calling `fluent-typed` in the application's
build script. It uses the runtime re-export `bevy_fluent_typed::fluent_typed`.

## Manifest configuration

In `Cargo.toml`, the `catalog` field under `[package.metadata.localization]`
points to `localization.toml` relative to the package directory. This path
can use `..` to reach shared sources. See the generator guides for
[`localization.toml` settings](https://github.com/SDA-31/fluent_typed_codegen/blob/main/docs/configuration.md#catalog-settings),
[locale inheritance](https://github.com/SDA-31/fluent_typed_codegen/blob/main/docs/locale-inheritance.md)
and [translation rules](https://github.com/SDA-31/fluent_typed_codegen/blob/main/docs/translation-rules.md).

The app starts in `source-language` by default. To launch it in Spanish,
add `assets/localizations/es/presentation/hud.ftl` with
`title = Listo`, set `default-language = "es"` in `localization.toml` and rebuild.
The startup locale must have a translation directory or a locale table.

`LocalizationPlugin::new` reads the startup language from the supplied
manifest. A custom manifest can select another compiled language.
`from_bytes` and `from_loader` use the provider's `default_locale()`.
If the application already inserted a `Localization` resource for that
provider and loading mode, the plugin keeps its selection.

The generated `CATALOG_CONFIG` contains the TOML contract, and `CATALOG_PATH`
is its package-relative build location. The generator does not select a Bevy
asset root or rewrite this path into an asset address. `texts::manifest()` keeps
that origin verbatim. The application must configure a source that resolves it,
or create a `LocalizationManifest` with a different runtime origin. For example,
with the standard Bevy `assets` root, use `LocalizationManifest::parse(
texts::CATALOG_CONFIG, "localizations/localization.toml")`.

No generated FTL payload is embedded unless the application
explicitly invokes `embed_manifest!`, including a declaration such as
`texts::embed_manifest! { const HUD = presentation::Hud; }`.
The Bevy facade re-exports the same `LocalizationManifest` type used by the
generator; declared constants require no additional import, adapter or conversion.

## Verify a language pack

For partial translations, [export the prepared files](https://github.com/SDA-31/fluent_typed_codegen/blob/main/docs/cli.md#export-complete-files)
before packaging them as assets. `embed_manifest!` includes prepared files
directly. Ship each locale with a complete FTL file for every module the game may request.
For example, a request for `es/ui/hud.ftl` reads that file alone. An installed
`en/ui/hud.ftl` cannot repair a missing Spanish module. Use the typed failure
stage to tell an unavailable file (`Load`) from invalid text (`Parse`).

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
bevy_fluent_typed = { path = "/absolute/path/to/bevy_fluent_typed", features = ["codegen"] }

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
cargo doc --locked --no-deps --features codegen,watch,build,diagnostics --open
```

To browse it again, open `target/doc/bevy_fluent_typed/index.html`.
To see only the functions available to a build script, run
`cargo doc --locked --no-deps --no-default-features --features build --open`.
