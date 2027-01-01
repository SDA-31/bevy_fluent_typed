# Edit translations while the app runs

From the repository root, start the file watcher.

```sh
cargo run --locked --manifest-path examples/live_reload/Cargo.toml -- --watch
```

The terminal prints `Pilot Ada`. Open
[hud.ftl](assets/localizations/en/presentation/hud.ftl), change
`detail = Pilot { $name }` to `detail = Captain { $name }` and save. You should
see `Captain Ada` without restarting. Restore the original line and press Ctrl+C
to stop watching.

[main.rs](src/main.rs) attaches `Localized<Text, Hud>` to a single label. The
binding supplies the pilot name whenever the translation changes.
[console.rs](src/console.rs) prints changes in `Last`, after the binding updates
`Text` in `PostUpdate`. A separate system reports rejected edits.
If you misspell `$name`, the last valid text stays visible until you fix the file.

## Switch languages

Run the same application without `--watch` to see the label in English, Spanish
and Russian. The application exits after the last language.
`hud_ready` checks `language.status::<View<Hud>>()` because the label
requests a checked view independently of any complete resource.

```sh
cargo run --locked --manifest-path examples/live_reload/Cargo.toml
```

[Cargo.toml](Cargo.toml) enables `watch` on the runtime dependency.
The watcher uses this example's directory as its asset root. An
[explicit manifest](../../docs/asset-sources.md#explicit-addresses) keeps the
path relative to that directory even when you run the executable outside Cargo.
The watcher starts in English, the source language. To watch the
[Spanish HUD](assets/localizations/es/presentation/hud.ftl), add
`default-language = "es"` to [localization.toml](assets/localizations/localization.toml)
and run the command again with `--watch`.

## Read the same catalog as a resource

```sh
cargo run --locked --manifest-path examples/live_reload/Cargo.toml --bin typed_resources
```

[typed_resources.rs](src/bin/typed_resources.rs) embeds the same files. It
inserts `Localization` before registering the plugin, so it starts in English
even if you changed `default-language` for `--watch`. It reads
`Translations → Presentation → Hud` at startup, then switches to Spanish.
The HUD resource and the existing label both change.

Rebuild to pick up file edits in this binary.

On [Bevy 0.16.1 and 0.17](../../GUIDE.md#older-bevy-backends), import
`bevy_fluent_typed::LocalizationAppExt` and register both catalog readers
with the helpers below. The startup system releases the full catalog after
it runs. The label keeps a checked view, while `switch_language` needs
its own `Res<Hud>` for the next language.

```rust
app.add_localized_startup_systems(show_hud)
    .add_localized_systems(Last, switch_language);
```

On 0.16.1, use `EventWriter<AppExit>` in place of `MessageWriter<AppExit>`
in both binaries.

For a single startup message, see the [minimal example](../minimal).
For file watching and reload guarantees, see the
[loading guide](../../GUIDE.md#scheduling-and-reload-guarantees).
