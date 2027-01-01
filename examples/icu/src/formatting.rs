//! Application-owned ICU services and locale-aware deferred text bindings.
use std::{collections::HashMap, sync::Arc};

use bevy_fluent_typed::bevy::{ecs as bevy_ecs, prelude::*};
use bevy_fluent_typed::{FluentCatalog, Localized};
use icu_decimal::{DecimalFormatter, input::Decimal, options::GroupingStrategy};
use icu_experimental::dimension::percent::formatter::PercentFormatter;
use icu_locale_core::Locale as IcuLocale;
use writeable::Writeable;

use crate::texts::presentation::Hud;
use crate::texts::{Locale, Translations};

/// Application services, created once for each installed locale.
pub(crate) struct LocaleFormats {
	decimal: DecimalFormatter,
	percent: PercentFormatter<DecimalFormatter>,
}

/// Shared immutable services; cloning the Arc does not rebuild ICU formatters.
#[derive(Resource)]
pub(crate) struct NumberFormats(Arc<HashMap<Locale, LocaleFormats>>);

impl NumberFormats {
	/// This example ships the entire embedded catalog.
	pub(crate) fn try_new(grouping: GroupingStrategy) -> Result<Self, Box<dyn std::error::Error>> {
		Self::for_locales(Translations::locales().iter().copied(), grouping)
	}

	/// Include external packs and fallback languages when preparing the application.
	pub(crate) fn for_locales(
		installed: impl IntoIterator<Item = Locale>,
		grouping: GroupingStrategy,
	) -> Result<Self, Box<dyn std::error::Error>> {
		let mut formats = HashMap::new();

		for locale in installed {
			// Numbering preferences are explicit; the message language remains `ar`.
			let language: IcuLocale = match locale {
				Locale::Ar => "ar-EG-u-nu-arab",
				_ => locale.as_ref(),
			}
			.parse()?;
			let decimal = DecimalFormatter::try_new((&language).into(), grouping.into())?;
			let percent = PercentFormatter::try_new_with_decimal_formatter(
				(&language).into(),
				decimal.clone(),
				Default::default(),
			)?;
			formats.insert(locale, LocaleFormats { decimal, percent });
		}

		Ok(Self(Arc::new(formats)))
	}
}

/// IDs let this headless example inspect the same entities across language changes.
#[derive(Resource)]
pub(crate) struct Labels {
	pub(crate) damage: Entity,
	pub(crate) chance: Entity,
}

/// Bevy injects the resource here. Closures capture shared services, not a borrowed Res.
pub(crate) fn spawn_labels(mut commands: Commands, formats: Res<NumberFormats>) {
	let damage = commands
		.spawn((
			Text::default(),
			damage_text("12345.60".parse().unwrap(), &formats),
		))
		.id();
	let chance = commands
		.spawn((
			Text2d::default(),
			chance_text("0.125".parse().unwrap(), &formats),
		))
		.id();
	commands.insert_resource(Labels { damage, chance });
}

/// Keep the original exact amount and select formatting from the current catalog.
pub(crate) fn damage_text(amount: Decimal, formats: &NumberFormats) -> Localized<Text, Hud> {
	let formats = Arc::clone(&formats.0);

	Localized::<Text, Hud>::new(move |catalog| {
		// Hide a number if its pack arrived before the application configured ICU.
		let Some(service) = formats.get(&catalog.locale()) else {
			return Ok(String::new());
		};

		let text = service.decimal.format_to_string(&amount);

		catalog.msg_damage(text)
	})
}

/// Convert the stored ratio to the percent units expected by PercentFormatter.
pub(crate) fn chance_text(ratio: Decimal, formats: &NumberFormats) -> Localized<Text2d, Hud> {
	let formats = Arc::clone(&formats.0);

	Localized::<Text2d, Hud>::new(move |catalog| {
		let Some(service) = formats.get(&catalog.locale()) else {
			return Ok(String::new());
		};

		let mut percent = ratio.clone();
		percent.multiply_pow10(2); // Exact conversion: 0.125 of the whole is 12.5 percent.
		percent.trim_start(); // Scaling also moves visible leading padding; do not display 012.5%.
		let text = service
			.percent
			.format(&percent)
			.write_to_string()
			.into_owned();

		catalog.msg_chance(text)
	})
}
