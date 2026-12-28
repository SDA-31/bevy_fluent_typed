# Bind text with a handwritten catalog

Use this example if your application already defines its own Rust types for
translations. If you want Rust methods generated from FTL, start with
[minimal](../minimal). You can also [supply your own bytes](../codegen/src/bin/bytes.rs)
and keep generated methods.

## Run

```sh
cargo run --locked --manifest-path examples/no_codegen/Cargo.toml
```

[main.rs](src/main.rs) creates one `Text` entity. Its binding reads the greeting
from the current `Texts` resource.

```rust
Localized::<Text, Texts>::new(|texts| texts.hello.clone())
```

When the plugin publishes a new `Texts` resource, it updates the label in
`PostUpdate`. In `Last`, `show_greeting` prints the label and requests the next
language. The app exits after the Russian greeting.

```text
Hello!
¡Hola!
Привет!
```

## Why write `texts.rs`?

In `minimal`, [build.rs](../minimal/build.rs) calls `bevy_fluent_typed::build()`.
It uses `fluent-typed` to generate message methods and adds the Bevy resources
and trait implementations. Here [texts.rs](src/texts.rs) defines the catalog
and its Bevy integration by hand. This example uses only the runtime API of
`fluent-typed`.

Rust checks the field `texts.hello`. It cannot check the string key in
`bundle.msg("hello", None)` against your FTL. Rename `hello` in the file
and this example still compiles. The [provider tests](tests/provider.rs)
catch the missing key when `Texts::parse` loads the file.

The plugin needs two traits to use your own catalog.

1. `FluentCatalog` lists the languages and registers `Texts::parse` for
   `ui/greeting.ftl`. For [English](assets/localizations/en/ui/greeting.ftl)
   it reads `hello = Hello!` and stores `"Hello!"` in the `hello` field.
   The greeting takes no arguments, so the parser can format it once.
2. `FluentScope` tells the plugin which files a binding needs. Here one file
   supplies the entire resource, so the same `Texts` type represents both
   the file and the complete catalog.

See [handwritten catalogs](../../GUIDE.md#without-code-generation) for the
dependency settings and providers with multiple files.
