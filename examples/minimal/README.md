# Bind a HUD title to a text entity

[main.rs](src/main.rs) uses the same message in two startup systems.

- `spawn_title` creates a `Text` entity. Its `Localized<Text, Hud>` binding
  requests the HUD and fills the text when the translation is ready.
- `show_title` waits for `Res<Hud>`, prints `hud.msg_title()` once and requests exit.

Run the example from the repository root. It prints `Ready` and exits without
opening a window. The [test](src/tests.rs) checks the title on the entity itself.

```sh
cargo run --locked --manifest-path examples/minimal/Cargo.toml
```

## Where do `Hud` and `msg_title()` come from?

[Cargo.toml](Cargo.toml) points to [localization.toml](assets/localizations/localization.toml).
With `translations-directory = "."`, the generator finds `en/` beside that file.
[build.rs](build.rs) turns the path [presentation/hud.ftl](assets/localizations/en/presentation/hud.ftl)
into `presentation::Hud` and the key `title` into `msg_title()`.
The `translations!` macro includes those types and methods in `mod texts`.

If loading or validation fails, `report_failure` prints the error and exits
with a nonzero status. On Bevy 0.16.1 use `EventWriter<AppExit>` for exit requests.

Next, [display the title in a window](../../README.md#live-text),
[switch languages](../codegen) or [check registration for older Bevy versions](../../README.md#supported-engines).
