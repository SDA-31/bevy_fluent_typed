# Text and application component bindings

One generated catalog, English/Spanish/Russian, ordinary Bevy spawning. Run from
the runtime repository:

```sh
cargo run --locked --manifest-path examples/bindings/Cargo.toml
cargo run --locked --manifest-path examples/bindings/Cargo.toml -- --no-cache
cargo test --locked --manifest-path examples/bindings/Cargo.toml
```

In an enclosing workspace, use `-p localization-bindings-example` instead of the
manifest path. This example uses Bevy 0.20 by default and also supports 0.19.
For that backend, change both normal dependencies:

```toml
[dependencies]
bevy = { version = "0.19.0", default-features = false, features = ["bevy_ui_widgets"] }
bevy_fluent_typed = { path = "../..", default-features = false, features = ["bevy-0-19"] }
```

Leave the build dependency unchanged. Refresh the applicable `Cargo.lock` after
changing the manifest, before running the commands above with `--locked`.
For external applications use the
[quickstart](../../README.md#setup); local paths here exercise this checkout.
For simultaneous generator development, use the [override](../../docs/build.md#work-on-local-checkouts).

## One item in the world and inventory

The [inventory systems](src/scenario/inventory.rs) use one `Msg<Items>` for a health
potion. Its `Text2d` label and `Text` inventory row change from English to
Russian together. The example removes the row, switches to Spanish and opens
the inventory again from the saved message. Both entities now show
“Poción de salud”. The [binding guide](../../docs/bindings.md#share-an-item-name-between-the-world-and-inventory)
explains why hiding the row keeps its catalog loaded.

The [language menu](../../docs/multilocale.md#keep-each-language-name-in-its-own-language)
uses `with_locale` for a different purpose. Its rows stay in English, Spanish
and Russian while the flight HUD follows the selected language.

## Automatic bindings

[main.rs](src/main.rs) adds the source plugin and an ordinary Startup system.
Native and custom targets use the same `Localized<Target, Scope>` binding.
[widgets.rs](src/widgets.rs) contains the spawning code:

```rust,ignore
let message = Msg::<Greeting>::new(|greeting| greeting.msg_detail("Ada"));

commands.spawn((
    Text::default(),
    TextColor(Color::srgb(0.2, 0.8, 0.9)),
    Localized::<Text, Greeting>::from(message.clone()),
));

commands.spawn((
    Text2d::default(),
    Localized::<Text2d, Greeting>::from(message),
));
```

The first argument is the target. Bindings update `Text`, `Text2d`, `TextSpan`
and `AccessibleLabel` independently; `Localized<Text, _>` never adds an
accessibility label. All targets are supplied explicitly alongside their binding;
`Default` is optional. A missing target removes its binding with a warning and
creates no component. Explicit components preserve your styling and layout.
The span belongs to a text hierarchy supplied by the application.

The ordinary button has a `Node`, `AccessibleLabel` and its binding on the root,
and a child with `Text` and its binding. Bevy owns its layout and interaction;
these two bindings own its translated name and visible caption. BSN is optional;
see its [separate example](../bsn) for scene syntax and composition.

[targets.rs](src/widgets/targets.rs) demonstrates three levels of integration:

- `Title` implements only Data/Filter and `apply` for its String field, without
  implementing Default. The default update requests sequential apply.
- `Badge` adds direct query writes, native change tracking and `set_text` to skip
  unchanged work. Its Default is used explicitly by the application's spawn code.
- `Caption` uses one Query with required mutable Caption/CaptionMirror data and
  `Without<CaptionPaused>`. Its pure `needs_update` skips Idle, and a mirror-only
  edit is repaired from Caption without reading Msg. The application supplies
  both components; removing either component later is respected.

Custom targets need no registration or extra plugin; see
[custom component bindings](../../docs/bindings.md#bind-a-custom-component).
The optional public hooks support direct query writes, lazy structural work and
post-batch confirmation. All targets share the same metadata and executor;
there are no auxiliary user Query parameters or arbitrary SystemParam hook.

The [show_widgets system](src/scenario.rs) switches languages without recreating
entities, replaces the Caption and Badge messages with owned `Grace`
arguments, and leaves the other bindings alone. It also pauses Caption, replaces
its Msg while excluded, then verifies that reentry catches up. It removes consumers separately,
leaving the existing Caption intact after removing its binding, then verifies
that removing the last binding owner releases the catalog in default Lazy.
There is no explicit load call or user refresh system.

`--no-cache` runs this same scenario with
`LocalizationPlugin::with_cache_policy(CachePolicy::None)`, inherited by every
scope in the provider. Without it, `Rendered` retains formatter output for
repair. None keeps native identity/tick metadata but no extra formatted string;
native text formats again for application edits to an existing target.
Caption skips Idle and repairs its mirror from the existing component; the simpler
Title's apply-only adapter reads text every eligible refresh and therefore formats every
refresh under None. AccessibleLabel follows Bevy's ordinary hooks; node-only edits
and removal do not trigger a separate localization repair. Loading and language-switch behavior are identical. See
[cache policy tradeoffs](../../docs/bindings.md#choose-a-providers-cache-policy).

The program runs without a window, GPU or font assets. `App::run()` drives
the demo. Systems in `Last` check the updated text, accessibility nodes and
binding lifetimes after `PostUpdate`. The inventory checks
`language.status::<View<Items>>()` to detect release of the checked catalog.
Only a separate request for a complete catalog would publish `Res<Items>`. The
[process test](tests/bindings.rs) runs the automatic scenario under both policies
with a deadline.

[MIT](LICENSE), including the translation fixtures.
