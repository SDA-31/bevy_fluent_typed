# ICU4X formatters as Bevy resources

Switch languages and watch the same two Bevy entities display a damage
amount and a percentage. The application uses ICU4X to format each value.
Fluent supplies the surrounding words.

| Language | UI text (`Text`) | World text (`Text2d`) |
| --- | --- | --- |
| English | Damage: 12,345.60 | Chance: 12.5% |
| Spanish | Daño: 12.345,60 | Probabilidad: 12,5 % |

## Run

Run these commands from the repository root. The program prints the labels
in Arabic, English, Spanish and Russian without opening a window.

```sh
cargo run --manifest-path examples/icu/Cargo.toml
cargo test --manifest-path examples/icu/Cargo.toml
```

The program uses `texts::embed_manifest!()`. To compare embedded translations
with files loaded through Bevy, run
`cargo test --locked --manifest-path examples/icu/Cargo.toml --test formatting`.
The [loading tests](tests/formatting.rs) switch languages on the same
entities. The file test installs only the prepared FTL files under a new
asset root and uses the configuration from `texts::manifest()`. Neither
source needs `localization.toml` at runtime.

## Follow the source

1. Open [hud.ftl](assets/localizations/en/presentation/hud.ftl).
   Both messages declare `$value` as a `String`. The percentage includes the
   sign and any spaces, so the translator only places `{ $value }` in the label.
2. In [main.rs](src/main.rs), the app creates `NumberFormats` once and inserts
   it as a Bevy resource. `spawn_labels` receives it through `Res<NumberFormats>`.
3. In [formatting.rs](src/formatting.rs), `damage_text` captures the original
   decimal and an `Arc` shared by the bindings. Each time the binding runs,
   it selects the formatter for `catalog.locale()` and passes the resulting
   string to `catalog.msg_damage(text)`.
4. In the same file, `chance_text` converts the ratio `0.125` to `12.5`
   percent and calls `catalog.msg_chance(text)` with the formatted percentage.
5. In `Last`, `show_labels` reads the two refreshed components and requests
   the next language. [tests/formatting.rs](tests/formatting.rs) checks both
   labels after a language switch and verifies that the entity IDs stay the same.

[build.rs](build.rs) generates the typed `texts::presentation::Hud` catalog
through `bevy_fluent_typed::build()`. See the [minimal example](../minimal/README.md)
for the steps from a message key to a Rust method. [Cargo.toml](Cargo.toml)
lists the ICU4X dependencies the application uses. For your own project,
follow the [registry setup](../../README.md#setup). When working on both
libraries, see the [local generator override](../../docs/build.md#work-on-local-checkouts).
On Bevy 0.16.1, use `EventWriter<AppExit>` in place of `MessageWriter<AppExit>`.

## Language and value changes

In the default Lazy mode, the bindings keep the HUD loaded while the labels
exist. Language changes and accepted catalog reloads rerun the bindings
with the current catalog. A [fallback](../../docs/bindings.md#choose-a-fallback)
also reruns the closure, selecting the formatter for that attempt.

For external packs, pass your installed and fallback languages to
`NumberFormats::for_locales(installed, GroupingStrategy::Auto)`.
`Translations::locales()` covers the embedded languages only. If a
formatter is missing, this example deliberately returns `Ok(String::new())`.
The label stays empty without a retry. Supply the formatter and replace
the binding to display the value. The tests add Turkish at runtime and
check a partial pack under both cache policies. The damage amount falls
back to “Damage: 0.00” while the percentage stays “Şans: %12,5”.

For Arabic the application explicitly selects `ar-EG-u-nu-arab`; the catalog
language remains `ar`. Real applications can configure their own regional and
numbering-system preferences without deriving currency or units from a language.

Changing a value means replacing its binding. Replacing the formatter resource
does **not** update already captured Arcs or notify the runtime automatically.
Rebuild affected bindings when formatter settings change; the regression suite
demonstrates this distinction. Moving an entity does not reformat its number.

## ICU API boundaries

[ICU4X DecimalFormatter](https://docs.rs/icu_decimal/latest/icu_decimal/struct.DecimalFormatter.html)
formats exact `icu_decimal::input::Decimal` values, preserving visible precision.
This input is not `rust_decimal::Decimal` and the example never routes it through
`f64`. Apply any rounding explicitly at the application boundary.

[PercentFormatter](https://docs.rs/icu_experimental/0.7.0/icu_experimental/dimension/percent/formatter/struct.PercentFormatter.html)
is currently experimental. Only this example pins `icu_experimental = "=0.7.0"`;
applications should assess that stability separately. Its input is already in
percent units: `12.5` formats as `12.5%` in English. This application stores a
ratio, so it scales `0.125` by 100 exactly once with `Decimal::multiply_pow10(2)`
and removes shifted leading padding with `trim_start()` (otherwise `012.5%`).
ICU owns the symbol, spacing, separators and digit shapes; no Rust `%` suffix is
appended. The tests also check Turkish prefix placement directly through ICU.

Known limitation of the pinned experimental data: `ar-EG-u-nu-arab` produces
Arabic-Indic digits but an ASCII `%` with left-to-right marks, not the Arabic
percent sign U+066A. The example preserves and tests that actual ICU output; it
does not substitute characters. Applications requiring U+066A should verify a
suitable ICU version/backend rather than assume the numbering preference covers
percentage symbols too.

`icu_decimal/alloc` enables String output; `icu_provider/sync` enables sharing
ICU payloads across Bevy threads. Formatter initialization errors are returned
from startup. Demonstration values are bounded; validate arbitrary input and
scaling/rounding limits according to your application's numeric domain.

The app explicitly embeds source bytes and parses them during updates. It does
not perform asynchronous file loading. The separate [integration suite](../../tests/consumer/README.md) tests real filesystem
hot reload. String assertions preserve Fluent isolation but do not prove visual
RTL layout, glyph shaping, fonts or UI mirroring.

## License

[MIT](LICENSE), for this example and its translation fixtures only.
