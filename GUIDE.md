# Loading guide

Start with the [complete quickstart](README.md#setup), including its
dependencies, build script and first FTL file. The snippets below use those
generated types and Bevy 0.20.

## Contents

- [Choose automatic or manual loading](#choose-what-stays-loaded)
- [Automatic module lifetime](#automatic-module-lifetime)
- [Manual loading](#manual-loading)
- [Custom byte sources](#custom-byte-sources)
- [Install an external language](#install-an-external-language)
- [Accept an incomplete translation](#accept-an-incomplete-translation)
- [Custom Bevy providers](#custom-bevy-providers)
- [Headless application](#headless-application)
- [Load and release a screen](#load-and-release-a-screen)
- [Read resources](#read-resources-and-handle-readiness)
- [Startup strategies](#startup-strategies)
- [Older Bevy backends](#older-bevy-backends)
- [Loading progress](#observe-loading-progress)
- [Optional module details](#optional-module-details)
- [Navigate from a parent](#navigate-from-the-root-or-a-parent)
- [Bind text](#bind-text-without-keeping-an-old-translation)
- [Choose a fallback](docs/bindings.md#choose-a-fallback)
- [Inspect a label](docs/bindings.md#inspect-a-label)
- [Switch automatically](#switch-automatically)
- [Confirm after an animation](#confirm-after-an-animation)
- [Preload a future screen](#preload-a-future-screen)
- [Retry a load](#retry-a-load)
- [Log individual attempts](#log-individual-attempts)
- [Scheduling and guarantees](#scheduling-and-reload-guarantees)
- [Upgrade an application](#upgrade-an-application)
- [Troubleshooting](docs/troubleshooting.md)

## Choose what stays loaded

A **module** is one FTL file. A **scope** is a generated leaf, a folder containing
leaves, or the whole `Translations` tree. Loading a scope requests all its leaves.

| Need | Plugin/controller mode | Requests |
| --- | --- | --- |
| Load only modules used by text or resource systems | `Lazy` (default) | Bindings on every backend, native resource readers on 0.18–0.20 and helper-registered readers on 0.16.1 and 0.17 |
| Keep the whole selected language ready, including direct world polling | `Full` | All modules automatically |
| Manage loading explicitly, including hybrid lifetimes | `Manual` | Explicit `load` and `unload`, or independent leases from `hold` |

Use `LocalizationPlugin::<texts::Translations>::new(texts::manifest())` for the
usual automatic path. The generated manifest uses the configuration from the
build. For bundled modules, use `texts::embed_manifest!()` instead. Both
forms work without the optional TOML parser. In Lazy with no consumers,
manual pins or leases, no FTL modules are read or parsed.
A scope requests whole FTL files. Creating an
unattached `Msg` or binding, inspecting the world, or navigating a controller
view is passive. Lazy also supports optional manual pins; Full has no
`load` or `unload` methods.

### Which result does the consumer need?

For a generated catalog, each file can serve two kinds of consumer.

| Consumer | Required result | Passive inspection |
| --- | --- | --- |
| `Res<Hud>`, navigation through `modules()`, or a manual resource pin | Complete HUD | `state.status::<Hud>()` |
| `Localized<Text, Hud>` | Checked messages, possibly from an explicitly accepted partial file | `state.status::<View<Hud>>()` |

Reading `modules()` never creates demand. In Lazy, a label alone does not
request a full resource. A complete response can serve both consumers with
one read and one parse. If the first accepted file is incomplete, a label
can display its working messages while a full reader waits for a later
source. [Choose a source policy](#accept-an-incomplete-translation) for each
loader. For handwritten providers that accept only complete snapshots,
both queries share the same result.

### Registration conflicts

Install one `LocalizationPlugin` per root catalog type. Every plugin claims its
complete root schema, including leaves absent from its source. Repeating that
root is a configuration error even with disjoint embedded subsets, different
languages, source kinds or loading modes. Branches are represented by their FTL
leaf paths; only schema structure participates in this check.

Ordinary `app.add_plugins(plugin)` checks this during plugin setup. A conflict
panics with the root catalog name, sorted leaf paths, both concrete plugin types
and the locations where the plugin values were constructed. The second provider's
localization resources and systems are not installed. The check does not read
translation files, invoke loaders or compare FTL contents.

To handle the typed error before calling Bevy registration:

```rust,ignore
use bevy_fluent_typed::{LocalizationPlugin, LocalizationRegistrationError};

fn install_localization(app: &mut App) -> Result<(), LocalizationRegistrationError> {
    let plugin = LocalizationPlugin::<texts::Translations>::new(texts::manifest());
    plugin.validate_registration(app)?;
    app.add_plugins(plugin);
    Ok(())
}
```

This preliminary check does not reserve the catalog; `add_plugins` checks again.
The error exposes the catalog's `TypeId` and readable name, its leaf paths, both
plugin types and constructor locations. Distinct root Rust types remain independent
namespaces, even when their leaf paths match. Declare `translations!` once for a
shared catalog and import or re-export that module: separate declarations create
separate types rather than a shared provider.

## Automatic module lifetime

Insert a binding and let the plugin manage its scope:

```rust,ignore
commands.spawn((
    Text::default(),
    Localized::<Text, texts::presentation::Hud>::new(|hud| hud.msg_title()),
));
```

In `Lazy`, every inserted `Localized<Text, Scope>` requests its checked view.
Removing the last binding releases that demand. Other bindings, native resource
consumers on 0.18–0.20 and helper-registered consumers on 0.16.1 and 0.17 keep
overlapping scopes loaded. No explicit screen-entry or screen-exit loading calls
are needed for bound text.

On Bevy 0.18–0.20, register ordinary `Res<Scope>` consumers with
`app.add_systems`. The plugin discovers their catalog reads when Bevy initializes
the schedule and waits for readiness. Recurring systems retain ownership while
their system state exists, including when `run_if` is false; a condition controls
execution, not module lifetime. Remove the owning schedule or use entity-bound
text for lifetime that follows a screen's entities. Catalog reads in run conditions
also establish demand, including `resource_exists::<Scope>`. Check conditions
and plugins that could keep a menu loaded after it closes.

With default Deferred startup, each startup consumer releases temporary demand
after it finishes and deferred commands apply. Inserted bindings take over their
own demand before unneeded modules are released. A one-time read does not keep
the catalog loaded afterward. [Older backends](#older-bevy-backends) use
explicit registration helpers for automatic demand and readiness of direct readers.

For a temporary menu, let inserted `Localized` components own their scopes in
Lazy. If you draw it yourself, keep a `ModuleLease` on the menu entity in Lazy
or Manual. Removing that component or despawning the entity releases just its
request at the next synchronization. Hiding the menu keeps the request alive.
Under the default query filters, `Disabled` also keeps binding ownership but
pauses writes. Removing `Disabled` lets targets catch up to the latest language.

Standalone messages and `World::get_resource` inspection neither request nor
retain a module. For an application that polls the complete language directly,
select `LocalizationPlugin::<texts::Translations, Full>::new(manifest)` and use
the matching `Localization<texts::Translations, Full>` controller type.

After the last consumer, manual pin and lease disappear, the plugin releases parsed
snapshots and strong asset handles at synchronization. Bevy may retire assets
on later updates. Application-owned clones may keep parsed data alive; embedded
static bytes and buffers passed to `from_bytes` have their own source lifetime.

### Optional manual retention

Most text and resource consumers need no additional calls. To preload a scope or
keep it available independently of consumers, use the same Lazy controller:

```rust,ignore
// In a system with ResMut<Localization<texts::Translations>>:
localization.load::<texts::presentation::Hud>();
// When that extra retention is no longer needed:
localization.unload::<texts::presentation::Hud>();
```

`load` creates an idempotent manual pin per scope type. Two loads followed by one
unload remove that pin; automatic consumers and other overlapping pins still
retain their leaves. `unload` cannot evict a scope used by a binding or localized
system or held lease. Pins persist across language changes. `hold::<Scope>()`
adds independent owners in Lazy or Manual when needed; see the
[manual ownership recipe](#load-and-release-a-screen). Explicit Manual uses these
manual APIs without automatic consumers; Full always requests the complete language.

To add a pause screen and Spanish, keep the quickstart's manifest and
English HUD. Create the following three files.

**`assets/localizations/en/screens/pause.ftl`**

```ftl
title = Paused
```

**`assets/localizations/es/presentation/hud.ftl`**

```ftl
title = Listo
```

**`assets/localizations/es/screens/pause.ftl`**

```ftl
title = En pausa
```

All languages have the same module/message contract. Rebuild to generate the
new `texts::screens::Pause` type and `texts::Locale::Es` variant.

## Manual loading

Use this advanced recipe only when the application owns explicit requests.
Keep the quickstart's imports, `translations!` declaration and `show_title`.
Unlike Lazy, Manual does not let bindings or native resource consumers request modules.
Add the Manual controller types:

```rust,ignore
use bevy_fluent_typed::{Manual, Localization};

type AppLocalization = Localization<texts::Translations, Manual>;
```

Replace `main` with this version:

```rust,ignore
fn main() {
    App::new()
        .add_plugins(DefaultPlugins)
        .add_plugins(LocalizationPlugin::<texts::Translations, Manual>::new(texts::manifest()))
        .add_systems(Startup, (request_hud, show_title).chain())
        .run();
}
```

Add the explicit HUD request:

```rust,ignore
fn request_hud(mut localization: ResMut<AppLocalization>) {
    localization.load::<texts::presentation::Hud>();
}
```

This uses Deferred startup on Bevy 0.18–0.20. On 0.16.1 and 0.17, import
`LocalizationAppExt` and replace the startup chain with
`.add_systems(Startup, request_hud).add_localized_startup_systems(show_title)`.

This requests the HUD and prints `Ready` once it arrives. The pause module is
not requested, read or parsed. The request stays active until you unload it.
`LocalizationPlugin::<texts::Translations>::new_manual(texts::manifest())` returns
the same plugin type. All three modes use the same `Res<texts::presentation::Hud>`.

With a file-backed manifest, `load::<Scope>()` starts the requested Bevy asset
loads at synchronization. The AssetLoader reads and parses each module during
that load, then the plugin publishes its typed resource. All modes use
Bevy's asynchronous loading; Manual lets the application choose which scopes to
request and retain. No additional parsing is deferred until accessor use.

Use the same 0.6.0 facade in both normal and build dependencies for this recipe.
Then embed only the HUD by declaring its source next to `translations!`:

```rust,ignore
texts::embed_manifest! {
    const HUD = presentation::Hud;
}
```

Pass `HUD` in place of `texts::manifest()` and keep the request.
Embedding selects raw bytes in the binary; Manual requests select what gets parsed.
Use `const ALL = Translations;` and pass `ALL` to include the pause screen too.
The existing expression form `texts::embed_manifest!()` also includes the whole tree.

### Export an embedded source from a private module

The source constant has type `LocalizationManifest`. Export it alongside ordinary
catalog aliases; the generated module can stay private:

```rust,ignore
mod localization {
    bevy_fluent_typed::translations!(mod texts);

    pub use texts::presentation::Hud as Interface;
    pub use texts::Translations;

    texts::embed_manifest! {
        pub const HUD = presentation::Hud;
    }
}
```

Consumers use the exported types and constant directly:

```rust,ignore
use localization::{HUD, Interface, Translations};

// During plugin setup:
app.add_plugins(LocalizationPlugin::<Translations>::new(HUD));
```

Insert `Localized<Text, Interface>` or register a `Res<Interface>` consumer with
`add_systems` on Bevy 0.18–0.20; Lazy requests its scope without manual calls.
`Interface` names the catalog resource; `HUD` describes its embedded source.
The macro's selectors always use the original relative schema names. Multiple
constants, visibility and per-declaration `#[cfg(...)]` attributes are supported.
A constant includes bytes but does not parse a Fluent catalog. Source bytes stay
static after their last consumer disappears; parsed catalogs follow the usual resource lifetime.

## Load and release a screen

In the same Manual application, call these systems when the pause screen opens and
closes. For example, register them in your state's `OnEnter` and `OnExit`
schedules; do not register both unconditionally in `Update`:

```rust,ignore
fn open_pause(mut localization: ResMut<AppLocalization>) {
    localization.load::<texts::screens::Pause>();
}

fn close_pause(mut localization: ResMut<AppLocalization>) {
    localization.unload::<texts::screens::Pause>();
}
```

Keep the HUD's request while the game uses it. This gives hybrid loading. Release
that request with `unload::<texts::presentation::Hud>()` when its owner exits too.

Requests are idempotent **per scope type**, not reference-counted calls. Two
`load::<Hud>()` calls followed by one `unload::<Hud>()` release that request.
Independent parent/child requests do overlap:

```rust,ignore
localization.load::<texts::Presentation>();
localization.load::<texts::presentation::Hud>();
localization.unload::<texts::Presentation>(); // The explicit Hud request remains.
localization.unload::<texts::presentation::Hud>(); // Now it can be released.
```

For independent owners or preloading, Lazy and Manual both support a
`ModuleLease<Scope>` returned by `hold`. This Manual example keeps screen entry/exit
under application control:

```rust,ignore
use bevy_fluent_typed::ModuleLease;

fn open_pause(mut commands: Commands, mut localization: ResMut<AppLocalization>) {
    let lease: ModuleLease<texts::screens::Pause> =
        localization.hold::<texts::screens::Pause>();
    commands.spawn(lease); // Despawning this owner releases its demand.
}
```

Continue consuming ready translations through native `Res<Scope>` with the
registration for your engine version below. Each `hold` creates an independent owner, including
repeated holds of the same scope; overlapping groups and leaves share loading.
Dropping a token on any thread releases only its owner's demand at the next
publication boundary. Explicit `load` requests survive token drops, and `unload`
releases only the explicit request, leaving automatic consumers and other leases
active. Dropping before the first publication starts
no I/O. Tokens retain demand across language changes and do not keep a removed
controller alive. They cannot be cloned; an application may share one token
through `Arc`, releasing it when the last clone drops. In Lazy, bindings and registered
catalog readers already own their scopes, so you can omit the lease.
In Manual, keep an explicit request while the scope is needed. Retry a
failure through `set_locale`, `load` or `ReloadCatalogs`. Acquiring another
lease does not retry a failed attempt.

`load::<texts::Translations>()` requests the whole tree. It removes the memory
benefit of partial loading while that request remains active. Subdivide very
large translations into useful FTL files: a leaf is parsed and retained as a
whole, not one message at a time.

After the last automatic consumer, explicit request or lease is released,
the plugin drops its scope
snapshots and strong asset handles at synchronization. Bevy may retire assets over
later updates. Application-owned clones can keep data alive, and explicitly embedded
static bytes always remain in the executable. There is no language cache or
implicit fallback.

## Read resources and handle readiness

On Bevy 0.18–0.20, use ordinary system registration and native `Res<Scope>`:

```rust,ignore
fn update_hud(hud: Res<texts::presentation::Hud>) {
    println!("{}", hud.msg_title());
}

app.add_systems(Update, update_hud);
```

The plugin discovers registered catalog reads from Bevy's scheduler metadata,
including aliases, nested parameters, derived `SystemParam`s and `ParamSet`.
Each system waits for its own catalogs without blocking the frame. A parent
waits for all descendants; a HUD leaf does not wait for its siblings. During a
locale switch, consumers keep using active resources until the target publishes.
In Lazy, recurring consumers retain scopes even when their `run_if` is false.
Manual still requires explicit pins or leases; Full keeps the whole language loaded.
Missing non-catalog resources and application errors retain native Bevy behavior.

Apply normal Bevy configuration directly; original function ordering remains valid:

```rust,ignore
app.add_systems(Update, update_hud.run_if(screen_is_open));
app.add_systems(Update, (update_title, update_buttons).chain());
```

Install localization plugins before a schedule's first initialization. New systems
added later are discovered on subsequent App updates. Register custom schedules
before an `App::update` discovers them and before their first manual execution;
direct `World::run_schedule` before App discovery bypasses this setup. Systems
initialized before discovery retain their previous behavior. `OnEnter` and other
one-shot custom schedules do not retry readiness waits: load ahead of time or
move the consumer to a recurring loading/ready phase. Broad `&World` inspection
is passive and does not request every catalog.

On **every supported version**, use ordinary `add_systems` with
`Option<PassiveCatalog<Scope>>` to observe a catalog without loading or
retaining it. The observer receives `None` while the scope is absent.

```rust,ignore
use bevy_fluent_typed::PassiveCatalog;

fn observe(hud: Option<PassiveCatalog<texts::presentation::Hud>>) {
    if let Some(hud) = hud {
        println!("{}", hud.msg_title());
    }
}

app.add_systems(Update, observe);
```

`PassiveCatalog` accepts only a `FluentScope`. It borrows the same resource as
`Res` and preserves Bevy's conflicts with writes. On Bevy 0.18–0.20 an ordinary
`Option<Res<Scope>>` requests the catalog in Lazy and waits for readiness.
With [Native startup](#startup-strategies), a startup system can receive
`None` without triggering a load. Recurring systems still request the catalog.
Adding a passive borrow of the same scope leaves that request in place.
On Bevy 0.16.1 and 0.17 optional `Res` stays passive.

### Startup strategies

On Bevy 0.18–0.20 the default **Deferred** policy preserves startup phases
and declared dependencies.

```rust,ignore
app.add_systems(Startup, (setup_hud, finish_setup).chain());

fn setup_hud(mut commands: Commands, hud: Res<texts::presentation::Hud>) {
    commands.spawn(Text::new(hud.msg_title()));
}
```

Independent steps execute once. Catalog consumers wait; steps ordered after them
wait too. `PostStartup` follows completed `Startup`. A completed or normally
condition-skipped step does not rerun. Temporary demand is released after deferred
commands apply, including when the function returns an error. Use `Localized`
for text that must follow later language changes.

Frame schedules keep running while startup waits so Bevy can load assets.
Guard ordinary frame systems that require application resources created by
unfinished startup steps. Only catalog readiness is deferred automatically.
Put asset-source/bootstrap setup before consumers: a `PreStartup` catalog consumer
cannot wait for a loader that the application starts only in a later startup phase.
An independent `Update` system can inspect `status::<Hud>()` even while HUD
setup waits. After fixing the source, send one [reload request](#retry-a-load).
The waiting step can then finish without repeating completed steps.
A recovery system that itself requires the missing `Res<Hud>` would also wait.

Startup policy belongs to the whole App and is configured through
`LocalizationStartupPlugin`. Localization source plugins inherit that policy.
Select **Native** to preserve ordinary one-shot startup:

```rust,ignore
use bevy_fluent_typed::{LocalizationStartupPlugin, StartupStrategy};

app.add_plugins(LocalizationStartupPlugin::new(StartupStrategy::Native));
```

**Native** preserves ordinary one-shot startup and native missing-resource
validation. Startup catalog reads do not request or wait automatically in this
policy; use already-ready catalogs or create bindings without reading one.
Recurring consumers and inserted bindings remain automatic in Lazy.

Register the startup plugin before or after `LocalizationPlugin`, before the
first App update. If absent, `LocalizationPlugin` adds an implicit Deferred
fallback. An explicit startup plugin added later selects the policy without
installing a second coordinator or executing startup twice.

Alternatively, **Barrier** waits for the selected set's combined catalog
requirements:

```rust,ignore
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct AppStartup;

app.add_plugins(LocalizationStartupPlugin::barrier(AppStartup));
app.add_systems(Startup, (setup_hud, setup_buttons).in_set(AppStartup));
```

Startup outside the set may proceed while its catalogs load, subject to ordinary
ordering. Use `LocalizationStartupPlugin::barrier` to select the set; passing
`StartupStrategy::Barrier` to `LocalizationStartupPlugin::new` is rejected.
Loading mode and startup strategy are independent: a Manual barrier still needs
application-owned requests.

All roots share the explicit choice regardless of registration order. Without
an explicit choice, the App uses Deferred. Matching explicit startup plugins are
accepted; contradictory choices and changes after startup begins are rejected.

### Older Bevy backends

Bevy 0.16.1 and 0.17 provide `LocalizationAppExt`, `localized` and
`IntoLocalizedSystems` exclusively for those backends. Their implementation and
exports are not compiled on 0.18–0.20 or in build-only configurations.

```rust,ignore
use bevy_fluent_typed::{LocalizationAppExt, localized};

app.add_localized_systems(Update, update_hud);
app.add_systems(Update, localized(update_buttons).run_if(screen_is_open));
app.add_localized_startup_systems(setup_hud);
```

In Lazy, each helper-registered direct required `Res<Scope>` requests and retains
its scope. A recurring consumer retains demand while its system state exists,
even with a false application condition. Each tuple member waits independently.
Plain `Option<Res<Scope>>` remains passive. Aliases of a direct required resource
work; derived `SystemParam`s, nested tuples and `ParamSet` are not inspected.
Expose each required catalog as a direct parameter when using these helpers.
Install the localization plugin before initializing the schedule.

The one-time helper runs each function once in Update after its catalogs are
ready. It does not defer native Startup phases or preserve ordering references
to the original function. Combine dependent setup steps into one function or own
their initialization state explicitly. Completion releases the helper's demand;
inserted text bindings take over before unused modules are released.
Manual still needs explicit requests; Full keeps the selected language loaded.

Ordinary `add_systems` does not gain resource discovery on these older backends.
For application-owned loading through Full, pins or leases, native
`resource_exists::<Scope>` remains available as a readiness condition. Native
Startup, OnEnter and custom one-shot schedules do not retry skipped consumers.
`Localized` owns its scope automatically in Lazy on every backend. Only Bevy
0.18–0.20 support the startup strategies above.

On Bevy 0.16.1, `PassiveCatalog<Scope>` is a constrained alias of `Res<Scope>`.
Keep the outer `Option` for an observer. Without it the resource must exist,
and explicit localization helpers treat the direct parameter as a request in Lazy.

### Handle a failed load

`Localization::new(locale)` and `Default` create a controller, not a ready catalog.
Use `status::<Scope>()` to distinguish `Unloaded`, `Loading`, `Ready` and
`Failed(error)`. A separate observer can report load errors while required systems
wait. An invalid same-language reload preserves the last good value, so its
consumers can run while the latest attempt has status `Failed`. Send
`ReloadCatalogs` to retry requested leaves. Repeating `load::<Scope>()` in Lazy
or Manual also retries failed active and prepared leaves while keeping its manual
pin. Repeating `set_locale` retries failures in that requested language without
pinning scopes or reloading already-ready active leaves.

For a label, check `status::<View<Scope>>()` and then the component's
[binding status](https://github.com/SDA-31/bevy_fluent_typed/blob/main/docs/bindings.md#inspect-a-label).
A usable module can still return a formatting error for one message.

`ModuleStatus::Failed(failure)` and the corresponding
`CatalogUpdate::Rejected.error` share one `ModuleFailure`. Copies compare
equal. Two attempts remain distinct even when their text matches. Inspect
`failure.stage()` for `ModuleFailureStage::Source` (configuration), `Address`,
`Load` or `Parse`. Display `{failure}` to show the diagnostic, or use
`failure.as_error()` to inspect or downcast the retained error. String sources
retain their text. Keeping a failure also keeps its cause alive.

The error chain from `CommitLocaleError::Failed` runs through `ModuleError`
to the underlying cause via `std::error::Error::source`. Each outer error
prints its own context. Log the causes too when you need the full diagnosis.

### Observe loading progress

One root progress plugin provides native views for the entire registered tree:

```rust,ignore
use bevy_fluent_typed::LocalizationProgressPlugin;

app.add_plugins(LocalizationProgressPlugin::<texts::Translations>::new());
```

This includes `LocalizationProgress<texts::presentation::Hud>` automatically;
no separate HUD registration is needed. To observe only a group's subtree instead,
use `LocalizationProgressPlugin::<texts::Presentation>::new()`. It includes
that group and its registered descendants, excluding ancestors and siblings.
A leaf plugin observes only that leaf. Consumer plugins may register overlapping
subtrees in separate calls; repeats are idempotent and share one provider dispatcher.

During App setup, either order relative to the owning `LocalizationPlugin` works.
Lazy/Full/Manual is inferred from that base plugin; no Cargo progress feature is required.
Selected scopes get native resources before `Startup` once the base plugin is
installed. Registration snapshots any active/prepared state already present
during setup; compose these plugins before the App is finished. Read a typed view
from an existing UI system, or gate a dedicated observer on visible changes:

```rust,ignore
use bevy::ecs::schedule::common_conditions::resource_changed;
use bevy_fluent_typed::LocalizationProgress;

fn loading_ui(progress: Res<LocalizationProgress<texts::presentation::Hud>>) {
    let active = progress.active();
    println!("{}: {}/{} ready", active.locale, active.ready, active.total);

    if let Some(target) = progress.preparation() {
        println!("target {}: {}/{} ready", target.locale, target.ready, target.total);
    }
}

app.add_systems(
    PostUpdate,
    loading_ui
        .run_if(resource_changed::<LocalizationProgress<texts::presentation::Hud>>)
        .after(bevy_fluent_typed::LocalizationSystems::Progress),
);
```

Without a progress plugin, there is no native progress resource, no recurring
tracker and no tracking identity or revision updates. Ordinary loading and
`status` continue normally. The progress plugin creates neither logging nor a loading UI;
presentation belongs to the application. `active()` covers ordinary initial loading,
`set_locale` and same-language reloads. `preparation()` is present during an
automatic language switch or explicit `prepare_locale`, until cancellation or
publication. Preparing the active locale mirrors
its active data without additional I/O.

The root view counts the current demand union: Lazy includes automatic consumers,
manual pins and leases; Manual includes manual pins and leases; Full counts the
whole root. Group and
leaf views count their fixed, deduplicated schema paths, including unrequested
leaves. Overlapping owners do not inflate the total. Progress plugins and resource
reads create no loading requests or leases and do not retain parsed catalogs.
Each `LoadingProgress<Locale>` contains `locale`, `total`, `ready`,
`loading`, `failed`, `unloaded` and `available`. The four attempt counts sum to
`total`; `available` separately counts usable last-good snapshots, including
during a loading or failed reload. These are module counts, not downloaded bytes
or a percentage of elapsed work.

`active()` and `preparation()` count the observed scope.
`preparation_status()` describes the entire provider. A ready HUD can coexist
with another pending leaf. An unrequested HUD can stay unloaded when the
provider is ready. File-handle retirement can delay publication even with
every module counted as ready.

Only a manually prepared target reports `PreparationStatus::Ready`. Check
the live controller before confirming. `CommitPending` means publication is
scheduled in either mode. A new request can raise the loading count while
that phase stays unchanged. Conversely, confirming can change the phase
without changing the counts. Reading progress never confirms a switch.

The tracker runs after PreUpdate publication and after PostUpdate text refresh,
in `LocalizationSystems::Progress`. Read fresh snapshots in `Update`, or order a
PostUpdate observer after that progress boundary as shown above. Use
`resource_changed` to update a loading UI only when visible progress changes;
settled frames preserve its change tick. Several transitions between observations
may coalesce: this is the latest snapshot, not a history of messages. Use
`CatalogUpdateReader` when you need accepted/rejected load notifications.

For passive counts of another scope, `localization.progress::<Scope>()` and
`ModuleStore::progress::<Scope>()` include all unique schema leaves of that scope,
including unrequested leaves. `localization.preparation_progress::<Scope>()`
returns target counts when preparation exists. These on-demand queries create
no demand, enable no recurring tracking and require no optional feature.

The [progress example](https://github.com/SDA-31/bevy_fluent_typed/blob/main/examples/codegen/src/bin/progress.rs)
observes changes in `PostUpdate` and switches languages in `Last`. The
[transition example](https://github.com/SDA-31/bevy_fluent_typed/blob/main/examples/codegen/src/bin/transition.rs)
waits for a menu animation before confirming the switch. Both use `App::run()`.

### Optional module details

All backends include these queries. With `localization` borrowed from the
controller, compare a resource, its labels and a pending language switch.

```rust,ignore
use bevy_fluent_typed::View;
use texts::presentation::Hud;

let resources = localization.diagnostics::<Hud>();
let labels = localization.diagnostics::<View<Hud>>();
let target = localization.preparation_diagnostics::<View<Hud>>();
let english = localization.for_locale(texts::Locale::En).diagnostics::<View<Hud>>();
```

`diagnostics` returns sorted `ModuleDiagnostic` entries with `path`, `status`
and `usable`. Check `usable` after a failed reload to see whether a working
copy survived. An unrequested path stays `Unloaded`. Groups list all paths,
including any that failed after a label switched to a fallback.

Use either type argument with `status`, `progress` and `diagnostics`, also
on `for_locale(locale)`. Both `preparation_progress` and
`preparation_diagnostics` return `None` outside preparation. Reading these
values creates no demand. Only full scope types can be pinned or leased.

The native root `LocalizationProgress` counts each requested path once.
While either required result is outstanding it counts as loading. A path
is available when all its consumers have usable data, including retained
copies. In contrast, `progress::<texts::Translations>()` inspects every
path in the schema for the resource side. To upgrade, drop the `diagnostics`
Cargo feature and keep the method calls.

## Navigate from the root or a parent

The controller's views work with a partially loaded tree:

```rust,ignore
fn inspect(localization: Res<AppLocalization>) {
    let presentation = localization.modules().presentation();

    if let Ok(hud) = presentation.hud() {
        println!("{}", hud.msg_title());
    }
}
```

Group methods return another view. Leaf methods return `Result<&Leaf,
ModuleError>` with the locale, logical module path and loading status. Views do
not load anything. A leaf borrow belongs to the controller's store, so a chained
call such as `localization.modules().presentation().hud()` is also valid.

With a complete scope resource, ordinary accessors return direct references:

```rust,ignore
fn inspect_complete(presentation: Res<texts::Presentation>) {
    let hud = presentation.hud();
    println!("{}", hud.msg_title());
}
```

Register that system with `app.add_systems(Update, inspect_complete)` on Bevy 0.18–0.20.
`localization.catalog()` returns `Option<&texts::Translations>`; it is normally
`None` in an application that intentionally leaves some modules unloaded.

## Bind text without keeping an old translation

A `Localized<Text, Scope>` component stores a closure. The plugin renders it using
the current checked view and updates the selected target when the language, module
or message changes. Select `Text`, `Text2d` or `TextSpan` explicitly:

```rust,ignore
use bevy_fluent_typed::Localized;

fn spawn_title(mut commands: Commands) {
    commands.spawn((
        Text::default(),
        Localized::<Text, texts::presentation::Hud>::new(|hud| hud.msg_title()),
    ));
}
```

Register `spawn_title` in `Startup`; it is safe to create a binding before its
module loads. In Lazy, insertion requests the HUD and removal releases that
binding's demand. Your application owns the usual Bevy UI/camera/font setup.
While waiting, the binding shows its placeholder, empty by default. It
refreshes when a view becomes available. Bind to the smallest scope the
message uses: a `Localized<Text, Translations>` would wait for the entire tree.

Bindings can be cloned and used in native Bevy 0.19/0.20 scenes; see the
[BSN recipe](https://github.com/SDA-31/bevy_fluent_typed/blob/main/docs/bsn.md) for the syntax of each backend and child text spans.
Use `Localized<TextSpan, Scope>` for spans and `Localized<Text2d, Scope>` for world
labels. Supply the target component alongside its binding; `Default` is not
required and no target is created automatically. If the target is missing when
the deferred add callback runs, the binding is removed with a warning. Supplied
components keep their settings. See [target bindings](https://github.com/SDA-31/bevy_fluent_typed/blob/main/docs/bindings.md).
A span binding owns its scope just like a root binding in Lazy. Its parent
`Text`/`Text2d`, hierarchy and styles belong to the application; refreshing a
span does not insert a root `Text`. All three targets keep their active-language
content while a new locale loads or fails validation.

For stored notices, use `Msg<Scope>` and render only when its scope is ready.
Storing a message alone creates no demand. Insert it as a `Localized`
binding or render it in a registered system that requests the resource.
When another consumer owns the request, you can also render the message
from a ready snapshot. Reading `modules()` leaves demand unchanged.

```rust,ignore
use bevy_fluent_typed::{Msg, View};
use texts::presentation::Hud;

let message = Msg::new(|hud: &View<'_, Hud>| hud.msg_title());

if let Ok(hud) = localization.modules().presentation().hud() {
    match message.render(hud) {
        Ok(text) => println!("{text}"),
        Err(error) => eprintln!("{error}"),
    }
}
```

`Msg::render` returns `Result<String, FormatError>` for a single attempt.
Use `Msg::render_view` if you already have a checked view. For an automatic
retry, attach the message to a target. This example needs the Spanish HUD
from [the earlier setup](#optional-manual-retention).

```rust,ignore
let label = Localized::<Text, Hud>::from(message)
    .with_locale(texts::Locale::Es)
    .with_fallback_locale(texts::Locale::En)
    .with_placeholder("—");
commands.spawn((Text::default(), label));
```

An unavailable primary module or a final formatting error can trigger one
retry of the whole closure in English. Waiting alone never triggers it.
The label returns to Spanish after recovery. See [fallback rules](https://github.com/SDA-31/bevy_fluent_typed/blob/main/docs/bindings.md#choose-a-fallback)
for handling errors inside a compound message.

Capture owned message arguments, not a translated string or an old module
snapshot. Replace the binding when captured values change. Editable text drafts
should use separate components: localization replaces bound text. Number
formatting stays application-owned; see the ICU4X example.
The [complete Msg update rules](https://github.com/SDA-31/bevy_fluent_typed/blob/main/docs/bindings.md#every-msg-rendering-and-update-path)
separate formatter invalidation, cached target repair and application-owned snapshots.
The provider defaults to `CachePolicy::Rendered`. Use
`.with_cache_policy(CachePolicy::None)` to retain tracking metadata without an
additional formatted-output cache; see [cache policies](https://github.com/SDA-31/bevy_fluent_typed/blob/main/docs/bindings.md#choose-a-providers-cache-policy)
for native repair, custom-adapter costs and paired accessibility handling.

## Change language and reload files

### Switch automatically

Use `set_locale` for a language picker. With the Spanish translation added
[above](#optional-manual-retention), run this system once on selection.

```rust,ignore
use bevy_fluent_typed::Localization;

type AppLocalization = Localization<texts::Translations>;

fn select_spanish(mut localization: ResMut<AppLocalization>) {
    localization.set_locale(texts::Locale::Es);
}
```

During loading, `locale()` and native resources still expose the active language.
`prepared_locale()` identifies the target. Each root publishes all requested
scopes that follow its language together when they are ready. Separate roots switch
independently. Keep screens that must switch together under one root.
Fixed-language bindings retain their chosen translations.

To select a branch independently, queue a generated command. With the
guide's Spanish HUD, these commands select Spanish for that leaf and give
the group an English fallback. Neither command requests data by itself.

```rust,ignore
commands.queue(texts::presentation::Hud::with_locale(texts::Locale::Es));
commands.queue(texts::Presentation::with_fallback_locale(texts::Locale::En));
```

Use `Hud::reset_locale()` to resume inheritance. A child overrides the
nearest parent rule. A group's `locale()` is its base language. Ask each
leaf for the actual language when formatting numbers. Command names can
collide with generated child names. For `inventory/load.ftl`, `inv.load()`
reads the child, `Inventory::_load()` queues a request when passed to
`commands.queue`, and `Inventory::with_locale(locale).load()` still works.
See [commands on types and instances](https://github.com/SDA-31/bevy_fluent_typed/blob/main/docs/multilocale.md#choose-a-language-for-a-branch).

A usable partial file can satisfy the label side of a switch. Missing
messages are handled during formatting. If the entire module is unavailable,
every affected label needs an allowed, available fallback for its scope.
A complete reader requires a full version of each leaf. If its sources
fail and there is no working copy, the search for a fallback rule starts
at that leaf and goes up to the root. A permitted fallback must supply a
complete file. Reading the leaf directly or through its parents gives
the same published version. `for_locale(locale)` still reports that exact
language. A separately selected branch can switch while the application
waits for confirmation of a root change.

Automatic selection runs through `Preparing → CommitPending → Idle` without
`Ready` or a call to `commit_locale()`. Any phase can pass between observations.
A target failure leaves the active language usable. After repairing the source,
repeat `set_locale(target)`, retry a failed requested scope with `load::<Scope>()`,
or send `ReloadCatalogs`. Repeating a pending target avoids duplicate loads.
Selecting the active language cancels a pending target and retries failed active
leaves without pinning scopes or reloading ready leaves.

To choose the initial language, insert `AppLocalization::new(texts::Locale::Es)`
before installing the plugin or call `set_locale` before the first app update.
The initial selection can bypass preparation. Otherwise the manifest default applies.

### Confirm after an animation

If an existing menu must finish closing before a switch, call
`localization.prepare_locale(texts::Locale::Es)` once when the player chooses
Spanish. The existing Lazy HUD binding owns its request. Keep processing frames.
Check the current phase and the animation independently on each `Update`.

```rust,ignore
use bevy_fluent_typed::{CommitLocaleError, PreparationStatus};

fn confirm_when_closed(
    localization: &mut AppLocalization,
    closed: bool,
) -> Result<(), CommitLocaleError> {
    match localization.preparation_status() {
        PreparationStatus::Ready if closed => localization.commit_locale(),
        PreparationStatus::Failed(error) => Err(CommitLocaleError::Failed(error)),
        _ => Ok(()),
    }
}
```

The helper confirms when both conditions hold. If the animation finishes
first, keep checking on subsequent frames. If loading finishes first, `Ready`
persists until confirmation or a change in demand. Handle a failure by offering
a retry. Drive the progress indicator separately, for example with
`resource_changed::<LocalizationProgress<texts::Translations>>`, so the end of
the animation is still observed when loading counts stay unchanged.

| `preparation_status()` | `commit_locale()` | Application action |
| --- | --- | --- |
| `Idle` | `Err(NotPrepared)` | Check `locale()` to distinguish publication from cancellation. |
| `Preparing` | `Err(Pending)` | Wait. An early call has no effect. |
| `Ready` | `Ok(())` | A manual confirmation moves the selection to `CommitPending`. |
| `CommitPending` | `Err(AlreadyScheduled)` | Keep waiting. The existing switch is still scheduled. |
| `Failed(error)` | `Err(Failed(error))` | Repair the source and retry. |

A successful call schedules publication at the first `PreUpdate`
`LocalizationSystems::Publish` boundary where all required leaves are ready.
A new request or `ReloadCatalogs` can delay it beyond the next frame.
The confirmation survives the delay. Removing a request reduces the set to check.
A required target failure revokes manual confirmation. Repeat `prepare_locale`
and confirm again after recovery. Repeating the same manual target without
a failure preserves an accepted confirmation. Taking over an automatic switch
with `prepare_locale` requires a fresh manual confirmation, even for the same
target. A different target replaces the previous selection.

Check `locale()` after `LocalizationSystems::Publish` in `PreUpdate`.
Show the HUD after checking its actual `Text` on the same entity in `PostUpdate`
after `LocalizationSystems::Refresh`. For a custom `AfterLayout` target, wait
for `LocalizationAccessibilitySet`. These boundaries describe ECS state.
See the [running transition example](https://github.com/SDA-31/bevy_fluent_typed/tree/main/examples/codegen)
for the ordinary frame loop.

### Preload a future screen

In Lazy or Manual an empty request set can become `Ready` without reading any
files. If a future screen needs the HUD immediately and no current owner
requests it, acquire a lease before or during preparation.

```rust,ignore
let hud_lease = localization.hold::<texts::presentation::Hud>();
localization.prepare_locale(texts::Locale::Es);
// Keep hud_lease in the transition state across frames.
```

This requests the HUD in both the active and selected languages. In Lazy,
release the lease after the screen's new bindings have taken over at
synchronization. A temporary lease is unnecessary when a binding already owns
the HUD. In Manual keep an explicit request for as long as the screen needs it.
Full already requests the entire language. A fixed request through
`for_locale_mut(locale).hold::<Scope>()` owns only that language and does
not add a following request to the switch. Check its readiness separately.
Ready target scopes can already be read through `for_locale`.

### Cancel or replace the selection

Call `cancel_preparation()` and release any temporary lease acquired for the
transition. Cancellation covers manual preparation and pending automatic
switching, releasing target snapshots and tasks/handles that no independent
fixed-language consumer still needs. Fixed-language pins, leases and bindings
keep their own demand and ready snapshots. External I/O may finish later, but
canceled attempts cannot replace the active language. Preparing the
active locale is immediately ready and performs no additional I/O. An empty
Lazy/Manual demand also needs no module acquisition.

Preparation retains active and target parsed leaves until cancellation or commit.
Application-owned clones and source buffers retain their usual lifetime. File
sources use Bevy's AssetReader and AssetLoader with private preparation assets
and per-attempt identities. A retry may wait asynchronously for obsolete handles
to retire; uncancelable readers or another owner retaining a handle may delay
readiness. Active consumers keep running. Source metadata must allow Bevy to
select the requested asset type; `.meta` files selecting another loader cause
preparation to fail. Remove that override or configure the source's metadata
policy. Watching and `ReloadCatalogs` continue after commit. Preparation does not
snapshot a changing archive or order overlapping external reloads; keep the
source coherent, as described below.

### Retry a load

On Bevy 0.17–0.20, use a message writer to retry requested files.

```rust,ignore
use bevy_fluent_typed::ReloadCatalogs;

fn reload(mut requests: MessageWriter<ReloadCatalogs<texts::Translations>>) {
    requests.write(ReloadCatalogs::default());
}
```

Run this once on the reload action. On Bevy 0.16.1 use `EventWriter::write`
or `World::send_event`. Reloads work without filesystem watching and can
recover initially missing files. The manifest stays fixed until you change
the plugin configuration and restart.

To watch files automatically, enable the runtime's `watch` feature on the normal
dependency and set `AssetPlugin::watch_for_changes_override` to `Some(true)`.
The selected asset source must support watching. Compatible prose edits can load
without recompiling. Changing the schema requires rebuilding the application.
Try the [live reload example](https://github.com/SDA-31/bevy_fluent_typed/blob/main/examples/live_reload/README.md)
to see a changed label and recover from an invalid edit.

### Log individual attempts

Read `CatalogUpdateReader<texts::Translations>` after `LocalizationSystems::Publish`
in `PreUpdate`. `Loaded` identifies a published module. `Rejected` carries the
path, failure and optional locale even if a later attempt already succeeded.
Use the notification itself when logging a past failure.

```rust,ignore
use bevy_fluent_typed::{CatalogUpdate, CatalogUpdateReader, View};

fn log_hud(mut updates: CatalogUpdateReader<texts::Translations>) {
    for update in updates.read() {
        if !update.affects::<View<texts::presentation::Hud>>() {
            continue;
        }

        match update {
            CatalogUpdate::Loaded { path, failures, .. } => {
                println!("{path} loaded after {} failed sources", failures.len());
            }
            CatalogUpdate::Rejected { locale, path, error, .. } => {
                eprintln!("{locale:?} {path} {:?} {error}", error.stage());
            }
            _ => {}
        }
    }
}
```

Both variants carry `target` and `failures`. `UpdateTarget::Both` means one
response served the resource and the view. Separate results use `Module`
or `View`. `affects::<texts::Presentation>()` filters full resources in the
group, and `affects::<View<texts::Presentation>>()` filters its labels.
Each `LoaderFailure` records the one-based registration number in `source`,
the `error` and its `stage()`. History follows source order and includes
the final rejection. A saved notification keeps that history after a retry
or unload.

Automatic switches report each failed load. Manual preparation before
confirmation reports errors through status alone. After confirmation, if two
modules fail in different frames, both failed attempts emit `Rejected`, even
when the first failure has already revoked confirmation. The same attempt never
generates another rejection just because a frame passed.

`CatalogUpdate`, `PreparationStatus`, `CommitLocaleError`, `LocalizationSystems`,
`ByteSourceError` and `ModuleFailureStage` are non-exhaustive. When handling
all notifications, match `Loaded` and `Rejected` explicitly and leave a neutral
fallback for future variants. See the
[upgrade guide](https://github.com/SDA-31/bevy_fluent_typed/blob/main/docs/migrations/README.md)
for the updated patterns.

## Scheduling and reload guarantees

Publication runs in PreUpdate's `LocalizationSystems::Publish`, then again in
PostUpdate before `LocalizationSystems::Refresh`, where text bindings refresh.
`set_locale` prepares the target while leaving the active controller locale and
resources usable. A ready target switches at PreUpdate Publish, then bindings
refresh in PostUpdate. Consumers that need the refreshed text in that frame
should run after `LocalizationSystems::Refresh`.

Checked leaves publish independently. A bad same-language reload keeps that
leaf's last good value; valid siblings can still change. Ordinary same-language
reloads have no multi-file transaction. Locale replacement commits its currently
requested target leaves together after validation, automatically with `set_locale`
or at the application's chosen time with `prepare_locale`/`commit_locale`.
Successful reloads publish fresh snapshots even if text is identical;
idle frames and unchanged siblings preserve resource identity and change ticks.

The plugin serializes its own reload requests per module and coalesces pending
retries. Watcher reloads and direct `AssetServer::reload` calls bypass that queue.
Bevy exposes no request generation before opening the reader or in a failure
event, so overlapping external reloads cannot always be ordered by request time.
If strict order matters, disable automatic watching and send `ReloadCatalogs`;
a custom reader must supply coherent data as well.

## Custom byte sources

For on-demand reading and unloading, use [Lazy](#automatic-module-lifetime)
with Bevy's asset system, or [manual loading](#manual-loading). [Custom asset sources](https://github.com/SDA-31/bevy_fluent_typed/blob/main/docs/asset-sources.md) let the
application supply transport, decompression and caching through an `AssetReader`.

`from_bytes` is for data the application has already obtained and intends to keep
in memory. **The plugin retains all supplied buffers for later loads and language
changes.** In Lazy, only parsing and resource creation wait for consumers;
removing consumers releases unneeded parsed resources, but retains input buffers.
Explicit Manual follows manual requests with the same buffer lifetime.

Keep `build.rs` and `translations!`. Generated accessors work with
these buffers too; only the plugin constructor changes. This path needs
`MinimalPlugins` or `DefaultPlugins`, without `AssetPlugin`.

For the guide's two English modules, read both files and keep the default Lazy:

```rust,ignore
let hud = std::fs::read("assets/localizations/en/presentation/hud.ftl")?;
let pause = std::fs::read("assets/localizations/en/screens/pause.ftl")?;
let plugin = LocalizationPlugin::<texts::Translations>::from_bytes([
    (texts::Locale::En, texts::presentation::Hud::PATH, hud),
    (texts::Locale::En, texts::screens::Pause::PATH, pause),
])?;
app.add_plugins(plugin);
```

Inserted bindings on every backend, native `Res` consumers on Bevy 0.18–0.20
and helper-registered readers on 0.16.1 and 0.17 request only the modules they need;
no explicit `load` call is needed. Supply Spanish buffers too if the application
will switch to Spanish.

`from_bytes` checks each `(locale, leaf path, bytes)` tuple immediately. Its
`ByteSourceError` distinguishes `UnknownLocale`, `UnknownPath` and
`DuplicateModule` for a repeated locale/path pair. Each case carries `locale`
and `path`. You may supply a subset of files. A missing buffer fails only
when requested. The ordinary constructor validates each file strictly.
The provider's default locale is selected
initially, unless a `Localization<C>` resource was inserted before the plugin.

For a runnable complete example, see [generated bytes](https://github.com/SDA-31/bevy_fluent_typed/blob/main/examples/codegen/src/bin/bytes.rs):

```sh
cargo run --manifest-path examples/codegen/Cargo.toml --bin bytes
```

For asynchronous acquisition outside Bevy's asset system, use `from_loader`.
The callback receives `(locale, leaf path)` and returns a result convertible
through `Into<Vec<u8>>`. A fresh `Vec<u8>` or `String` transfers its allocation;
a slice is copied once. Generated parsers pass the owned buffer into Fluent
without another full-source copy. Handwritten `Module::new` parsers receive
`Vec<u8>` and can transfer it to their own parser or borrow it locally.

The callback error must implement `Into<Box<dyn std::error::Error + Send + Sync>>`.
Pass a typed error through directly to preserve its cause, or convert a
display-only diagnostic to a string. For handwritten providers,
`Module::new_with_error::<Scope, _>` preserves a typed parser error under
the same bound. `Module::new` accepts parsers returning `Result<Scope, String>`.

`from_bytes` retains shared source bytes for reuse and supplies an owned copy
when parsing. Application captures and caches can also retain data. Loader
callbacks and parsers run on Bevy's I/O task pool; futures must be nonblocking
and any required executor integration is owned by the application. Reload
notifications and explicit retries use the same callback. This path has no
AssetServer file watching; send `ReloadCatalogs` after source changes.
See `LocalizationPlugin::from_loader` for cancellation, scheduling and reload
guarantees.

### Install an external language

Parse the language tag and give the plugin a file for the same generated
path. This example uses the quickstart's `title` message and selects Argentine
Spanish before plugin setup. The source contains only that HUD.

```rust,ignore
use bevy_fluent_typed::{Localization, LocalizationPlugin};
use texts::{Locale, Translations, presentation::Hud};

let spanish: Locale = "es-AR".parse()?;
let bytes = std::fs::read("packs/es-AR/presentation/hud.ftl")?;
let plugin = LocalizationPlugin::<Translations>::from_bytes([
    (spanish, Hud::PATH, bytes),
])?;
app.insert_resource(Localization::<Translations>::new(spanish))
    .add_plugins(plugin);
```

Generated `Locale` normalizes tags. `es-ar` and `es-AR` name the same
language. An external tag uses `Locale::Custom(_)`, while `Locale::iter()`
still lists only compiled languages. The application tracks installed packs.
Parsing a tag neither finds files nor adds a language to the manifest.
Use `from_bytes` or `from_loader` for extra languages. A change to the
typed message contract still requires a rebuild.

### Accept an incomplete translation

Enable partial acceptance only at sources where you want to keep usable
messages from an older pack. For retained bytes use `from_bytes_partial`.
For callbacks, wrap the individual loader in `partial`. Here the application
supplies three async functions taking `(Locale, &'static str)` and returning
`Result<Vec<u8>, E>`.

```rust,ignore
use bevy_fluent_typed::{LocalizationPlugin, partial};
use texts::{Translations, presentation::Hud};

let plugin = LocalizationPlugin::<Translations>::from_loader(partial(load_pack))
    .with_fallback_loader_for::<Hud>(load_cached_hud)?
    .with_fallback_loader(load_shipped)?;
app.add_plugins(plugin);
```

For each language and path, the plugin tries applicable sources in order
until all requested consumers have data or the list is exhausted.
While a source is pending it waits. After a read or validation error it
tries the next one. The HUD filter skips unrelated paths. Use a leaf with
its own parser from the same catalog. Group filters without a parser return
`LoaderRegistrationError::NoParser`. Adding either kind of loader to
`new(manifest)` returns `LoaderRegistrationError::Manifest`.

An accepted partial file must have usable messages. The checked view reports
excluded calls as `FormatError::Excluded`. For example, an older menu might
translate `play` as “Empezar” and omit `settings`. A button can show “Empezar”
immediately. A separate `Res<Menu>` reader can receive “Jugar” from a later
complete source. The missing `settings` call never searches later sources for
just that key. Use a [language fallback](https://github.com/SDA-31/bevy_fluent_typed/blob/main/docs/bindings.md#choose-a-fallback)
on its binding.

If only a complete resource was requested, the first accepted partial file
is retained for later demand. Until then its view stays `Unloaded`. A failed
replacement preserves each consumer's own usable version of that language.
Reloading starts a fresh pass. Unloading drops unpublished candidates.

<a name="without-code-generation"></a>

## Custom Bevy providers

If you already generate messages with `fluent-typed`, you can keep the typed
methods and supply the Bevy integration yourself. For the usual setup with
generated Bevy resources, follow the [quickstart](https://github.com/SDA-31/bevy_fluent_typed/blob/main/README.md#setup).
Both approaches work with custom byte sources.

The [direct fluent-typed example](https://github.com/SDA-31/bevy_fluent_typed/tree/main/examples/fluent_typed)
uses these dependencies on Bevy 0.20.

```toml
[dependencies]
bevy_fluent_typed = { version = "0.6.0", default-features = false, features = ["bevy-0-20"] }

[build-dependencies]
fluent-typed = { version = "0.11.0", features = ["build"] }
```

The application's `build.rs` calls `fluent_typed::build_from_locales_folder`.
The generated `L10nLanguage` has the message methods. The application wraps
it in a Bevy resource and implements `FluentScope` and `FluentCatalog`.
The plugin still handles loading, bindings, language changes and unloading.

Register a checked parser with `Module::new_with_error` and supply bytes with
`from_bytes` or `from_loader`. The example uses `L10nLanguage::new_external`
to validate a whole language as one module. If you already have a complete
provider, you can omit the build dependency and the build script.

For a provider that accepts only complete files, keep the defaults for
`SEPARATE_VIEW` and `assemble_limited`. Add these members to its
`FluentScope` implementation alongside `Catalog`, `module_paths` and `assemble`.

```rust,ignore
type Limited = Self;
type Checked<'a> = &'a Self;

fn checked(&self) -> Self::Checked<'_> {
    self
}

fn checked_limited(value: &Self::Limited) -> Self::Checked<'_> {
    value
}

fn limit(&self) -> Self::Limited {
    self.clone()
}
```

The [handwritten adapter](https://github.com/SDA-31/bevy_fluent_typed/blob/main/examples/fluent_typed/src/texts.rs)
shares an `Arc` on clone. Its `try_hello` returns the original `L10nError`.
The binding maps that error with `.map_err(Into::into)`. Supplying partial
bytes to a complete-only parser keeps its existing validation rules.
The default `FluentCatalog` accepts declared languages only. To support
other tags, implement `external_view` to return an empty navigation view
for supported locales without I/O or retention.

Enabling `manifest` adds the generator's runtime manifest API. See the
[feature table](https://github.com/SDA-31/bevy_fluent_typed/blob/main/docs/build.md#features)
for the features used during compilation and at runtime.

For advanced handwritten providers with groups, declare the immediate parent
in each child descriptor:

```rust,ignore
ScopeRegistration::new::<Hud>().with_parent::<Presentation>()
```

The parent must share the child's `FluentScope::Catalog`. Descriptors without a
parent are direct children of the catalog root; root observation includes every
registered descriptor, including existing providers without parent metadata.
Generated Bevy providers emit these relationships automatically from their accessor
hierarchy. The single module in the direct example has no parent.

## Headless application

The [minimal example](https://github.com/SDA-31/bevy_fluent_typed/blob/main/examples/minimal/README.md)
binds the HUD title to `Text`, prints `Ready` and exits without a window.
The following recipe adds a repeating runner and exits with an error
if loading fails. Build `src/main.rs` from these three blocks.

The imports and generated module:

```rust,ignore
use bevy::{
    app::{AppExit, ScheduleRunnerPlugin},
    prelude::*,
};
use bevy_fluent_typed::{
    Localization, LocalizationPlugin, ModuleStatus,
};
use std::time::Duration;

bevy_fluent_typed::translations!(mod texts);
```

Register the asset plugin after the headless runner.

```rust,ignore
fn main() -> AppExit {
    App::new()
        .add_plugins((
            MinimalPlugins.set(ScheduleRunnerPlugin::run_loop(Duration::from_millis(16))),
            AssetPlugin::default(),
            LocalizationPlugin::<texts::Translations>::new(texts::manifest()),
        ))
        .add_systems(Startup, show_title)
        .add_systems(Update, report_failure)
        .run()
}
```

The output and failure handling:

```rust,ignore
fn show_title(
    hud: Res<texts::presentation::Hud>,
    mut exit: MessageWriter<AppExit>,
) {
    println!("{}", hud.msg_title());
    exit.write(AppExit::Success);
}

fn report_failure(
    localization: Res<Localization<texts::Translations>>,
    mut exit: MessageWriter<AppExit>,
) {
    if let ModuleStatus::Failed(error) = localization.status::<texts::presentation::Hud>() {
        eprintln!("{error}");
        exit.write(AppExit::error());
    }
}
```

When distributing the executable, put the `assets/` folder beside it.
The generated manifest already contains the TOML configuration.
Ship the complete FTL files for each language.

## Upgrade an application

Start with the [0.6.0 migration guide](https://github.com/SDA-31/bevy_fluent_typed/blob/main/docs/migrations/README.md).
Replace explicit closure arguments such as `&Hud` with `&View<'_, Hud>`,
handle the result of manual renders and use `..` in notification patterns.
Review startup dependencies and publication timing.

Keep the default `Lazy` mode for inserted bindings and registered resource
consumers. Select `Full` to preserve eager loading, for example if existing
code polls the entire tree through `World`.

When configuring an application, use the value returned by
`LocalizationPlugin::with_cache_policy`, `ScopeRegistration::with_parent`,
`Localized::with_locale` and the BSN template's `with_locale`. Discarding any
of these results triggers a warning. `Debug` for the plugin, bindings, progress
and updates shows a compact description without loading files or running
message formatters.

## Compile-time mode boundaries

`Lazy`, `Full` and `Manual` implement the sealed `LoadingMode` trait. Explicit
requests and independent leases are available on Lazy and Manual. The compiler
rejects requests on Full and scopes
belonging to another root:

```compile_fail,E0599
use bevy_fluent_typed::{FluentCatalog, Full, Localization};
fn request<C: FluentCatalog>(state: &mut Localization<C, Full>) {
    state.load::<C>();
}
```

```compile_fail,E0599
use bevy_fluent_typed::{FluentCatalog, Full, Localization};
fn hold<C: FluentCatalog>(state: &mut Localization<C, Full>) {
    let _lease = state.hold::<C>();
}
```

```compile_fail,E0599
use bevy_fluent_typed::{FluentCatalog, Full, Localization};
fn release<C: FluentCatalog>(state: &mut Localization<C, Full>) {
    state.unload::<C>();
}
```

```compile_fail
use bevy_fluent_typed::{FluentCatalog, FluentScope, Manual, Localization};
fn wrong_root<C: FluentCatalog, S: FluentScope>(state: &mut Localization<C, Manual>) {
    state.load::<S>(); // S::Catalog must be C.
}
```

```compile_fail
use bevy_fluent_typed::LoadingMode;
struct Other;
impl LoadingMode for Other { const FULL: bool = false; }
```

## More recipes

- [Several languages](docs/multilocale.md): combine fixed-language and following bindings, or render through `Msg` manually.

- [Custom sources](https://github.com/SDA-31/bevy_fluent_typed/blob/main/docs/asset-sources.md): supply files through your own reader.
- [Decimal and percentage arguments](https://github.com/SDA-31/bevy_fluent_typed/blob/main/docs/formatting.md): reuse ICU4X formatters.
- [Build API](https://github.com/SDA-31/bevy_fluent_typed/blob/main/docs/build.md): explicit generation and feature selection.

## Custom components and semantic labels

See [application-defined bindings](https://github.com/SDA-31/bevy_fluent_typed/blob/main/docs/bindings.md)
for `Localized<Target, Scope>` on custom components and their String fields.
Bindings retain scope demand by entity presence in Lazy, without registration
or a user refresh system. The same interface
updates immutable AccessibleLabel on Bevy 0.19/0.20 after UI accessibility producers.
