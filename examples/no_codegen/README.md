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

In `minimal`, [build.rs](../minimal/build.rs) generates the Rust catalog and
its Bevy integration. Here [texts.rs](src/texts.rs) defines both by hand.
Each language has one FTL file, also called a module.

1. `FluentCatalog` lists the languages and registers `Texts::parse` for
   `ui/greeting.ftl`.
2. `Texts::parse` uses `fluent-typed` at runtime. For [English](assets/localizations/en/ui/greeting.ftl)
   it reads `hello = Hello!` and stores `"Hello!"` in the `hello` field.
   The greeting takes no arguments, so the parser can format it once.
3. `FluentScope` tells the plugin which files a binding needs. Here one file
   supplies the entire resource, so the same `Texts` type represents both
   the file and the complete catalog.

See [handwritten catalogs](../../GUIDE.md#without-code-generation) for the
dependency settings and providers with multiple files.
