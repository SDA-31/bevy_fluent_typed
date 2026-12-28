# Generate messages directly with `fluent-typed`

Use this example if you already generate messages with [fluent-typed](https://github.com/akesson/fluent-typed)
and want to bind them to Bevy text. The directory name `no_codegen` refers to
the disabled `bevy_fluent_typed/codegen` feature. The application still generates
typed Rust methods for its translations.

For a new project, [minimal](../minimal) also generates the Bevy integration.

## Run

```sh
cargo run --locked --manifest-path examples/no_codegen/Cargo.toml
```

The same `Text` entity displays three greetings as the language changes.

```text
Hello, Ada!
¡Hola, Ada!
Привет, Ada!
```

## From FTL to a typed call

[English](assets/localizations/en/ui/greeting.ftl) defines the argument type.

```ftl
# $name (String) - Player name.
hello = Hello, { $name }!
```

[build.rs](build.rs) calls `fluent_typed::build_from_locales_folder`.
It writes `l10n.rs` and one FTL file per language to Cargo's `OUT_DIR`.
The generated `L10n` enum lists the languages. `L10nLanguage` provides
`msg_hello(name)`, which accepts a string.

In [main.rs](src/main.rs), the binding supplies the name each time Bevy
refreshes the label.

```rust
Localized::<Text, Texts>::new(|texts| texts.msg_hello("Ada"))
```

Try replacing `"Ada"` with `42`. Rust rejects the call at compile time.
Add another message to all three languages and its method becomes available
on `texts` without changing the adapter.

## What the Bevy adapter does

- [texts.rs](src/texts.rs) wraps `L10nLanguage` in a cloneable `Texts`
  resource. `Arc` shares the parsed bundle and `Deref` exposes its methods.
- `FluentCatalog` uses `L10n` for the language list and default. It registers
  one parser. `L10nLanguage::new_external` checks incoming bytes against the
  generated message contract before Bevy publishes the resource.
- `FluentScope` tells Bevy that a binding requesting `Texts` needs one module.
  All source files for a language share that module.
- `embedded_catalog` in `main.rs` supplies the generated files through
  `LocalizationPlugin::from_bytes`. If you add a language, include its file
  and choose when to display it. Rust flags both incomplete matches.

[Cargo.toml](Cargo.toml) enables `build` on `fluent-typed` in the build script.
The application uses the runtime re-export from `bevy_fluent_typed`. This setup
needs neither `fluent_typed_codegen` nor `localization.toml`.

See [custom Bevy providers](../../GUIDE.md#custom-bevy-providers) for the
dependency settings and [provider tests](tests/provider.rs) for invalid FTL.
