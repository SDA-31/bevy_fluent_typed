# bevy_fluent_typed documentation

[Get Started](../README.md#get-started) shows how to read a HUD catalog in a
Bevy system and bind a title to a text entity. If you're upgrading, choose
your version in the [Migration Guide](migrations/README.md).

## Use catalogs in Bevy

| I want to… | Start here |
| --- | --- |
| Read one catalog from a system | [Resource access and readiness](../GUIDE.md#read-resources-and-handle-readiness) |
| Run a system once its translations are ready | [Startup strategies](../GUIDE.md#startup-strategies) |
| Load only the modules a screen uses | [Automatic module lifetime](../GUIDE.md#automatic-module-lifetime) |
| Prepare a screen before opening it | [Preloading](../GUIDE.md#preload-a-future-screen) |
| Show a loading indicator | [Loading progress](../GUIDE.md#observe-loading-progress) |
| Switch languages as soon as the catalogs are ready | [Automatic switching](../GUIDE.md#switch-automatically) |
| Wait for an animation before switching | [Manual confirmation](../GUIDE.md#confirm-after-an-animation) |
| Show two languages at once | [Per-binding locales](multilocale.md) |
| Install a language after building | [External languages and source order](../GUIDE.md#install-an-external-language) |
| Choose a different language for one branch | [Scope commands](multilocale.md#choose-a-language-for-a-branch) |
| Keep working messages from an older pack | [Partial loading](../GUIDE.md#accept-an-incomplete-translation) |
| Retry a missing label and show a placeholder | [Binding fallbacks](bindings.md#choose-a-fallback) |
| Identify which labels used a fallback | [Binding summaries](bindings.md#inspect-a-label) |
| Update my own component | [Custom bindings](bindings.md) |
| Format decimals and percentages | [Number formatting](formatting.md) |
| Track down an empty label or a build error | [Troubleshooting](troubleshooting.md) |
| Check the limits of reloading, module size and formatting | [Known limits](troubleshooting.md#known-limits) |

## Configure and ship translations

- [Build API](build.md) covers Cargo features, `build.rs` and the manifest.
  See [fluent_typed_codegen](https://docs.rs/fluent_typed_codegen/) for
  [catalog settings](https://github.com/SDA-31/fluent_typed_codegen/blob/main/docs/configuration.md#catalog-settings)
  and [generated types and methods](https://github.com/SDA-31/fluent_typed_codegen/blob/main/docs/catalogs.md).
- [Choose generated files](build.md#choose-generated-files) to review Rust in `src/` or [load a combined FTL file](build.md#load-a-combined-ftl-file).
- [Embed the whole catalog](../README.md#explicit-embedding) or
  [select one module](../GUIDE.md#export-an-embedded-source-from-a-private-module).
- [Custom asset sources](asset-sources.md) cover archives and network storage.
  You can also [supply bytes](../GUIDE.md#custom-byte-sources) and keep generated accessors.
- [Verify a language pack](build.md#verify-a-language-pack) before shipping it.
  The [reload guide](../GUIDE.md#scheduling-and-reload-guarantees) explains when a file change becomes visible.
- [Custom Bevy providers](../GUIDE.md#custom-bevy-providers) connect your own catalog to ECS bindings.

## Run an example

Both `minimal` and `codegen` use the default backend and enable `build` only
on the build dependency. Each example includes its own run command.

- [`minimal`](../examples/minimal/README.md) loads a HUD title from disk, binds it to `Text` and prints it once through `Res<Hud>`.
- [`codegen`](../examples/codegen/README.md) embeds three translations and prints the label after each language change.
- [Live reload](../examples/live_reload/README.md) picks up edits to FTL files with the `watch` feature.
- [ICU4X](../examples/icu/README.md) formats decimals and percentages as the language changes.
- [Component bindings](../examples/bindings/README.md) update text and a custom component.
- [BSN scenes](../examples/bsn/README.md) bind text before the catalog is ready.
- [Asset source](../examples/asset_source/README.md) reads translations from memory.
- [Direct fluent-typed integration](../examples/fluent_typed/README.md) uses a generated greeting and a handwritten Bevy provider.

## Fluent integrations for Bevy

In the **bevy_fluent_typed** quickstart, you write `title = Ready` in
`presentation/hud.ftl`. The build script generates `hud.msg_title()`.
A system can read `Res<Hud>` directly, or a `Localized<Text, Hud>` binding
can keep the title up to date.

With [bevy_fluent 0.16.0](https://docs.rs/crate/bevy_fluent/0.16.0), a system can
look up the same key at runtime with `localization.content("title")`. The lookup
follows the configured fallback chain. Your system writes the result to the UI.

## ES Fluent

Where do you define a greeting and its arguments?

**Fluent → Rust** with `bevy_fluent_typed`. Write
`hello = Hello, { $name }!` in [hud.ftl](../examples/bsn/assets/localizations/en/presentation/hud.ftl).
The build script uses `fluent_typed_codegen` to generate the `Hud` catalog
and its typed `msg_hello` method. Your system calls `hud.msg_hello("Ada")`.

**Rust → Fluent** with [ES Fluent 0.23.0](https://docs.rs/crate/es-fluent/0.23.0).
Define a Rust struct `Hello` with a `name: String` field and derive `EsFluent`.
The CLI generates the `hello` entry and its `$name` placeholder in the fallback
FTL file. Translators supply the wording.

The Rust message type can be used with different managers. In Bevy,
[es-fluent-manager-bevy](https://docs.rs/crate/es-fluent-manager-bevy/0.23.0)
can update a `Text` component from `FluentText<Hello>` when the language changes.
Derive `BevyFluentText` on `Hello` to register it.

## Reference

- [Rust API](https://docs.rs/bevy_fluent_typed/) and [local Rustdoc](build.md#local-api-reference)
- [Supported engines](../README.md#supported-engines) and [registration on older backends](../GUIDE.md#older-bevy-backends)
- [BSN scenes](bsn.md) and built-in `AccessibleLabel` bindings require Bevy 0.19 or 0.20.
  These versions also enforce catalog immutability in ECS.
- [Performance](performance.md) covers refresh costs and cache policies.
- [Changelog](../CHANGELOG.md) and [compatibility checks](../tools/compatibility/README.md)
