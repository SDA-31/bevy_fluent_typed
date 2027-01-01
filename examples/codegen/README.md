# Switch languages on a text entity

The default binary embeds three translations with `texts::embed_manifest!`.
It prints the greeting from one `Text` entity in English, then calls
`set_locale` to show the same label in Spanish and Russian.

The [minimal example](../minimal) loads a title from disk and prints it once.
Both examples use the same Cargo features and `bevy_fluent_typed::build()`.
You can also [switch languages with files on disk](../live_reload/README.md#switch-languages).

## Run

Run these commands from the repository root.

```sh
cargo run --locked --manifest-path examples/codegen/Cargo.toml
cargo test --locked --manifest-path examples/codegen/Cargo.toml
```

The program runs without a window and exits after the third greeting.
[tests/output.rs](tests/output.rs) checks all three lines.

The other binaries use the same generated API to
[supply bytes](#supply-your-own-bytes), [track progress](#observe-native-loading-progress)
or [wait for a menu to close](#wait-for-a-menu-to-close).

## Follow a message from Fluent to Bevy

1. Open [greeting.ftl](assets/localizations/en/ui/greeting.ftl).
   The path `ui/greeting.ftl` gives the catalog its type, `texts::ui::Greeting`.
   The message key `hello` gives it the method `msg_hello()`.
2. [Cargo.toml](Cargo.toml) points to [localization.toml](assets/localizations/localization.toml).
   [build.rs](build.rs) calls `bevy_fluent_typed::build()`, which runs
   [fluent_typed_codegen](https://github.com/SDA-31/fluent_typed_codegen)
   to generate the Rust API. The example uses `bevy_fluent_typed` for both
   dependencies. Select a backend on the normal dependency and enable only `build`
   on the build dependency.
3. In [main.rs](src/main.rs), `translations!` includes the generated code
   and `embed_manifest!` bundles the translation files. The plugin loads
   `Greeting` when the `Localized` binding requests it.
4. In [greeting.rs](src/greeting.rs), `spawn_greeting` binds `msg_hello()`
   to a label at startup. When Bevy publishes a catalog, the binding updates
   `Text` in `PostUpdate`. In `Last`, `show_greeting` prints the label and
   requests the next language.

For naming rules, see the generator's
[Generated catalog API](https://github.com/SDA-31/fluent_typed_codegen/blob/main/docs/catalogs.md#naming-and-references).
For a message that takes an argument, follow the [ICU4X example](../icu/README.md).
You can also [generate methods directly with fluent-typed](../fluent_typed) or try [live edits](../live_reload).

## Use this setup in your project

The local dependency in this example tests the current checkout. For a new
application, follow the [registry setup](../../README.md#setup). When editing
both libraries, configure the [local generator override](../../docs/build.md#work-on-local-checkouts).

For Bevy 0.16.1–0.19, disable defaults and select the matching backend on the
normal dependency. Leave the build dependency unchanged. The required-resource
byte validation test uses native registration on 0.18–0.20. Bevy 0.16.1 and
0.17 need [registration helpers](../../GUIDE.md#older-bevy-backends), which
the maintainer runner applies only to its copies of the example.
On Bevy 0.16.1, use `EventWriter<AppExit>` in place of `MessageWriter<AppExit>`
and keep `.write(...)`.

## Supply your own bytes

Keep the same generated types and build script:

```sh
cargo run --manifest-path examples/codegen/Cargo.toml --bin bytes
```

[src/bin/bytes.rs](src/bin/bytes.rs) passes `(Locale, Greeting::PATH, bytes)` tuples
to `LocalizationPlugin::from_bytes` and runs the same [systems](src/greeting.rs).
It embeds the files with `include_bytes!` and needs no runtime manifest or
`AssetPlugin`. The plugin retains the buffers for repeat loads.
Default Lazy requests the greeting scope through
the inserted `Localized<Text, Greeting>` binding and keeps it ready while that
binding exists. World inspection alone does not create demand. For on-demand
file reading and module lifetime, use [Lazy](../../GUIDE.md#automatic-module-lifetime)
and Bevy's asset system;
custom storage belongs in an [asset source](../../docs/asset-sources.md).

## Recover an older language pack

Run the [menu test](../../tests/consumer/catalog/external.rs) from the
repository root. It uses a separate [menu catalog](../../tests/consumer/external/en/menu.ftl)
and replaces its bytes while the same application runs.

```sh
cargo test --locked --manifest-path tests/consumer/Cargo.toml --test catalog external::an_installed_menu_recovers
```

Select `"es-AR".parse::<Locale>()?` in `Localization::new` and install
`LocalizationPlugin::<Translations>::from_loader(partial(load_pack))`.
Here `load_pack` stands for the application's async reader of a language
and module path. See [byte loaders](../../GUIDE.md#accept-an-incomplete-translation)
for setup. The first `es-AR/menu.ftl` contains just one line.

```ftl
play = Empezar
```

Give each button its own binding so one can use Spanish without switching
the entire menu.

```rust,ignore
type Button = Localized<Text, Menu>;

let play = Button::new(|menu| menu.msg_play()).with_fallback_locale(Locale::Es);
let settings = Button::new(|menu| menu.msg_settings())
    .with_fallback_locale(Locale::Es)
    .with_placeholder("—");
commands.spawn((Text::default(), play));
commands.spawn((Text::default(), settings));
```

The first button shows “Empezar”. The other shows “—” until
[Spanish](../../tests/consumer/external/es/menu.ftl) supplies “Ajustes”.
In a windowed app, delay that response and check the dash at the actual
button size and font. The headless test checks the string only.

To identify the missing translation, run this system after refresh and
give the resulting line to the pack maintainer.

```rust,ignore
use bevy_fluent_typed::{BindingFailure, BindingStatus, FormatError, binding_summary};

fn report_menu(labels: Query<(Entity, &Button)>) {
    for group in binding_summary(labels.iter()).groups {
        if let BindingStatus::Ready {
            locale,
            fallback_cause: Some(BindingFailure::Message {
                error: FormatError::Excluded(entry), ..
            }),
        } = group.status {
            eprintln!("{} {} {} -> {locale}", group.requested_locale, entry.path, entry.key);
        }
    }
}
```

```text
es-AR menu.ftl settings -> es
```

Add `settings = Ajustes` to `es-AR/menu.ftl`. After installing the new
bytes, send `ReloadCatalogs::<Translations>::default()`. Both buttons
still show the same text. Check that the summary is now empty and that
`settings` reports `Ready` for `es-AR` with `fallback_cause: None`.
No rebuild or change to the selected language is needed.

## Observe native loading progress

The separate file-backed demonstration adds one root
`LocalizationProgressPlugin`, automatically providing views for its generated
UI group and greeting leaf. It uses the default backend and the same build dependency.

```sh
cargo run --manifest-path examples/codegen/Cargo.toml --bin progress
```

[progress.rs](src/bin/progress.rs) reads native
`Res<LocalizationProgress<texts::ui::Greeting>>` for its change-gated presentation
observer. The `switch_language` system reads the root view in `Last`.
The example orders PostUpdate observation after `LocalizationSystems::Progress`.
Root counts follow current demand; leaf counts describe its fixed unique schema,
including unrequested leaves. Preparation readiness is provider-wide in both
views because a locale commit affects the provider, not one leaf.
This demonstration uses Full to request every module. It prepares Spanish
while English remains active, confirms the switch once at `Ready`, checks
`CommitPending`, then waits for publication. An automatic switch back to
English skips `Ready`. Idle frames leave the observer unchanged. Progress
reports the latest module counts and phase, so a transition between two
observations can pass unseen.

The runner uses the default `assets/` root with `texts::manifest()`.
[tests/progress.rs](tests/progress.rs) uses controlled asynchronous byte loads to
verify pending/ready snapshots, manual commit, target failure/cancellation,
quiet change detection and group-only recursive selection with the same generated
provider. The group test includes its aliased greeting leaf, excludes the root
and starts no translation I/O. No Cargo progress feature
is needed. Without a progress plugin, ordinary examples have no native progress resource
or recurring tracker. Passive count queries and `diagnostics()` do not
activate it. See [loading progress](../../GUIDE.md#observe-loading-progress) for your
application's UI and [optional module details](../../GUIDE.md#optional-module-details)
when individual paths or attempt errors are needed.

## Wait for a menu to close

Run the [transition example](src/bin/transition.rs) with and without a
simulated 300 ms closing animation.

```sh
cargo run --manifest-path examples/codegen/Cargo.toml --bin transition
cargo run --manifest-path examples/codegen/Cargo.toml --bin transition -- --instant
```

This headless application uses `App::run()`. A hidden HUD binding already
owns its Lazy request. The readiness check uses `status::<View<Greeting>>()`
for that label. `Update` checks both the animation and preparation,
independently of the progress display. Once both are ready, the application
confirms the switch and keeps processing frames. It checks the active locale
after `Publish` and the same entity's translated text after `Refresh` before
revealing the HUD. Both commands should print `¡Hola!` and exit successfully.
The example reports a load failure through its error chain and exits with
an error if the transition times out.

Use [automatic selection](../../GUIDE.md#switch-automatically) for a simple
language picker. If a future screen has no bindings yet, see
[preloading](../../GUIDE.md#preload-a-future-screen).

## Control text updates explicitly

The [ownership guide](../../docs/bindings.md#cases-that-do-not-establish-automatic-ownership)
explains how ordinary `Text`/`AccessibleLabel` components remain under application
control. Read the catalog through `Res<Scope>` and pass the resolved String to
your component when the application chooses to update it.

The [owned-source integration test](tests/owned_source.rs) demonstrates passing
application-acquired buffers through generated checked parsers without AssetServer,
including live language changes. `from_loader` transfers fresh buffers;
retained shared input remains the purpose of the separate `bytes` example.

[MIT](LICENSE).
