# Migrate from bevy_fluent_typed 0.5.0 to 0.6.0

[Migration Guide](README.md) · [Changelog](../../CHANGELOG.md)

This guide covers the 0.6.0 checkout. You can keep your Bevy version.
Read the behavior changes first, even if the application still compiles.

## Breaking changes

### Check which catalogs a binding retains

A generated label now retains the checked view of its scope. A partial
menu can show a translated button even while a system that requires
`Res<Menu>` waits for a complete menu. Check `status::<View<Menu>>()`
for the label and `status::<Menu>()` for the resource. See
[how to migrate message closures](README.md#move-bindings-to-060)
and [how to update the build script](README.md#update-a-generated-catalog).

### Update fluent-typed

The facade uses `fluent_typed_codegen` 0.4.0 and `fluent-typed` 0.11.0.
If your build script uses `fluent-typed` directly, update it to match.
Remove any calls to `BuildOptions::with_allow_duplicate_keys` and resolve
duplicate definitions. Projects using only the facade need no extra dependency.

A message can now inherit typed arguments from another message. Rebuild
your catalogs and check external translations for incompatible arguments
before shipping them. See the [troubleshooting guide](../troubleshooting.md)
for the remaining limitation with nested `(Element)` markers.

### Check the asset root

`texts::manifest()` now maps the translation directory to the configured
Bevy asset root. If you set `file_path` to `"."` only to avoid `assets/assets/`,
you can use `DefaultPlugins` when all your assets live under `assets/`.
Keeping `"."` still works.

If the package directory and installed files use different layouts, check
the [file paths](../asset-sources.md#file-paths) before upgrading. A directory
outside the configured root now fails at `ModuleFailureStage::Address`.
Explicit addresses and embedded translations keep their previous behavior.

### Check the default locale

With `source-language = "en"` and `default-language = "es"`,
`texts::Locale::default()` now returns `Locale::Es`. In 0.5.0 it returned
`Locale::En`. Check locale fields initialized through `#[derive(Default)]` too.
If you omit `default-language`, the generator uses `source-language`.

Keep typed annotations in `source-language`. To get that language in Rust,
import `bevy_fluent_typed::FluentCatalog` and call
`texts::Translations::source_locale()`. The plugin's
[startup language selection](../build.md#manifest-configuration) is unchanged.

### Check regional catalogs

The generator can now fill gaps in regional translations at build time.
If a missing translation should fail the build, review the generator's
[locale inheritance settings](https://github.com/SDA-31/fluent_typed_codegen/blob/main/docs/locale-inheritance.md#choose-a-parent).
Check exhaustive matches on the generated `Locale` enum. A locale declared
in the manifest can now appear in the enum without its own directory.

Set `translations-directory` explicitly in `localization.toml`. If you used
`languages-directory`, rename the key and keep the same path. Use `"."` if
your language folders sit beside that file.

For partial catalogs, [package complete files](../build.md#verify-a-language-pack)
for Bevy's asset loader or use `embed_manifest!`. The runtime loads the selected
module directly and never fetches a parent to fill gaps.

### Check what loads and when systems run

**Bevy 0.18.** Ordinary `add_systems` registrations now use the same
catalog discovery as 0.19 and 0.20. Check systems installed by plugins,
nested system parameters and run conditions as well as direct reads.

- In `Lazy`, both `Res<Hud>` and `Option<Res<Hud>>` request the catalog
  and wait for it. A recurring system retains its request while its system
  state exists, even when `run_if` is false. A menu can therefore keep its
  translations loaded after it closes. With `StartupStrategy::Native`, startup
  systems skip this automatic loading and waiting. An optional read can
  receive `None` on its only run.
- Use `Option<PassiveCatalog<Hud>>` for a system that must see `None` while
  the HUD is absent. This works on **all five backends**. An active read
  of the same scope still owns its request. Both borrow the same resource
  and conflict with a simultaneous write.
- Default `Deferred` startup lets independent steps run once. A step
  waiting for a catalog delays its dependents and `PostStartup`. Frames
  continue, so guard frame systems that need resources created by those
  steps. Make the translation source available before the wait. After a
  failure, an independent frame system can request `ReloadCatalogs` once
  the source is repaired. Completed steps stay complete.

For example, replace an observer's `Option<Res<Hud>>` parameter and keep
ordinary registration. Here `Hud` is a generated scope in the application.

```rust,ignore
use bevy_fluent_typed::PassiveCatalog;

fn observe(hud: Option<PassiveCatalog<Hud>>) {
    let Some(hud) = hud else {
        clear_caption();
        return;
    };

    show_caption(hud.msg_title());
}

app.add_systems(Update, observe);
```

On Bevy 0.16.1 and 0.17, `Option<Res<Hud>>` remains passive. On 0.16.1
`PassiveCatalog` is an alias for `Res` constrained to localization scopes.
Keep the `Option`. A bare parameter requires the resource, and passing it
through the explicit localization helpers requests it in `Lazy`.

**Bevy 0.16.1–0.18.** A custom target using `TargetUpdatePhase::AfterLayout`
now runs after both `LocalizationSystems::Refresh` and UI `PostLayout`.
Check custom ordering for cycles, especially any system that tries to run
after `LocalizationAccessibilitySet` and before `PostLayout`. Bevy 0.16
calls the UI set `UiSystem::PostLayout`. Later versions use
`UiSystems::PostLayout`. On 0.19 and 0.20 the late update still precedes
accessibility export.

### Confirm a language change once

**All backends.** Keep `set_locale(target)` for automatic switching.
Stop waiting for `PreparationStatus::Ready` on that path. Both the live
controller and `LocalizationProgress` now reserve `Ready` for a manual
selection awaiting confirmation.

| Selection | While loading | Waiting for the app | Scheduled | After publication |
| --- | --- | --- | --- | --- |
| `set_locale(target)` | `Preparing` | Skipped | `CommitPending` | `Idle` |
| `prepare_locale(target)` | `Preparing` | `Ready` | `CommitPending` after `commit_locale()` | `Idle` |

For a manual transition, call `prepare_locale(target)` once on selection.
Check both preparation and the closing animation in `Update`. Either can
finish first. Call `commit_locale()` only when both are ready. For example,
run this check inside the transition system on every frame.

```rust,ignore
if animation_finished
    && matches!(localization.preparation_status(), PreparationStatus::Ready)
{
    if let Err(error) = localization.commit_locale() {
        log_chain(&error);
    }
}
```

The [transition example](../../examples/codegen/src/bin/transition.rs) also
handles a failed preparation and checks the refreshed HUD before showing it.
The `log_chain` helper below prints each error in the chain once.

| Live `preparation_status()` | Result of `commit_locale()` |
| --- | --- |
| `Idle` | `Err(NotPrepared)` |
| `Preparing` | `Err(Pending)` |
| `Ready` | `Ok(())` |
| `CommitPending` | `Err(AlreadyScheduled)` |
| `Failed(module)` | `Err(Failed(module))` |

An early call leaves the selection unconfirmed. In either mode a repeated
call during `CommitPending` preserves the scheduled switch. A successful
confirmation now survives a new or removed consumer, `ReloadCatalogs` and
repeating manual preparation for the same target. Keep the screen hidden
until publication if showing the old language would be incorrect. This can
take several frames. Watch the counters for additional work while the phase
remains `CommitPending`. Switching between automatic and manual selection
can trigger change detection on `LocalizationProgress` even when counts
and phase stay the same. `ModuleStatus::Ready` still describes one module.

- A required target failure keeps the old language active, reports `Failed`
  and revokes manual confirmation. After repair, repeat the selection.
  Confirm a manual retry again when ready. Waiting alone does not retry.
- Calling `prepare_locale` during an automatic switch takes manual control
  even for the same target. Calling `cancel_preparation()`, selecting another
  target or using `set_locale` to select the active language cancels the
  previous decision.
- Use `prepared_locale()` for the target and `locale()` for the active
  language. Preparation can finish between observations. Cancellation also
  yields `Idle`. Check `locale() == target` after `LocalizationSystems::Publish`
  in `PreUpdate` and inspect ordinary bound text after
  `LocalizationSystems::Refresh` in `PostUpdate`. Inspect late targets
  after `LocalizationAccessibilitySet`.

### Replace removed Bevy 0.18 registrations

Remove the imports of `LocalizationAppExt`, `IntoLocalizedSystems` and
`localized` on Bevy 0.18. Keep the component `Localized`.

| 0.5.0 on Bevy 0.18 | 0.6.0 on Bevy 0.18–0.20 |
| --- | --- |
| `app.add_localized_systems(Update, draw)` | `app.add_systems(Update, draw)` |
| `app.add_systems(Update, localized(draw).run_if(in_game))` | `app.add_systems(Update, draw.run_if(in_game))` |
| `app.add_localized_startup_systems(setup)` | `app.add_systems(Startup, setup)` |

On 0.18–0.20, configure one startup policy for the whole `App` before its
first update. All roots inherit it. Matching choices are accepted and
conflicting or late choices are rejected. Leave the default for `Deferred`.
Use `LocalizationStartupPlugin::new(StartupStrategy::Native)` for ordinary
one-shot startup without catalog requests or waits in startup systems.
Use `LocalizationStartupPlugin::barrier(set)` for a set that must wait
for its combined catalog requirements. Both preserve recurring `Lazy`
demand. In `Manual` the application must still request catalogs.

On 0.16.1 and 0.17 keep the left-hand registrations for direct required
`Res<Scope>` parameters. The startup helper runs each function once in
`Update` when its own catalogs are ready and releases its temporary demand.
Native startup proceeds independently.

### Update loaders and error handlers

`LocalizationPlugin::from_loader` now accepts errors convertible into
`Box<dyn std::error::Error + Send + Sync + 'static>`. Return an `io::Error`
directly to preserve its type. Strings retain their text. For a type that
only implements `Display`, use `.map_err(|error| error.to_string())` in
the callback.

`LocalizationPlugin::from_bytes` returns `Result<Self, ByteSourceError>`.
Handle `UnknownLocale`, `UnknownPath` and `DuplicateModule` separately or
propagate the error. Each variant carries `locale` and `path`. Incomplete
sets remain valid. A missing module fails when requested. A duplicate
provider registration is still a separate `LocalizationRegistrationError`.

`ModuleStatus::Failed` and `CatalogUpdate::Rejected.error` now carry
`ModuleFailure` in place of `String`. Use `error.stage()` to distinguish
`Source`, `Address`, `Load` and `Parse`. Format `{error}` directly in a
log or call `error.to_string()` for a string-only API. The rejection keeps
its own locale, path and cause even after a successful retry. Clones of
one failure compare equal. Distinct attempts compare unequal even with
identical messages. Retained snapshots keep the original error alive.

```rust,ignore
use bevy_fluent_typed::{CatalogUpdate, CatalogUpdateReader, FluentCatalog};
use std::io;

fn failures<C: FluentCatalog>(mut updates: CatalogUpdateReader<C>) {
    for update in updates.read() {
        if let CatalogUpdate::Rejected { locale, path, error, .. } = update {
            let code = locale.as_ref().map(AsRef::as_ref);
            eprintln!("{code:?}/{path} {:?} {error}", error.stage());

            if let Some(cause) = error.as_error().downcast_ref::<io::Error>() {
                eprintln!("{:?}", cause.kind());
            }
        }
    }
}
```

An automatic or confirmed manual switch emits one rejection per failed
module attempt. If two requests from the same confirmed switch fail in
different frames, both are reported even though the first revoked the
confirmation. A fresh unconfirmed manual attempt reports failure through
`preparation_status()` alone.

`CommitLocaleError::Failed` and `ModuleError` each format only their own
context. Traverse `source()` to include the original cause. For example,
a failed commit can yield `CommitLocaleError → ModuleError → io::Error`.

```rust
use std::error::Error;

fn log_chain(error: &dyn Error) {
    eprintln!("{error}");
    let mut next = error.source();

    while let Some(cause) = next {
        eprintln!("{cause}");
        next = cause.source();
    }
}
```

Bevy file failures expose `AssetLoadError`. A generated parser preserves
`texts::LoadError`, including any diagnostic stored as text in that error.
Code cannot recover a more specific type once a source has converted it
to a string. On same-language reload, a previous valid module may still
be available after the latest attempt fails. Check its status separately.

### Use returned values and handle future variants

Discarding the result of `Localized::with_locale`, its BSN template's
`with_locale`, `LocalizationPlugin::with_cache_policy` or
`ScopeRegistration::with_parent` triggers `unused_must_use`. This can
break builds that deny warnings. Keep the returned value or pass it on
directly, for example `commands.entity(label).insert(binding.with_locale(es))`.

External matches need a fallback arm for `PreparationStatus`,
`CommitLocaleError`, `LocalizationSystems`, `CatalogUpdate`,
`ByteSourceError` and `ModuleFailureStage`. For a single phase use
`matches!(status, PreparationStatus::Ready)`. For a complete handler,
list known variants explicitly. The optional Clippy lint below reminds
you when a known variant would fall through to the wildcard.

```rust
use bevy_fluent_typed::{CatalogUpdate, FluentCatalog, PreparationStatus};

#[warn(clippy::wildcard_enum_match_arm)]
fn phase(status: &PreparationStatus) -> &'static str {
    match status {
        PreparationStatus::Idle => "idle",
        PreparationStatus::Preparing => "loading",
        PreparationStatus::Ready => "waiting for confirmation",
        PreparationStatus::CommitPending => "publication scheduled",
        PreparationStatus::Failed(_) => "failed",
        _ => "unknown phase",
    }
}

#[warn(clippy::wildcard_enum_match_arm)]
fn log_update<C: FluentCatalog>(update: &CatalogUpdate<C>) {
    match update {
        CatalogUpdate::Loaded { path, .. } => println!("loaded {path}"),
        CatalogUpdate::Rejected { path, error, .. } => eprintln!("rejected {path} {error}"),
        _ => eprintln!("other catalog update"),
    }
}
```

If separate matches choose severity and description, update **both**.
Keep unknown notifications neutral. `ModuleStatus`, `CachePolicy`,
`StartupStrategy`, `TargetUpdatePhase` and `UpdateResult` remain exhaustive.

## Other changes and upgrade checks

Use version `0.6.0` for the runtime dependency, with one engine backend.
When using code generation, update the build dependency to the same
version with only `build` enabled and defaults disabled. Rust 1.97.1 remains the minimum.

- Handwritten parsers returning `String` can keep `Module::new::<Hud>`.
  To retain a typed error, use `Module::new_with_error::<Hud, _>(path, parse)`.
- `LocalizationPlugin`, `CatalogUpdate`, `Localized` and `LocalizationProgress`
  support `Debug` without invoking a loader or rendering a message.
- A manual switch can reach `Ready` without loading an unrequested future HUD.
  In `Lazy` retain `localization.hold::<Hud>()` through the transition until
  the new binding takes ownership, or release the lease on cancellation.
  In `Manual` keep an explicit request. Fixed-language bindings and other
  providers keep their independent language choices.
- **Known limitation.** In `fluent-typed` 0.11.0 an `(Element)` marker nested
  inside a select variant can pass `validate` and `new` yet panic when the
  generated accessor runs. Keep markers at the top level in the same order
  across translations. Exercise the accessor with embedded and replacement
  files before distributing a translation pack.

After updating the application's lockfile, run `cargo test --locked` and
`cargo clippy --locked --all-targets -- -D warnings`. Delay one HUD load,
verify independent startup work runs once and check that a passive observer
sees `None → Some → None` as the last owner comes and goes in `Lazy`.
Try both completion orders for a manual transition. Then fail a reload,
repair it and check that the recorded rejection still describes the failed
attempt after recovery.
