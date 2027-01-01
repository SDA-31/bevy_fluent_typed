## Injecting ICU formatters through Bevy resources

To display `12,345.60` in English and `12.345,60` in Spanish, keep the
original decimal in the binding. Each time the binding runs, choose the
formatter for `catalog.locale()` and pass the formatted string to Fluent.
This lets a language change update both the number and its label.

Run the [ICU4X example](https://github.com/SDA-31/bevy_fluent_typed/blob/main/examples/icu/README.md)
to see decimals and percentages on existing `Text` and `Text2d` entities.
Its [formatting module](https://github.com/SDA-31/bevy_fluent_typed/blob/main/examples/icu/src/formatting.rs)
shows how to share formatters through a Bevy resource. The application
chooses the formatting rules and dependencies. See
[ICU4X](https://docs.rs/icu/) or
[ICU](https://unicode-org.github.io/icu/userguide/format_parse/) for other
formats such as currencies and dates.

### Pass a formatted value to a message

In the [example's English HUD](https://github.com/SDA-31/bevy_fluent_typed/blob/main/examples/icu/assets/localizations/en/presentation/hud.ftl),
both messages accept the formatted value as a string.

```ftl
# $value (String) - Locale-formatted damage.
damage = Damage: { $value }
# $value (String) - Complete localized percentage, including symbol and spacing.
chance = Chance: { $value }
```

In [main.rs](https://github.com/SDA-31/bevy_fluent_typed/blob/main/examples/icu/src/main.rs),
the application inserts its `NumberFormats` resource once and registers
`spawn_labels` in `Startup`. The system receives `Res<NumberFormats>` and
creates a binding for each label. Each binding receives a checked HUD
view and returns `catalog.msg_damage(text)` or `catalog.msg_chance(text)`.

For a mixed group, select ICU services from each leaf's `locale()`.
A [fallback](https://github.com/SDA-31/bevy_fluent_typed/blob/main/docs/bindings.md#choose-a-fallback)
reruns the whole closure.
Keep the original value so the retry recomputes both display and grammar.
For category selectors, pass the same prepared Decimal to ICU4X PluralRules
and send the category keyword to Fluent as a separate `String`.
The [plural tests](https://github.com/SDA-31/bevy_fluent_typed/blob/main/tests/consumer/catalog/plurals.rs) exercise a
`ru-RU` fallback and an independently selected numbers leaf.

Include external packs and fallback languages in
`NumberFormats::for_locales(installed, GroupingStrategy::Auto)`.
The example returns `Ok(String::new())` for an unconfigured language.
This deliberately hides the value and counts as a successful call.

If the value or formatting rules change, replace the affected binding.
Replacing the resource alone leaves existing bindings with their original
`Arc`. Switching languages reuses the formatters already in that shared map.

### Add ICU4X to the application

The [example](https://github.com/SDA-31/bevy_fluent_typed/blob/main/examples/icu/Cargo.toml)
uses `icu_decimal` for decimals and `icu_experimental` for percentages.
If you only display decimals, you can omit `icu_experimental`.

```toml
[dependencies]
icu_decimal = { version = "2.4", features = ["alloc"] }
icu_experimental = "=0.7.0"
icu_locale_core = "2.4"
icu_provider = { version = "2.4", features = ["sync"] }
writeable = "0.6"
```

### Format a percentage

The example stores a ratio of `0.125`. ICU4X's experimental `PercentFormatter`
takes percent units, so the binding scales the ratio once to `12.5` and
calls `trim_start()` to remove any leading zero introduced by scaling.
ICU4X supplies the sign and spacing. The same value appears as `12.5%`
in English and `12,5 %` in Spanish. Keep the percent sign out of the FTL
when you pass the complete formatted string.

The [example's ICU notes](https://github.com/SDA-31/bevy_fluent_typed/blob/main/examples/icu/README.md#icu-api-boundaries)
cover precision, the pinned experimental formatter and Arabic percent signs.
