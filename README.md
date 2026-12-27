# bevy_fluent_typed

[![crates.io](https://img.shields.io/crates/v/bevy_fluent_typed)](https://crates.io/crates/bevy_fluent_typed)
[![docs.rs](https://img.shields.io/docsrs/bevy_fluent_typed)](https://docs.rs/bevy_fluent_typed/latest/bevy_fluent_typed/)
[![CI](https://img.shields.io/github/actions/workflow/status/SDA-31/bevy_fluent_typed/ci.yml?branch=main&label=CI&logo=github)](https://github.com/SDA-31/bevy_fluent_typed/actions/workflows/ci.yml)
[![MSRV](https://img.shields.io/crates/msrv/bevy_fluent_typed)](https://crates.io/crates/bevy_fluent_typed)
[![License](https://img.shields.io/crates/l/bevy_fluent_typed)](LICENSE)

`bevy_fluent_typed` brings [fluent-typed](https://github.com/akesson/fluent-typed)
catalogs to Bevy ECS. Read a catalog in a system with `Res<Hud>` or bind
a message to a `Text` entity.

```rust
Localized::<Text, Hud>::new(|hud| hud.msg_title())
```

In the default `Lazy` mode, the binding keeps the HUD catalog loaded while attached.
When the language changes, the plugin updates the same `Text` component.

In the quickstart, `build.rs` uses the optional
[fluent_typed_codegen](https://github.com/SDA-31/fluent_typed_codegen) dependency
to generate `Hud` and `msg_title()` from [Fluent](https://projectfluent.org/) files.
For [handwritten catalogs](examples/no_codegen/README.md) without this dependency,
disable default features and enable only your Bevy backend.

[Documentation](docs/README.md) · [API reference](https://docs.rs/bevy_fluent_typed/) ·
[Minimal example](examples/minimal/README.md) · [More examples](docs/README.md#run-an-example) ·
[Migration Guide](docs/migrations/README.md) · [Changelog](CHANGELOG.md)

## Contents

- [Get Started](#get-started)
- [Live text](#live-text)
- [Explicit embedding](#explicit-embedding)
- [Supported engines](#supported-engines)
- [Troubleshooting](#troubleshooting)
- [Known limits](#known-limits)
- [Where to go next](#where-to-go-next)
- [License](#license)

<a name="setup"></a>

## Get Started

Build a Bevy 0.20 app that prints `Ready` when the HUD loads.
Use Rust 1.97.1 or newer and follow Bevy's
[platform setup](https://bevy.org/learn/quick-start/getting-started/setup/).
For another Bevy version, see [Supported engines](#supported-engines).

### 1. Add the dependencies

Add these entries to your application's `Cargo.toml`.

```toml
[package.metadata.localization]
catalog = "assets/localizations/localization.toml"

[dependencies]
bevy = "0.20"
bevy_fluent_typed = { version = "0.6.0", features = ["codegen"] }

[build-dependencies]
bevy_fluent_typed = { version = "0.6.0", default-features = false, features = ["build"] }
```

### 2. Generate the Rust API

Create `build.rs` beside `Cargo.toml`. Cargo runs it to check translations
and generate accessors with [fluent_typed_codegen](https://github.com/SDA-31/fluent_typed_codegen).

```rust,ignore
fn main() -> std::process::ExitCode {
    bevy_fluent_typed::build()
}
```

<a name="add-the-translations"></a>

### 3. Add the translations

Create two files relative to `Cargo.toml`.

**`assets/localizations/localization.toml`**

```toml
source-language = "en"
default-language = "en"
translations-directory = "translations"
```

**`assets/localizations/translations/en/presentation/hud.ftl`**

```ftl
title = Ready
```

The path `presentation/hud.ftl` becomes the resource `texts::presentation::Hud`.
The key `title` becomes its method `msg_title()`.

<a name="run-a-complete-application"></a>

### 4. Run a complete application

Put these three blocks in order in `src/main.rs`. First, include the generated types.

```rust,ignore
use bevy::{asset::AssetPlugin, prelude::*};
use bevy_fluent_typed::LocalizationPlugin;

bevy_fluent_typed::translations!(mod texts);
```

Register the plugin and startup system. The manifest path already includes
`assets/`, so set Bevy's asset root to the package directory for `cargo run`.

```rust,ignore
fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(AssetPlugin {
            file_path: ".".into(),
            ..default()
        }))
        .add_plugins(LocalizationPlugin::<texts::Translations>::new(texts::manifest()))
        .add_systems(Startup, show_title)
        .run();
}
```

Request the catalog through a system parameter.

```rust,ignore
fn show_title(hud: Res<texts::presentation::Hud>) {
    println!("{}", hud.msg_title());
}
```

Run `cargo run`. A window opens and the terminal prints `Ready` once.
The startup system waits for the HUD and releases its request after it runs.
The [minimal example](examples/minimal/README.md) runs without a window.

## Live text

To show the title in the window, replace `show_title` with `spawn_title`
in the registration and replace the function with this code.

```rust,ignore
use bevy_fluent_typed::Localized;
use texts::presentation::Hud;

fn spawn_title(mut commands: Commands) {
    commands.spawn(Camera2d);
    commands.spawn((
        Text::default(),
        Localized::<Text, Hud>::new(|hud| hud.msg_title()),
    ));
}
```

To add Spanish, create `assets/localizations/translations/es/presentation/hud.ftl`
with `title = Listo` and rebuild. You can now switch languages in two ways.

- **At startup**, set `default-language = "es"` in `localization.toml` and run again.
  The [startup language](https://github.com/SDA-31/fluent_typed_codegen/blob/main/docs/configuration.md#catalog-settings)
  needs a translation directory or a locale table.
- **At runtime**, keep English as the default. Request Spanish from a system with
  `mut localization: ResMut<bevy_fluent_typed::Localization<texts::Translations>>`
  by calling `localization.set_locale(texts::Locale::Es)`.

The current language stays active until the requested catalogs are ready.
If loading fails, the old text stays visible.
[Follow one entity through three languages](examples/codegen/README.md).

## Explicit embedding

To ship translations inside the executable, replace `texts::manifest()`
with `texts::embed_manifest!()`. Keep `AssetPlugin` installed. You can also
[embed just the HUD](GUIDE.md#export-an-embedded-source-from-a-private-module).

## Supported engines

| Bevy | Normal dependency feature | Startup reader |
| --- | --- | --- |
| 0.20 | `bevy-0-20` (default) | `add_systems(Startup, show_title)` |
| 0.19 | `bevy-0-19` | `add_systems(Startup, show_title)` |
| 0.18 | `bevy-0-18` | `add_systems(Startup, show_title)` |
| 0.17 | `bevy-0-17` | `add_localized_startup_systems(show_title)` |
| 0.16.1 | `bevy-0-16` | `add_localized_startup_systems(show_title)` |

For older versions, match the backend to your app's Bevy minor. Disable defaults
on the normal `bevy_fluent_typed` dependency and enable `codegen` with that
backend. Keep the build dependency unchanged.
On 0.16.1 and 0.17, import `bevy_fluent_typed::LocalizationAppExt` for the
[startup helper](GUIDE.md#older-bevy-backends). The `spawn_title` binding
uses ordinary `Startup` on every backend.

## Troubleshooting

If a label stays empty, check the asset root and the catalog's
[loading status](GUIDE.md#handle-a-failed-load). The
[troubleshooting guide](docs/troubleshooting.md) covers build errors and missing files.

## Known limits

With `fluent-typed` 0.10.1, [nested element markers](docs/build.md#element-markers-in-translations)
can panic during formatting. Keep them at the top level in the same order across locales.
[File reloads](GUIDE.md#scheduling-and-reload-guarantees) publish each module independently.

<a name="language-changes-and-reloads"></a>
<a name="advanced-integrations"></a>
<a name="comparison-with-bevy_fluent"></a>
<a name="fluent-integrations-for-bevy"></a>

## Where to go next

- The [loading guide](GUIDE.md) covers automatic loading, manual requests and hot reload.
- For localized numbers, it's recommended to use [ICU4X](https://docs.rs/icu/).
  See [number formatting](docs/formatting.md) and the [runnable example](examples/icu/README.md).
- [Custom bindings](docs/bindings.md) update your own components.
- [Handwritten catalogs](GUIDE.md#without-code-generation) use the ECS integration without the generator.
- See how [bevy_fluent and bevy_fluent_typed](docs/README.md#fluent-integrations-for-bevy) read the same Fluent message.

## License

[MIT](LICENSE) covers the library and its examples.
