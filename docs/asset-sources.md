## Custom asset sources

### File paths

For files under `assets/`, register `DefaultPlugins` and pass `texts::manifest()`
to the localization plugin. The generated helper calls
`LocalizationManifest::from_package` with the configuration compiled into the
application. You only need to ship the complete FTL files.

When you register the plugin, it resolves the translation directory relative
to `localization.toml` and removes the configured `AssetPlugin.file_path` once.
This mapping applies only to manifests with `Some(PathOrigin::Package)`.

| Language directory in the package | Bevy root | English HUD address |
| --- | --- | --- |
| `assets/localizations` | `assets` | `localizations/en/presentation/hud.ftl` |
| `Resources/Localizations` | `Resources` | `Localizations/en/presentation/hud.ftl` |
| `assets/localizations` | `.` | `assets/localizations/en/presentation/hud.ftl` |
| `../shared` | `../shared` | `en/presentation/hud.ftl` |

The TOML can also sit beside `Cargo.toml` with
`translations-directory = "assets/localizations"`. This gives the first row
with the default root. A folder outside the root fails at
[`ModuleFailureStage::Address`](troubleshooting.md#bevy-cannot-find-a-file)
before Bevy requests a file.

### Explicit addresses

For a different installation layout or processed assets, pass a manifest
created with `LocalizationManifest::from_config`. For explicit TOML parsing,
enable `manifest` and use `LocalizationManifest::parse`. The plugin uses
that address as supplied, even if it starts with `assets/`. `from_file` reads
the TOML from disk and uses the same explicit address for Bevy.

For a named source, register its `AssetReader` before `AssetPlugin`. Include
the source name in the address you pass to the localization plugin.

```rust,ignore
use bevy_fluent_typed::{LocalizationManifest, LocalizationPlugin};

let manifest = LocalizationManifest::from_config(
    texts::manifest().config().clone(),
    "translations://localizations/localization.toml",
);
app.add_plugins(LocalizationPlugin::<texts::Translations>::new(manifest));
```

With the quickstart's `translations-directory = "."`, Bevy reads the English HUD
from `translations://localizations/en/presentation/hud.ftl`. Here `translations`
is the name of the Bevy asset source.
The TOML need not exist in that source: parsing has already supplied the contract.
Runtime directory/origin may differ from build inputs. Source/default language
metadata must be compatible with the compiled schema. Paths are validated and
mapped exactly. Each request reads one complete module for the selected locale.
If the file is missing, the load fails even if a parent locale is available.
A binding can explicitly [retry in another language](https://github.com/SDA-31/bevy_fluent_typed/blob/main/docs/bindings.md#choose-a-fallback).
For partial files or several sources per language, start with
[byte loaders](https://github.com/SDA-31/bevy_fluent_typed/blob/main/GUIDE.md#accept-an-incomplete-translation).
`LocalizationPlugin::new(manifest)` rejects extra loader registrations.

The source owns transport, decompression, caching and change notifications.
Archive support requires an appropriate reader; a source name is not a built-in
format selector. Explicit ReloadCatalogs works without watching and only rereads
demanded FTL. Keep a coherent source revision while loading several files:
schema validation cannot recognize mixed but otherwise valid prose revisions.
Same-language reloads publish leaves independently; locale switches publish the
currently desired target leaves together after validation. This does not provide
a source revision snapshot or implicit embedded rollback.

The [memory-source example](https://github.com/SDA-31/bevy_fluent_typed/tree/main/examples/asset_source)
provides virtual files and tests missing data, rejected edits and recovery.
It explicitly embeds sample bytes only to seed its demonstration reader.
For Bevy 0.16.1 and 0.17, construct the source with
`AssetSourceBuilder::default().with_reader(...)`. Bevy 0.18–0.20 support
`AssetSourceBuilder::new(...)`. Register the source before adding `AssetPlugin`.
Downloading, signatures, installations and persistent rollback belong to the app.

The localization retry queue serializes its own requests, but cannot order
independent watcher/direct AssetServer reloads whose reader-opening futures finish
out of order. Bevy supplies no pre-loader request generation. Its
`AssetLoadFailedEvent` also has no generation, including failures inside
`read_to_end`. For strict order, disable watching and use ReloadCatalogs. See the
[loading boundary](https://github.com/SDA-31/bevy_fluent_typed/blob/main/docs/runtime.md#scheduling-and-reload-guarantees).
