# bevy_fluent_typed

[![crates.io](https://img.shields.io/crates/v/bevy_fluent_typed)](https://crates.io/crates/bevy_fluent_typed)
[![docs.rs](https://img.shields.io/docsrs/bevy_fluent_typed)](https://docs.rs/bevy_fluent_typed/latest/bevy_fluent_typed/)
[![CI](https://img.shields.io/github/actions/workflow/status/SDA-31/bevy_fluent_typed/ci.yml?branch=main&label=CI&logo=github)](https://github.com/SDA-31/bevy_fluent_typed/actions/workflows/ci.yml)
[![MSRV](https://img.shields.io/crates/msrv/bevy_fluent_typed)](https://crates.io/crates/bevy_fluent_typed)
[![License](https://img.shields.io/crates/l/bevy_fluent_typed)](LICENSE)

`bevy_fluent_typed` brings typed [Fluent](https://projectfluent.org/) messages
to Bevy ECS. Read a catalog with `Res<Hud>` or bind a message to a `Text` entity.

```rust
Localized::<Text, Hud>::new(|hud| hud.msg_title())
```

In the default `Lazy` mode, the binding keeps a checked view of the HUD while
attached. The plugin updates the same `Text` component on language changes.

[fluent-typed](https://github.com/akesson/fluent-typed) generates typed Rust
methods from Fluent messages and formats them at runtime.
[fluent_typed_codegen](https://github.com/SDA-31/fluent_typed_codegen)
extends it with catalog modules, translation checks and locale inheritance.
Every Bevy backend uses its catalog types.

Your editor can suggest `hud.msg_title()`, and Rust checks each call.
You can also [use fluent-typed directly in `build.rs`](examples/fluent_typed/README.md)
and implement the Bevy provider yourself.

[Documentation](docs/README.md) · [API reference](https://docs.rs/bevy_fluent_typed/) ·
[Minimal example](examples/minimal/README.md) · [More examples](docs/README.md#run-an-example) ·
[Migration Guide](docs/migrations/README.md) · [Changelog](CHANGELOG.md)

## Contents

- [Get Started](#get-started)
- [Live text](#live-text)
- [Number formatting](#number-formatting)
- [Explicit embedding](#explicit-embedding)
- [Supported engines](#supported-engines)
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
manifest = "assets/localizations/localization.toml"

[dependencies]
bevy = "0.20"
bevy_fluent_typed = "0.6.0"

[build-dependencies]
bevy_fluent_typed = { version = "0.6.0", default-features = false, features = ["build"] }
```

### 2. Generate the Rust API

Create `build.rs` beside `Cargo.toml`. Cargo runs it to check translations
and generate the catalog and its Bevy resources.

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
translations-directory = "."
source-language = "en"
```

With `"."`, the generator looks for `en/` beside `localization.toml`.
The [startup language](https://github.com/SDA-31/fluent_typed_codegen/blob/main/docs/configuration.md#catalog-settings)
defaults to `source-language`.

**`assets/localizations/en/presentation/hud.ftl`**

```ftl
title = Ready
```

The path `presentation/hud.ftl` becomes the resource `texts::presentation::Hud`.
The key `title` becomes its method `msg_title()`.

<a name="run-a-complete-application"></a>

### 4. Run a complete application

Put these three blocks in order in `src/main.rs`. First, include the generated types.

```rust,ignore
use bevy::prelude::*;
use bevy_fluent_typed::LocalizationPlugin;

bevy_fluent_typed::translations!(mod texts);
```

Register the localization plugin after `DefaultPlugins`. Bevy loads
the HUD from `assets/localizations/en/presentation/hud.ftl`.

```rust,ignore
fn main() {
    App::new()
        .add_plugins(DefaultPlugins)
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
The [minimal example](examples/minimal/README.md) also binds the title to a
`Text` entity and runs without a window.

## Live text

To show the title in the window, add `.add_systems(Startup, spawn_title)`
before `.run()` and append this code to `src/main.rs`. You can keep `show_title`
for the terminal or remove its registration.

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

To add Spanish, create `assets/localizations/es/presentation/hud.ftl`
with `title = Listo` and rebuild. To switch at runtime, call
`localization.set_locale(texts::Locale::Es)` from a system that takes
`mut localization: ResMut<bevy_fluent_typed::Localization<texts::Translations>>`.

The current language stays active until the switch can complete.
[Follow one entity through three languages](examples/codegen/README.md).

Inside the binding, `hud` is a `&View<'_, Hud>`. Its `msg_title()` returns
`Result<String, FormatError>`. To [retry the label in another language](docs/bindings.md#choose-a-fallback)
and show a placeholder while waiting, replace the binding above with

```rust,ignore
Localized::<Text, Hud>::new(|hud| hud.msg_title())
    .with_fallback_locale(texts::Locale::En)
    .with_placeholder("—")
```

A system reading `Res<Hud>` requests a complete module separately. It can
share a complete translation with the binding. A partial translation can
serve the binding only. See [external language packs](GUIDE.md#install-an-external-language).

In `Lazy` mode, despawning a menu releases its labels' requests. Hiding
the menu keeps them active. In a language picker, use
[`with_locale` on each row](docs/multilocale.md#keep-each-language-name-in-its-own-language)
to keep “English” and “Español” visible in their own languages.

## Number formatting

For localized numbers, it's recommended to use [ICU4X](https://docs.rs/icu/) or
[ICU](https://unicode-org.github.io/icu/userguide/format_parse/).
Keep the original value in the binding and share formatters through a Bevy
resource. When the binding runs, choose the formatter for the leaf's `locale()`
and pass the formatted string to Fluent.

In the [ICU4X example](examples/icu/README.md#run), switching from English to
Spanish changes `Damage: 12,345.60` to `Daño: 12.345,60` on the same entity.
The [formatting guide](docs/formatting.md) explains how to reuse formatters
and handle percentages.

## Explicit embedding

To ship translations inside the executable, replace `texts::manifest()`
with `texts::embed_manifest!()`. Keep `AssetPlugin` installed.
The macro includes the prepared files for every locale. In `Lazy` mode,
the plugin still waits for a consumer before parsing a module.

To [embed just the HUD](GUIDE.md#export-an-embedded-source-from-a-private-module),
declare a constant next to `translations!` and pass `HUD` in place of `texts::manifest()`.

```rust,ignore
texts::embed_manifest! {
    pub const HUD = presentation::Hud;
}
```

## Supported engines

| Bevy | Normal dependency feature | Startup reader |
| --- | --- | --- |
| 0.20 | `bevy-0-20` (default) | `add_systems(Startup, show_title)` |
| 0.19 | `bevy-0-19` | `add_systems(Startup, show_title)` |
| 0.18 | `bevy-0-18` | `add_systems(Startup, show_title)` |
| 0.17 | `bevy-0-17` | `add_localized_startup_systems(show_title)` |
| 0.16.1 | `bevy-0-16` | `add_localized_startup_systems(show_title)` |

For older versions, match the backend to your app's Bevy minor. Disable defaults
on the normal `bevy_fluent_typed` dependency and enable the matching backend. Keep the build dependency unchanged.
On 0.16.1 and 0.17, import `bevy_fluent_typed::LocalizationAppExt` for the
[startup helper](GUIDE.md#older-bevy-backends). The `spawn_title` binding
uses ordinary `Startup` on every backend.

## Where to go next

<a name="language-changes-and-reloads"></a>

### Run an example

`minimal` and `codegen` use the same Cargo features and `bevy_fluent_typed::build()`.

- [`minimal`](examples/minimal/README.md) loads a HUD title from disk, binds it to `Text` and prints it once.
- [`codegen`](examples/codegen/README.md) embeds three translations and switches languages on the same `Text` entity.
- [Edit a translation while the app runs](examples/live_reload/README.md) or
  [follow the same resource through a language change](examples/live_reload/README.md#read-the-same-catalog-as-a-resource).
- [Track loading progress](examples/codegen/README.md#observe-native-loading-progress) or
  [wait for a menu to close](examples/codegen/README.md#wait-for-a-menu-to-close) before switching.
- [Share an item name](examples/bindings/README.md#one-item-in-the-world-and-inventory)
  between a world label and an inventory row with one `Msg`.
- [Build a BSN scene](examples/bsn/README.md) with localized text and buttons on Bevy 0.19 or 0.20.
- [Format damage and percentages](examples/icu/README.md) with a shared ICU4X resource.
- [Load a catalog from a named asset source](examples/asset_source/README.md) or
  [supply your own bytes](examples/codegen/README.md#supply-your-own-bytes) with generated accessors.
- [Generate methods with fluent-typed directly](examples/fluent_typed/README.md) and bind them to Bevy text.

<a name="advanced-integrations"></a>

### Explore the guides

- The [loading guide](GUIDE.md) covers automatic module lifetime, manual requests and
  [preloading a screen](GUIDE.md#preload-a-future-screen).
- [Bind your own components](docs/bindings.md), add accessible labels and choose a cache policy.
- [Bind text spans and button captions](docs/bsn.md) in BSN scenes.
- [Custom asset sources](docs/asset-sources.md) let you read from archives and network storage.
- The [build API](docs/build.md) covers feature selection and [checking a language pack](docs/build.md#verify-a-language-pack).
  The [generated catalog API](https://github.com/SDA-31/fluent_typed_codegen/blob/main/docs/catalogs.md)
  explains how file paths and keys become Rust types and methods.
- [Performance](docs/performance.md) describes skipped work, cache tradeoffs and measured refresh costs.

<a name="troubleshooting"></a>
<a name="known-limits"></a>

For build errors or missing labels, see [Troubleshooting](docs/troubleshooting.md)
and [Known limits](docs/troubleshooting.md#known-limits).

Browse the [Rust API](https://docs.rs/bevy_fluent_typed/) or
[build it locally](docs/build.md#local-api-reference). For an existing app,
check the [changelog](CHANGELOG.md) and the [Migration Guide](docs/migrations/README.md).

<a name="comparison-with-bevy_fluent"></a>
<a name="fluent-integrations-for-bevy"></a>

See how [bevy_fluent and bevy_fluent_typed](docs/README.md#fluent-integrations-for-bevy) read the same Fluent message.

## License

[MIT](LICENSE) covers the library and its examples.
