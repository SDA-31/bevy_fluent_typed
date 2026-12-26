# Typed resources, text bindings and live edits

For the smallest starting point, use [codegen](../codegen).
[Without codegen](../no_codegen) is an advanced handwritten-provider example. This larger example shows language-switchable Bevy
text, typed resources and real filesystem hot reload. It runs without a window
or GPU. English, Spanish and Russian catalogs are included.

## Run

From this repository:

These commands use generator 0.3.0 from the registry. When editing both libraries,
configure the [local generator override](../../docs/build.md#work-on-local-checkouts).
For a new application using this API, follow the [root quickstart](../../README.md#setup).

```sh
cargo run --manifest-path examples/minimal/Cargo.toml
cargo run --manifest-path examples/minimal/Cargo.toml -- --watch
cargo run --manifest-path examples/minimal/Cargo.toml --bin typed_resources
cargo test --manifest-path examples/minimal/Cargo.toml
```

In an enclosing workspace, the package is `localization-example`; add
`--locked --offline` after resolving dependencies.

## Start here

- [main.rs](src/main.rs): generated `texts`, plugin setup, a deferred
  `Localized<Text, texts::Ui>` binding and language changes.
- [typed_resources.rs](src/bin/typed_resources.rs): the shorter resource-focused
  walkthrough. It shows `Res<texts::Translations>` with chained
  `Translations → Presentation → Hud` borrows and the same text entity after a
  language switch. This binary explicitly embeds source bytes and parses the selected
  language during an update. Its one-time root resource consumer supports the
  chained navigation demonstration; the HUD binding retains only its own scope afterward.
- [console.rs](src/console.rs): the default binary's terminal runner and load
  diagnostics. This is headless application plumbing, not a localization API.
- [build.rs](build.rs): the explicit generation call; `translations!` only
  includes its output.
- [tests/](tests): contract, resource, watcher and formatting regressions. Start
  with [tests/README.md](tests/README.md) when looking for verification.

Default Lazy on Bevy 0.18–0.20 loads scopes owned by inserted bindings and native
`Res<Scope>` systems registered with ordinary `add_systems`. Deferred startup
runs the one-time resource consumer when ready; plain world inspection is passive. The default binary
waits for successful file loads, prints the bound
text, switches through every discovered language and exits. Watch mode keeps the
English label alive: edit `assets/localizations/translations/en/ui.ftl` **inside
this example**. Valid edits print to the terminal; invalid edits print a diagnostic
and retain the previous text. Stop watch mode with Ctrl+C. Neither command edits
the example's files.

## Configuration

[Cargo.toml](Cargo.toml) deliberately renames `bevy_fluent_typed` to
`localization_runtime` in both dependency sections. The normal dependency enables
`codegen` and `watch`; the same crate's build-dependency disables defaults and
enables only `build`. The build adapter lives inside the public crate.
Repository-local paths test this checkout.
External applications use the [application setup](../../README.md#setup).

The normal dependency selects Bevy 0.20 by default. To use another supported
backend, disable its defaults and select that backend feature; leave the
build-dependency unchanged. Native resource discovery and Deferred startup work
on 0.18–0.20. Bevy 0.16.1 and 0.17 use [registration helpers](../../GUIDE.md#older-bevy-backends)
for the resource-focused binary and required-resource tests; the compatibility
runner adapts these registrations only in its copied fixtures. Compatible patches are accepted, starting at 0.16.1
for the oldest backend and .0 for the others.

Use `Option<PassiveCatalog<texts::presentation::Hud>>` for a passive observer
on every version. An ordinary `Option<Res<texts::presentation::Hud>>` requests
the scope on Bevy 0.18–0.20. See [resource registration](../../GUIDE.md#read-resources-and-handle-readiness).
The [console observer](src/console.rs) matches `Loaded` and `Rejected`
separately and ignores unfamiliar notifications. Each rejection includes
the original attempt's diagnostic even after a successful retry.

Cargo metadata selects `catalog = "assets/localizations/localization.toml"`
relative to this package's `Cargo.toml`. That TOML selects
`translations-directory = "translations"`; source and default languages are
`en`. To watch another language, change `default-language` and rebuild.

The default binary sets the Bevy source root to its own package so the generated
manifest origin resolves without rewriting. Embedded examples need no file root.
A packaged application should choose its deployment root instead. These paths
are example configuration, not fixed library conventions.

The extra catalogs with names such as `type`, `vec` and `as-ref` belong to the
[test suite](tests/README.md): they exercise generated-name collisions, not
additional application setup. The separate [ICU example](../icu) demonstrates
application-owned Decimal and percentage formatters through Bevy resources.

## Application-defined components

The separate [binding example](../bindings) covers custom component bindings,
explicit component construction, native text targets, button captions and query filters.
See [the binding guide](../../docs/bindings.md) for the contracts.

[MIT](LICENSE), for the example and its translation fixtures only.
