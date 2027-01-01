#[path = "../src/texts.rs"]
mod texts;

use bevy_fluent_typed::fluent_typed::L10nError;
use bevy_fluent_typed::{FluentCatalog, FluentScope, Msg};
use texts::{L10n, Texts};

#[test]
fn generated_greeting_accepts_the_name_at_render_time() {
	let texts = Texts::parse(
		L10n::En,
		include_bytes!(concat!(env!("OUT_DIR"), "/en.ftl")).to_vec(),
	)
	.unwrap();

	for name in ["Ada", "Grace"] {
		let text = texts.msg_hello(name);
		let greeting = Msg::<Texts>::new(move |texts| texts.try_hello(name).map_err(Into::into));

		assert_eq!(text, format!("Hello, \u{2068}{name}\u{2069}!"));
		assert_eq!(greeting.render(&texts).unwrap(), text);
	}

	assert_eq!(Texts::locales(), &[L10n::En, L10n::Es, L10n::Ru]);
	assert_eq!(Texts::default_locale(), L10n::En);
	assert_eq!(Texts::module_paths(), &["ui/greeting.ftl"]);
}

#[test]
fn generated_contract_rejects_incompatible_candidates_before_publication() {
	for source in [
		"hello = { $missing }",
		"hello = { missing }",
		"other = Hello!",
	] {
		assert!(matches!(
			Texts::parse(L10n::En, source.as_bytes().to_vec()),
			Err(L10nError::Validation { .. })
		));
	}

	for source in ["hello = {", ""] {
		assert!(Texts::parse(L10n::En, source.as_bytes().to_vec()).is_err());
	}
}
