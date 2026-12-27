# Edit translations while the app runs

From the repository root, start the file watcher.

```sh
cargo run --locked --manifest-path examples/live_reload/Cargo.toml -- --watch
```

The terminal prints `Pilot Ada`. Open
[hud.ftl](assets/localizations/translations/en/presentation/hud.ftl), change
`detail = Pilot { $name }` to `detail = Captain { $name }` and save. You should
see `Captain Ada` without restarting. Restore the original line and press Ctrl+C
to stop watching.

[main.rs](src/main.rs) attaches `Localized<Text, Hud>` to a single label. The
binding supplies the pilot name whenever the translation changes.
[console.rs](src/console.rs) prints changed text and reports rejected edits.
If you misspell `$name`, the last valid text stays visible until you fix the file.

## Switch languages

Run the same application without `--watch` to see the label in English, Spanish
and Russian. The application exits after the last language.

```sh
cargo run --locked --manifest-path examples/live_reload/Cargo.toml
```

[Cargo.toml](Cargo.toml) enables `watch` on the runtime dependency.
The file-backed plugin reads translations relative to this example's directory.
To watch a different language, set `default-language` in
[localization.toml](assets/localizations/localization.toml) and rebuild.

## Read the same catalog as a resource

```sh
cargo run --locked --manifest-path examples/live_reload/Cargo.toml --bin typed_resources
```

[typed_resources.rs](src/bin/typed_resources.rs) embeds the same files. It
inserts `Localization` before registering the plugin, so it starts in English
even if you changed `default-language` for `--watch`. It reads
`Translations → Presentation → Hud` at startup, then switches to Spanish.
The HUD resource and the existing label both change.

Rebuild to pick up file edits in this binary. For Bevy 0.16.1 or 0.17, use the
[startup helper](../../GUIDE.md#older-bevy-backends) to register `show_hud`.

For a single startup message, see the [minimal example](../minimal).
For file watching and reload guarantees, see the
[loading guide](../../GUIDE.md#scheduling-and-reload-guarantees).
