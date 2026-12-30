# Migration Guide

## Update a generated catalog

1. In `[package.metadata.localization]`, rename `catalog` to `manifest`.
   Keep the path relative to the package. The old key fails the build, even
   when both keys point to the same file. In a custom tool, rename
   `Settings::catalog` to `Settings::manifest`. Keep `Settings::from_manifest`.
2. In `build.rs`, keep `build()` for an exit code or replace `from_cargo()`
   with `try_build()` for a result. For per-build overrides, see the
   [build guide](../build.md).
3. Rename `CATALOG_PATH` and `CATALOG_CONFIG` to `MANIFEST_PATH` and
   `MANIFEST_CONFIG`. Rename `LANGUAGES_DIRECTORY` and
   `CatalogConfig::languages_directory` to `TRANSLATIONS_DIRECTORY` and
   `CatalogConfig::translations_directory`. The manifest text is the
   original input. The generated constants reflect the build overrides.
4. Remove the `codegen` feature from the normal dependency. Select one
   Bevy backend. Enable `manifest` only if the application explicitly calls
   a TOML parser such as `LocalizationManifest::parse` or `from_file`.
   Keep only `build` on the build dependency, with defaults disabled.
5. Pass `texts::manifest()` to `LocalizationPlugin::new` for external files.
   Install complete modules under the configured asset root. Pass
   `texts::embed_manifest!()` for embedded modules. Neither path reads TOML
   at startup. Check both the initial language and a language switch in
   [the ICU example](../../examples/icu/).

## Update error handling

Replace `LoadError::Module { locale, path, message }` with
`LoadError::Module { locale, path, source }`. The locale and path are
unchanged. Use `eprintln!("{error}")` to log the full error or inspect
`source` as a `ModuleLoadError`. For example, `error.utf8_error()` returns
the encoding diagnostic. Its `valid_up_to()` gives the byte offset without
parsing the log. See [typed causes](../troubleshooting.md#inspect-a-rejected-module) for schema and Fluent failures.

## Earlier releases

Choose your current version to upgrade directly to the
**bevy_fluent_typed 0.6.0** checkout. The Bevy facade uses
**fluent_typed_codegen 0.4.0**. Standard applications need no direct
generator dependency or intermediate runtime installation.

| Your current version | Start here |
| --- | --- |
| 0.5.0 | [Bevy 0.18 registration, locale confirmation and typed failures](migration-0.5.0.md) |
| 0.4.0 | [fluent-typed 0.10, structured accessors and owned loading](migration-0.4.0.md) |
| 0.3.1 | [Explicit target bindings, Msg and cache policies](migration-0.3.1.md) |
| 0.3.0 | [Native catalog registration and startup](migration-0.3.0.md) |
| 0.2.2 | [Automatic loading, language switching and backend selection](migration-0.2.2.md) |
| 0.2.1 | [Catalog paths, selective embedding and typed errors](migration-0.2.1.md) |
| 0.2.0 | [Native resource waiting](migration-0.2.0.md) |
| 0.1.3 | [Facade, sources, readiness and handwritten providers](migration-0.1.3.md) |

For any older version, include the [0.6.0 behavior and API changes](migration-0.5.0.md).
For versions older than 0.3.1, also apply the
[explicit binding changes](migration-0.3.1.md). The older-version guides link to the
loading, startup and build-configuration steps relevant to those applications.
Versions through 0.4.0 also need the [fluent-typed 0.10 changes](migration-0.4.0.md).

After upgrading, check startup, a language switch, changed message arguments
and target removal/reinsertion in your application. Check visible text and
accessibility labels independently when using both.

[Quickstart](../../README.md#setup) · [Loading guide](../../GUIDE.md) ·
[Changelog](../../CHANGELOG.md)
