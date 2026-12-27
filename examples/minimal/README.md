# Read one message at startup

Run this command from the repository root. The program prints `Ready` once and
exits without opening a window.

```sh
cargo run --locked --manifest-path examples/minimal/Cargo.toml
```

1. [hud.ftl](assets/localizations/en/presentation/hud.ftl)
   contains one message, `title = Ready`.
2. [Cargo.toml](Cargo.toml) points to [localization.toml](assets/localizations/localization.toml).
   With `translations-directory = "."`, the generator finds `en/` beside that file.
   [build.rs](build.rs) generates the `presentation::Hud` catalog from the file
   path and the `msg_title()` method from the message key.
3. In [main.rs](src/main.rs), `translations!` includes the generated code.
   The plugin loads the HUD because `show_title` requests it through `Res`.
   Once the catalog is ready, Bevy runs the system and the example exits.
   If loading or validation fails, `report_failure` runs in `Update`, prints
   the error and exits with a nonzero status.

For a windowed application and earlier Bevy versions, follow the
[quickstart](../../README.md#setup). On Bevy 0.16.1, the console exit parameter
also uses `EventWriter<AppExit>` in place of `MessageWriter<AppExit>`.

Next, [switch languages on a text entity](../codegen) or
[edit a translation while the app runs](../live_reload).
