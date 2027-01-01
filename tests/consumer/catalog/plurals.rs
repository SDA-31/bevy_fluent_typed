//! Decimal text and grammar use the leaf selected for each formatting attempt.
use crate::{Locale, Translations, texts::Numbers};
use icu_decimal::{DecimalFormatter, input::Decimal};
use icu_locale_core::Locale as IcuLocale;
use icu_plurals::{PluralCategory, PluralRules};
use localization_runtime::bevy::prelude::*;
use localization_runtime::{
	CachePolicy, FluentCatalog, FormatError, Localization, LocalizationPlugin, Localized,
	ModuleStatus, Msg, View, fluent_typed::L10nError,
};
use std::{
	sync::{Arc, Mutex},
	time::{Duration, Instant},
};

fn number_arguments(
	value: Decimal,
	installed: impl IntoIterator<Item = Locale>,
) -> impl Fn(Locale) -> (&'static str, String) {
	let formatters: Vec<_> = installed
		.into_iter()
		.map(|locale| {
			let language: IcuLocale = locale.as_ref().parse().unwrap();
			let formatter =
				DecimalFormatter::try_new((&language).into(), Default::default()).unwrap();
			let rules = PluralRules::try_new_cardinal((&language).into()).unwrap();
			(locale, formatter, rules)
		})
		.collect();

	move |language| {
		let (_, formatter, rules) = formatters
			.iter()
			.find(|(locale, _, _)| *locale == language)
			.expect("fixture installed all required ICU services");
		let text = formatter.format_to_string(&value);
		let selector = match rules.category_for(&value) {
			PluralCategory::Zero => "zero",
			PluralCategory::One => "one",
			PluralCategory::Two => "two",
			PluralCategory::Few => "few",
			PluralCategory::Many => "many",
			PluralCategory::Other => "other",
		};

		(selector, text)
	}
}

fn message(value: Decimal) -> Msg<Translations> {
	let arguments = number_arguments(value, Translations::locales().iter().copied());

	Msg::new(move |catalog: &View<'_, Translations>| {
		let numbers = catalog.numbers();
		let (selector, text) = arguments(numbers.locale());

		numbers.msg_remaining(selector, text)
	})
}

fn plain(app: &App, entity: Entity) -> String {
	app.world()
		.get::<Text>(entity)
		.unwrap()
		.0
		.replace(['\u{2068}', '\u{2069}'], "")
}

fn wait(app: &mut App, ready: impl Fn(&Localization<Translations>) -> bool) {
	let deadline = Instant::now() + Duration::from_secs(10);

	loop {
		app.update();

		if ready(app.world().resource::<Localization<Translations>>()) {
			return;
		}

		assert!(Instant::now() < deadline, "plural binding timed out");
		std::thread::sleep(Duration::from_millis(1));
	}
}

#[test]
fn deferred_decimal_text_and_plural_category_follow_language_switches() {
	let mut app = App::new();
	app.add_plugins((MinimalPlugins, AssetPlugin::default()))
		.add_plugins(LocalizationPlugin::<Translations>::new(
			crate::texts::embed_manifest!(),
		));
	let entity = app
		.world_mut()
		.spawn((
			Text::new(""),
			Localized::<Text, _>::from(message(Decimal::from(22))),
		))
		.id();
	app.finish();
	app.cleanup();

	for (locale, expected) in [
		(Locale::En, "22 items left"),
		(Locale::Es, "Quedan 22 elementos"),
		(Locale::Ru, "Осталось 22 предмета"),
		(Locale::En, "22 items left"),
	] {
		app.world_mut()
			.resource_mut::<Localization<Translations>>()
			.set_locale(locale);
		wait(&mut app, |state| {
			state.locale() == locale && state.status::<View<Translations>>() == ModuleStatus::Ready
		});
		assert_eq!(plain(&app, entity), expected);
	}
}

#[test]
fn decimal_visible_precision_and_native_numeric_selectors_remain_distinct() {
	let english = super::load(Locale::En);

	for (input, expected) in [("1", "1 item left"), ("1.0", "1.0 items left")] {
		let actual = message(input.parse().unwrap()).render(&english).unwrap();
		assert_eq!(actual.replace(['\u{2068}', '\u{2069}'], ""), expected);
	}

	assert_eq!(english.numbers().msg_native(0), "Empty");
	assert_eq!(english.numbers().msg_native(1), "One item");
	assert_eq!(english.numbers().msg_native(2), "Several items");
}

#[test]
fn a_single_render_reports_only_the_selected_broken_branch() {
	// Deliberately bypass loading checks to exercise a Fluent error at call time.
	let numbers = Numbers::new_unchecked(
		Locale::En,
		"native = { $count ->\n    [0] { $missing }\n   *[other] Available\n    }\n",
	)
	.unwrap();
	let message = |count: i32| Msg::<Numbers>::new(move |numbers| numbers.msg_native(count));

	assert_eq!(message(10).render(&numbers).unwrap(), "Available");
	let error = message(0).render(&numbers).unwrap_err();
	assert!(matches!(
		error.l10n_error(),
		Some(L10nError::Format { id, .. }) if id == "native"
	));
}

const INCOMPLETE: &str = "native = { $count ->\n    [0] Empty\n   *[other] Available\n    }\n";

#[test]
fn a_pinned_numbers_leaf_chooses_icu_independently_of_the_root() {
	let russian: Locale = "ru-RU".parse().unwrap();
	let numbers = include_bytes!("../assets/localizations/translations/ru/numbers.ftl");
	let modules = super::modules(Locale::En)
		.into_iter()
		.map(|(path, text)| (Locale::En, path, text.as_bytes()))
		.chain([(russian, Numbers::PATH, numbers.as_slice())]);
	let plugin = LocalizationPlugin::<Translations>::from_bytes(modules).unwrap();
	let mut app = App::new();

	app.add_plugins((MinimalPlugins, plugin)).add_systems(
		Startup,
		move |mut commands: Commands| {
			commands.queue(Numbers::with_locale(russian));
		},
	);

	let arguments = number_arguments(Decimal::from(10_021), [Locale::En, russian]);
	let caption = Localized::<Text, Translations>::new(move |catalog| {
		let title = catalog.catalog().msg_title()?;
		let numbers = catalog.numbers();
		let (plural, text) = arguments(numbers.locale());
		let remaining = numbers.msg_remaining(plural, text)?;

		Ok(format!("{title} · {remaining}"))
	});

	let entity = app.world_mut().spawn((Text::default(), caption)).id();
	app.finish();
	app.cleanup();
	wait(&mut app, |state| {
		state.for_locale(russian).status::<View<Numbers>>() == ModuleStatus::Ready
			&& state.status::<View<Translations>>() == ModuleStatus::Ready
	});

	assert_eq!(
		plain(&app, entity),
		"Product catalog · Остался 10\u{a0}021 предмет"
	);
	assert_eq!(
		app.world()
			.resource::<Localization<Translations>>()
			.locale(),
		Locale::En
	);
}

#[test]
fn a_handled_exclusion_and_an_empty_success_do_not_retry() {
	let partial = Numbers::new_partial(Locale::En, INCOMPLETE).unwrap();
	let message = Msg::<Numbers>::new(|numbers| numbers.msg_remaining("other", "0"));
	let view = View::from_limited(&partial);

	assert!(matches!(
		message.render_view(&view),
		Err(FormatError::Excluded(_))
	));
	assert_eq!(
		message
			.render(super::load(Locale::En).numbers())
			.unwrap()
			.replace(['\u{2068}', '\u{2069}'], ""),
		"0 items left"
	);

	for policy in [CachePolicy::Rendered, CachePolicy::None] {
		let plugin = LocalizationPlugin::<Translations>::from_bytes_partial([(
			Locale::En,
			Numbers::PATH,
			INCOMPLETE.as_bytes(),
		)])
		.unwrap()
		.with_cache_policy(policy);
		let mut app = App::new();

		app.add_plugins((MinimalPlugins, plugin));
		let handled = app
			.world_mut()
			.spawn((
				Text::default(),
				Localized::<Text, Numbers>::new(|numbers| {
					numbers
						.msg_remaining("other", "0")
						.or_else(|_| numbers.msg_native(0))
				})
				.with_fallback_locale(Locale::Ru),
			))
			.id();
		let empty = app
			.world_mut()
			.spawn((
				Text::new("stale"),
				Localized::<Text, Numbers>::new(|_| Ok(String::new()))
					.with_fallback_locale(Locale::Ru)
					.with_placeholder("—"),
			))
			.id();
		app.finish();
		app.cleanup();
		wait(&mut app, |state| {
			state.status::<View<Numbers>>() == ModuleStatus::Ready
		});
		app.update();

		assert_eq!(plain(&app, handled), "Empty");
		assert!(plain(&app, empty).is_empty());
		let state = app.world().resource::<Localization<Translations>>();
		assert_eq!(
			state.for_locale(Locale::Ru).status::<View<Numbers>>(),
			ModuleStatus::Unloaded
		);
	}
}

#[test]
fn retry_recomputes_the_title_decimal_and_plural_on_one_external_language() {
	let russian: Locale = "ru-RU".parse().unwrap();
	let sources = super::modules(Locale::En)
		.into_iter()
		.map(|(path, text)| {
			let text = if path == Numbers::PATH {
				INCOMPLETE
			} else {
				text
			};

			(Locale::En, path, text.as_bytes())
		})
		.chain(
			super::modules(Locale::Ru)
				.into_iter()
				.map(|(path, text)| (russian, path, text.as_bytes())),
		);

	for policy in [CachePolicy::Rendered, CachePolicy::None] {
		let plugin = LocalizationPlugin::<Translations>::from_bytes_partial(sources.clone())
			.unwrap()
			.with_cache_policy(policy);
		let mut app = App::new();

		app.add_plugins((MinimalPlugins, plugin));
		// Keep both views ready so there is exactly one calculation and one retry.
		let [primary, fallback] = [Locale::En, russian].map(|locale| {
			app.world_mut()
				.spawn((
					Text::default(),
					Localized::<Text, Translations>::new(|catalog| catalog.catalog().msg_title())
						.with_locale(locale),
				))
				.id()
		});
		app.finish();
		app.cleanup();
		wait(&mut app, |state| {
			[Locale::En, russian].into_iter().all(|locale| {
				state.for_locale(locale).status::<View<Translations>>() == ModuleStatus::Ready
			})
		});
		assert_eq!(plain(&app, primary), "Product catalog");
		assert_eq!(plain(&app, fallback), "Каталог товаров");

		let arguments = number_arguments(Decimal::from(10_021), [Locale::En, russian]);
		let calls = Arc::new(Mutex::new(Vec::new()));
		let attempts = Arc::clone(&calls);
		let caption = Msg::<Translations>::new(move |catalog| {
			let title = catalog.catalog().msg_title()?;
			let numbers = catalog.numbers();
			let (plural, text) = arguments(numbers.locale());
			attempts
				.lock()
				.unwrap()
				.push((numbers.locale(), plural, text.clone()));
			let remaining = numbers.msg_remaining(plural, text)?;

			Ok(format!("{title} · {remaining}"))
		});

		let entity = app
			.world_mut()
			.spawn((
				Text::new("stale"),
				Localized::<Text, _>::from(caption).with_fallback_locale(russian),
			))
			.id();
		app.update();

		assert_eq!(
			plain(&app, entity),
			"Каталог товаров · Остался 10\u{a0}021 предмет"
		);
		assert_eq!(
			calls.lock().unwrap().as_slice(),
			[
				(Locale::En, "other", "10,021".to_owned()),
				(russian, "one", "10\u{a0}021".to_owned()),
			]
		);
		assert_eq!(plain(&app, primary), "Product catalog");
	}
}
