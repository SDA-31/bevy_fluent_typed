# Troubleshooting

## Inspect a rejected module

The event and module status share the cause of the same attempt. When a
generated provider rejects new bytes, the last good text remains available.
Log the failure first, then inspect the generated type if you need details.

```rust
fn report(failure: &bevy_fluent_typed::ModuleFailure) {
    eprintln!("{failure}");
    if let Some(error) = failure.as_error().downcast_ref::<texts::LoadError>() {
        if let Some(schema) = error.schema_error() {
            eprintln!("{schema}");
        }
    }
}
```

On a generated `texts::LoadError`, use `schema_error()` for structural
problems, `l10n_error()` for Fluent violations or `utf8_error()` for the
byte offset. A custom provider can return its own error type.

For `SchemaError::Mismatches`, each `SchemaMismatch` identifies a key.
For a known key, `info` points to the descriptor's `MessageInfo`. Compare
its `arguments` with the offending references in `unexpected`. Each
`UnexpectedReference` includes the line and column in the supplied file.
These types are available directly from `bevy_fluent_typed`.
See the [generator's diagnostics](https://github.com/SDA-31/fluent_typed_codegen/blob/main/docs/errors.md#inspect-a-module-error).

## The build fails

| Symptom | What to check |
| --- | --- |
| `translations!` cannot find generated output | Enable `build` on the build dependency and return `bevy_fluent_typed::build()` from [build.rs](../README.md#2-generate-the-rust-api). |
| A module or method is missing | Define it in the source language, complete the other translations and rebuild. A runtime file edit cannot add Rust methods. |
| Cargo reports incompatible Bevy APIs | Enable exactly one [backend](../README.md#supported-engines) on the normal dependency. Avoid `--all-features`. Keep the build dependency free of backend features. |
| Cargo cannot find the `diagnostics` feature | Remove that feature from dependency lists and command lines. Diagnostic methods are available on every backend. |
| A closure taking `&Menu` no longer compiles | Infer the argument or take `&View<'_, Menu>`. Return the method's `Result`. See [binding migration](migrations/README.md#move-bindings-to-060). |
| The quickstart fails in an existing project | Check [both dependency entries](../README.md#1-add-the-dependencies) and the [Migration Guide](migrations/README.md). |

## An embedded selector is rejected

Use the same crate version for both dependencies. Call `texts::embed_manifest!()`
to include the entire tree, or declare constants to select specific scopes.

```rust,ignore
texts::embed_manifest! {
    pub const HUD = presentation::Hud;
}
```

Pass `HUD` to `LocalizationPlugin::<texts::Translations>::new(HUD)`.
Selectors use paths relative to the generated tree. Omit the `texts::` prefix,
generic arguments and imported aliases. Select `Presentation` for a group or
`Translations` for the root. To share the source between crates,
[export the constant](../GUIDE.md#export-an-embedded-source-from-a-private-module).

Each selected module includes the prepared bytes for every known locale.
Unselected files stay out of the binary, even in debug builds. Embedded bytes
remain in memory for the life of the process. Parsed catalogs follow the usual
[loading rules](../GUIDE.md#choose-what-stays-loaded).

## A resource is missing or a label stays empty

For a generated HUD, check `localization.status::<Hud>()` for a complete
resource and `localization.status::<View<Hud>>()` for a binding. A working
label can coexist with an unloaded resource. Inspect the requested language
with `localization.for_locale(locale).diagnostics::<View<Hud>>()`.
The `usable` field tells you whether an earlier version survived a failed load.
If the load failed, [inspect the failure](../GUIDE.md#handle-a-failed-load).
If the module was never requested, check the loading mode.

- In `Lazy`, an inserted binding requests its own scope. A binding to the root
  waits for the entire tree. Use the narrowest scope that supplies the message.
- On Bevy 0.18–0.20, a system reading `Res<Hud>` requests the HUD in `Lazy`.
  For startup systems, keep the default [deferred strategy](../GUIDE.md#startup-strategies).
  On 0.16.1 and 0.17, use the [registration helpers](../GUIDE.md#older-bevy-backends).
  A `World::get_resource` lookup never requests a module.
- In [Manual mode](../GUIDE.md#manual-loading), call `load` or acquire a lease with `hold`.

If the view is ready, [inspect the binding](bindings.md#inspect-a-label).
A missing key in a partial file can still prevent that message from
formatting. A waiting or failed label shows its placeholder, empty by
default. A `Ready` label may be using another language. To trace a single
key through a pack update, try the [recovery example](../examples/codegen/README.md#recover-an-older-language-pack).

## Bevy cannot find a file

With `texts::manifest()`, keep the default `assets/` root for the
[quickstart](../README.md#get-started). The plugin removes that prefix
once from the package path. Check the [path examples](asset-sources.md#file-paths)
if you changed the root.

If an explicit address produces `assets/assets/`, drop the first `assets/`
from the address passed to the plugin. For example, use this manifest
with the default root and `translations-directory = "."`.

```rust,ignore
let manifest = bevy_fluent_typed::LocalizationManifest::from_config(
    texts::manifest().config().clone(),
    "localizations/localization.toml",
);
```

With `translations-directory = "."`, Bevy requests
`localizations/en/presentation/hud.ftl`. The [runtime origin](build.md#manifest-configuration)
only supplies the base for that address. The app uses the configuration compiled into the generated manifest.

At `ModuleFailureStage::Address`, compare the translation directory with
the asset root. For example, `../shared` lies outside `assets/`. Set
`AssetPlugin.file_path` to `../shared` if that is your asset root, supply
an explicit address inside the source, or [use a named source](asset-sources.md#explicit-addresses).

For a language pack, [check the prepared files](build.md#verify-a-language-pack).
There is no automatic search for a parent language. The application can
[provide additional sources](../GUIDE.md#accept-an-incomplete-translation)
for a language or [select a fallback](bindings.md#choose-a-fallback).
Waiting for a slow source alone does not trigger a retry.

## An edit has no effect

- After changing **TOML**, rebuild the quickstart or supply a new manifest at startup.
  The plugin keeps the configuration it received during setup.
- For **FTL files**, enable `watch` for filesystem notifications or
  [request a reload](../GUIDE.md#change-language-and-reload-files).
  [Try editing a label](../examples/live_reload/README.md) and check the log
  for rejected changes.
- If you **embed translations**, rebuild the executable to include the changed bytes.

## Known limits

### A reload updates only part of a screen

The plugin reloads each file in the active language independently. If one
file fails validation, its previous translation stays visible while changes
to other files can appear. Keep messages that must change together in the
same module. A language switch waits for all affected consumers to have
usable data, including any required fallback for a missing module.
See [scheduling and reload guarantees](../GUIDE.md#scheduling-and-reload-guarantees)
for overlapping requests.

### Loading one message loads the whole file

Each leaf catalog holds one complete FTL file. Split a large catalog into
modules by screen or feature and request the smallest scope you need.
In `Lazy` mode, [removing the last consumer](../GUIDE.md#automatic-module-lifetime)
allows the plugin to release the parsed module. Embedded source bytes stay
in the executable.

### Formatting panics inside a generated method

With `fluent-typed` 0.11.0, a translation can pass validation with an
`(Element)` marker nested inside a select expression. Keep markers at the top
level in the same order in every locale, including updates delivered after the
build. Use the checked `View` in bindings to propagate formatting errors.
The generator guide shows
[a working translation and one that panics](https://github.com/SDA-31/fluent_typed_codegen/blob/main/docs/errors.md#a-structured-message-panics-after-successful-validation).
