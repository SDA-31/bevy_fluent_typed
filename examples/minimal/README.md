# Bind a HUD title to a text entity

[main.rs](src/main.rs) passes `texts::manifest()` to the plugin so Bevy loads
the English HUD from disk. `AssetPlugin::default()` supplies the `assets/`
root. The plugin requests `localizations/en/presentation/hud.ftl` from it.
Two startup systems use the same message.

- `spawn_title` creates a `Text` entity. Its `Localized<Text, Hud>` binding
  requests a checked view and returns the result of `hud.msg_title()`.
- `show_title` requests a complete `Res<Hud>`, prints the direct result of
  `hud.msg_title()` once and requests exit.

One complete file can serve both requests. A label on its own does not
publish a full resource.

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

The [codegen example](../codegen) uses the same Cargo features and `build.rs`.
It embeds the translations and switches languages on an existing label.
You can also [switch languages with files on disk](../live_reload/README.md#switch-languages).

See how to [display the title in a window](../../README.md#live-text) or
[register systems on older Bevy versions](../../README.md#supported-engines).
