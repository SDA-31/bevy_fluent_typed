# Custom asset source with codegen

Load a generated `texts::ui::Hud` resource through a named Bevy asset source.
The headless application prints `Ready` after the source has loaded, then exits.
It uses Bevy's built-in `MemoryAssetReader`, not a ZIP reader. This example targets
the default Bevy 0.20 backend and adds no archive dependency.

## Run

From this repository:

When editing both libraries, configure the [local generator override](../../docs/build.md#work-on-local-checkouts).
For a new application using this API, follow the [root quickstart](../../README.md#setup).

```sh
cargo run --manifest-path examples/asset_source/Cargo.toml
cargo test --manifest-path examples/asset_source/Cargo.toml
```

## Start here

1. [Cargo.toml](Cargo.toml) selects the backend on the normal dependency and `build`
   on the build-dependency, with defaults disabled there.
2. [build.rs](build.rs) calls `bevy_fluent_typed::build()` explicitly.
3. [main.rs](src/main.rs) includes the generated `texts` module, registers the
   source, adds `LocalizationPlugin` and reads `Res<texts::ui::Hud>`.
4. [source.rs](src/source.rs) supplies the virtual files for this self-contained
   example. A real archive source supplies its own bytes instead.

The application registers `"translations"` **before** `AssetPlugin`, then passes
a manifest to the localization plugin. `LocalizationManifest::from_config`
combines `texts::manifest().config().clone()` with the address
`"translations://localizations/localization.toml"`.
In Bevy's `source://path` syntax, `translations` names the asset source.
With `translations-directory = "."`, the English HUD lives at
`translations://localizations/en/ui/hud.ftl`. The plugin reads only the
requested FTL modules. It uses the configuration passed to `parse` without
fetching or watching the TOML file.

In default Lazy on Bevy 0.18–0.20, `add_systems(Startup, show_title)` requests
the HUD. Default Deferred startup waits for its resource, then prints the typed
message once and exits. A separate
`report_failure` system handles rejected loads while the resource is unavailable. The headless schedule runner replaces
a window's event loop; no manual polling or test bookkeeping is needed in main.

## Using another storage format

Replace the reader factory in `main.rs` with your asset plugin's reader.
The localization plugin and generated resources do not change. Build-time FTL
files define the API. This demonstration explicitly embeds them to seed its
reader; code generation does not read the runtime archive.

After installing an updated pack, send `ReloadCatalogs::<texts::Translations>`.
For pack layout, consistent revisions and watcher responsibilities, see
[custom asset sources](../../docs/asset-sources.md).

The memory source declares `EMBEDDED` with `texts::embed_manifest!` and reads
`EMBEDDED.embedded_modules()` solely to seed virtual files and make this example
self-contained. Generated `MODULES`
contains metadata, not source bytes. A real pack provides its own FTL.

### Adapting the example to earlier engines

Select the matching backend on the normal dependency with defaults disabled.
Leave the build dependency unchanged.

- On Bevy 0.16.1 and 0.17 use `AssetSourceBuilder::default().with_reader(...)`
  in [main.rs](src/main.rs) and the [test application](tests/support/application.rs).
  Import `LocalizationAppExt` and register `show_title` with
  `.add_localized_startup_systems(show_title)`. It runs once in `Update`.
- On Bevy 0.16.1 use `EventWriter<AppExit>` with `.write(...)`. In
  [loading.rs](tests/loading.rs) use `World::send_event` to request a reload.
- Bevy 0.18–0.20 accept the native registration and source constructor shown
  in this checkout. `CatalogUpdateReader` works on all five backends.

Each virtual file supplies a complete module. A missing requested file
produces a failed attempt even if the source contains another locale's file.
For packs outside the compiled language list or a mix of complete and
partial sources, see the [custom byte loader](../../GUIDE.md#install-an-external-language).

## Verification

[tests/](tests) contains explicit reloads, language switching, rejection/recovery
scenarios, `Text`/`Text2d` consistency checks, bounded test polling and update
fixtures. These are not additional resources or steps required by an application.
Run them with `cargo test`; `cargo run` performs no test mutations.

Local path dependencies test this checkout. Application setup and optional development overrides are
in the main [README](../../README.md#setup).

[MIT](LICENSE).
