# Render several languages

Use this API to show language names in their own languages, or keep an original
subtitle beside one following the game's language. Each root provider continues
owning its sources and one cache policy. Additional languages do not require
additional localization plugins.

## Choose a language for a branch

Use `Localization::set_locale` for the root. On a generated group or leaf,
queue a command to override its parent. The type works before the first load.

```rust,ignore
use texts::{Locale, Translations, presentation::Hud};

commands.queue(Translations::with_fallback_locale(Locale::En));
commands.queue(Hud::with_locale(Locale::Es));
```

The HUD now requests Spanish even when its parent follows another language.
Its bindings can retry in English. A binding's own `with_locale` or
`with_fallback_locale` takes precedence. Otherwise, each setting comes
from the nearest scope with a rule. Use `Hud::without_fallback_locale()`
to stop fallback inheritance. Queue `Hud::reset_fallback_locale()` or
`Hud::reset_locale()` to resume inheritance for that setting.

With `use bevy_fluent_typed::ScopeCommands;`, a loaded instance also works,
for example `commands.queue(hud.reset_locale())`. The command affects
the scope in the receiving world. It does not keep the snapshot alive.
Language settings alone create no demand. Queue
`Hud::with_locale(Locale::Es).load()` to also pin the scope, then
`Hud::unload()` to release that pin without losing the setting.

If a child is called `load`, as in `inventory/load.ftl`, `inventory.load()`
continues to navigate to the child. Queue `Inventory::_load()` or
`inventory._load()` on that parent. The chained
`Inventory::with_locale(Locale::Es).load()` still works.

In mixed groups, `group.locale()` reports the base language. Read each
leaf's `locale()` for the actual language of its messages and numbers.
A full resource resolves its fallback separately for each leaf, starting
at that leaf. A group binding checks its own fallback rule, then the group
and its ancestors. The [whole binding retries](bindings.md#choose-a-fallback)
once in a single language.

## Keep each language name in its own language

The [bindings example](../examples/bindings/src/widgets.rs) defines
`language-name` in each language's `ui/greeting.ftl`. The menu uses a single
message and selects the language separately on each row.

```rust,ignore
let name = Msg::<Greeting>::new(|greeting| greeting.msg_language_name());

for locale in [Locale::En, Locale::Es, Locale::Ru] {
    commands.spawn((
        Text::default(),
        Localized::<Text, _>::from(name.clone()).with_locale(locale),
    ));
}
```

The rows always read “English”, “Español” and “Русский”. Calling
`localization.set_locale(Locale::Es)` switches the rest of the interface to
Spanish. The [process test](../examples/bindings/tests/bindings.rs) checks the
three names alongside a title that follows the active language.

## Show an original subtitle beside a translation

A binding follows its scope by default. Fix its language explicitly:

```rust,ignore
let message = Msg::<Dialog>::new(|dialog| dialog.msg_line());
commands.spawn((Text::default(), Localized::<Text, _>::from(message.clone())));
let fixed = commands
    .spawn((
        Text::default(),
        Localized::<Text, _>::from(message.clone()).with_locale(Locale::Ru),
    ))
    .id();
```

`with_locale` preserves automatic message and catalog updates. If you expect to
reuse a message or change a label's selected language later, consider keeping
a separate `Msg`. You can then create replacement bindings from it. For example,
omitting the modifier makes the new binding follow the provider again:

```rust,ignore
commands.entity(fixed).insert(Localized::<Text, _>::from(message));
```

The target component remains application-owned. Replacing `Localized` preserves
that target and other entities' bindings. Replace the message as well when its
captured arguments change.

Native BSN on Bevy 0.20 accepts the modifier inside the scene:

```rust,ignore
bsn! {
    Text
    Localized::<Text, Dialog>::from(message).with_locale(Locale::Ru)
}
```

On Bevy 0.19, configure the binding in ordinary Rust before passing it through
the typed constructor. This form also works on 0.20:

```rust,ignore
let binding = Localized::<Text, Dialog>::from(message).with_locale(Locale::Ru);
bsn! {
    Text
    Localized::<Text, Dialog>::from(binding)
}
```

Fixed bindings still react to translation reloads; removing the last one
releases its language's demand.
The [BSN locale tests](../examples/bsn/src/tests/locales.rs) cover native syntax,
fixed/following labels, cloned binding conversion, replacement from a retained
message, reload/release and different languages for Text, Text2d, TextSpan and
AccessibleLabel.

For application-owned strings, you can render a `Msg<Dialog>` against a
fixed-language scope. First request the scope:

```rust,ignore
localization.for_locale_mut(Locale::Ru).load::<Dialog>();
```

After the scope is ready, use the ordinary generated navigation and message:

```rust,ignore
let dialog = localization.for_locale(Locale::Ru).modules().dialog()?;
let text = message.render(dialog)?;
```

`modules()` is the usual typed navigation path. `LocaleAccess` also implements
`Deref` to the provider's navigation type, allowing a shorter generated path:

```rust,ignore
let dialog = localization.for_locale(Locale::Ru).dialog()?;
```

Both paths borrow the same ready scope and report the same readiness errors.
Neither starts loading or retains modules. Use the explicit `modules()` path
when a module name matches a `LocaleAccess` method, such as `catalog` or `status`.
Handwritten providers keep their own navigation types; direct calls follow those
types' normal borrowed-method rules, without new `Copy` or `Clone` requirements.

`for_locale` returns a read-only `LocaleAccess`. Reading never loads modules.
Missing data uses the existing `ModuleError`, with its language, module path
and latest attempt status. `status` and `progress` inspect readiness. A root is
complete only when all its modules are ready; prefer the smallest scope needed
by the screen.

`for_locale_mut` returns `LocaleAccessMut` for explicit fixed-language requests,
available with every loading mode. `load` is an idempotent fixed-language pin,
released by the corresponding `unload`. For independent ownership, use `hold`
and retain its `ModuleLease` until the screen closes. Dropping the access does
not release a pin or a lease. The controller's `load` and `hold` follow
the selected scope's language. Overlapping requests share acquisition
while retaining independent ownership.

Lazy bindings retain their selected language and scope. Manual bindings still
require explicit requests. Full retains the complete active-language root;
fixed bindings additionally retain their selected scopes. Neither inspection
nor an unused compiled language triggers loading. Same-language reload failures
keep the last usable snapshot. Use `with_placeholder("—")` for a label
waiting on a new request or out of usable languages. The default is empty.

`set_locale` still publishes the new active language only when its following
consumers are ready. Fixed consumers keep their languages. An unrelated pending
fixed module does not block this publication. A `Res<Scope>` follows the
scope's settings independently of any one label. CachePolicy controls
formatted binding output. Parsed catalogs remain available while requested.

Native root progress counts demand for the active language, including its fixed
consumers. Preparation progress follows the consumers moving with the game
language. Inspect another language with `for_locale(locale).progress::<Scope>()`.

Replace a binding normally when selecting another language. A write through
`bypass_change_detection` does not update its automatic language demand.
The existing message-identity invalidation remains separate from that demand.
