# Generated catalog integration tests

Run from the Bevy localization repository root. For local generator changes,
configure the [override](../../docs/build.md#work-on-local-checkouts).
For application setup, follow the
[quickstart](../../README.md#setup).

```sh
cargo test --locked --manifest-path tests/consumer/Cargo.toml
cargo test --locked --manifest-path tests/consumer/Cargo.toml --test catalog external::
cargo test --locked --manifest-path tests/consumer/Cargo.toml --features parser --test catalog external::
```

This package tests a renamed dependency, `localization_runtime`, in both
Cargo dependency sections. For application code, start with the
[minimal example](../../examples/minimal).

- [catalog.rs](catalog.rs): discovered languages, source metadata, embedded and
  external parsing, deferred messages and include-scope isolation.
- [catalog/external.rs](catalog/external.rs) uses a separate [menu schema](external/localization.toml)
  and controlled responses for external languages. See the
  [older pack walkthrough](../../examples/codegen/README.md#recover-an-older-language-pack)
  for the expected fallback report and recovery.
- [catalog/bindings.rs](catalog/bindings.rs) exercises shared messages,
  checked view lifetime and loader registration.
- [catalog/contracts.rs](catalog/contracts.rs): strict key, argument and reference
  validation in both engine-free and Bevy-generated catalogs.
- [catalog/macros.rs](catalog/macros.rs): renamed dependencies, caller-name
  shadowing, nested/restricted visibility, forwarded macro attributes and embedded
  leaf/group/root constants. A private tree exports a source constant and catalog
  alias; a required `Res<Interface>` follows Manual loading, language changes,
  unloading and reloading.
- [catalog/lazy.rs](catalog/lazy.rs): independent scope demand, retained snapshots,
  idle change ticks and a typed leaf-only embedded source across locale changes.
- [catalog/resources.rs](catalog/resources.rs): shared root/folder/leaf snapshots,
  locale-switch scheduling, module inventory, local references and structured results.
  It also loads a combined FTL file through `LocalizationPlugin::from_loader`
  and compares each module with `embed_manifest!` across all three languages.
- [catalog/reload.rs](catalog/reload.rs): real filesystem watching, rejection,
  recovery and per-frame resource/`Text`/`Text2d` consistency.
- [catalog/plurals.rs](catalog/plurals.rs): application-owned ICU formatting,
  deferred decimal/plural arguments, visible precision, native Fluent selectors
  and reformatting on a fallback to an external language.
- [raw_catalog.rs](raw_catalog.rs): engine-free generated output included at the
  crate root; that scope is intentionally distinct from the other targets.

The separate [binding example](../../examples/bindings) covers custom component bindings,
native targets, Msg replacement, query-filter reentry and binding-owned scope
release. The [ownership reference](../../docs/bindings.md#cases-that-do-not-establish-automatic-ownership)
explains how to keep application-owned strings outside automatic updates.

Watcher tests modify disposable copied assets, never the example sources.
They allow up to 15 seconds for convergence. Separate valid edits may publish
intermediate snapshots; they do not claim a multi-file filesystem transaction.

The eleven build-time modules include deliberate Rust keyword and standard-library
name collisions. `presentation/hud.ftl` and `presentation/panel.ftl` repeat local
keys with different argument contracts; `catalog.ftl` checks that a domain
`Catalog` coexists with the root `Translations`. Keep these fixtures when moving
or simplifying the application.

ICU is only a dev-dependency here. Tests preserve Fluent isolation but do not
render pixels or verify fonts, shaping or visual RTL layout. The
[ICU resource example](../../examples/icu) adds Arabic digits and percentage formatting.

Required-resource regressions use ordinary native `add_systems` on Bevy 0.18–0.20.
For Bevy 0.16.1 and 0.17, the maintainer compatibility runner adapts those registrations
in copied fixtures to the helpers compiled only for those older backends; it does
not forward backend features to the build-only dependency.
