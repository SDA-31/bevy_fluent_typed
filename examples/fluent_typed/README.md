# Generate messages directly with `fluent-typed`

[fluent-typed](https://github.com/akesson/fluent-typed) generates `msg_hello(name)`
from a Fluent message. This example implements the Bevy provider and a
checked greeting for `Localized` bindings.

To generate the Bevy provider too, see [the codegen example](../codegen).

## Run

```sh
cargo run --locked --manifest-path examples/fluent_typed/Cargo.toml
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
Localized::<Text, Texts>::new(|texts| texts.try_hello("Ada").map_err(Into::into))
```

Try replacing `"Ada"` with `42`. Rust rejects the call at compile time.
Add another message to all three languages for a new direct method.
For a binding, add a checked call beside `try_hello` in [texts.rs](src/texts.rs).
It borrows the same bundle and returns the original `L10nError`, which
the closure converts into `FormatError` so the runtime can retry.

## What the Bevy adapter does

- [texts.rs](src/texts.rs) wraps `L10nLanguage` in a cloneable `Texts`
  resource. `Arc` shares the parsed bundle and `Deref` exposes its methods.
- `FluentCatalog` uses `L10n` for the language list and default. It registers
  one parser. `L10nLanguage::new_external` checks incoming bytes against the
  generated message contract before Bevy publishes the resource.
- `FluentScope` tells Bevy that a binding requesting `Texts` needs one module.
  All source files for a language share that module. This provider accepts
  only complete bundles. `Limited = Self` shares a clone, and `Checked<'a>`
  borrows `&'a Self` through both `checked` and `checked_limited`.
- `embedded_catalog` in `main.rs` supplies the generated files through
  `LocalizationPlugin::from_bytes`. If you add a language, include its file
  and choose when to display it. Rust flags both incomplete matches.

[Cargo.toml](Cargo.toml) enables `build` on `fluent-typed` in the build script.
The application uses the runtime re-export from `bevy_fluent_typed`, which
shares catalog types with `fluent_typed_codegen`. No `localization.toml` or
Bevy build adapter is required.

See [custom Bevy providers](../../GUIDE.md#custom-bevy-providers) for the
dependency settings and [provider tests](tests/provider.rs) for invalid FTL.
