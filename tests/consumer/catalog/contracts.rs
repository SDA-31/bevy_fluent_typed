//! Checked parsing must be equally strict with or without the Bevy adapter.
use crate::{Locale, Translations};

#[test]
fn plain_and_integrated_parsers_reject_changed_keys_variables_and_references() {
	let modules: Vec<_> = super::modules(Locale::En);
	let index = modules
		.iter()
		.position(|(path, _)| *path == "presentation/hud.ftl")
		.unwrap();

	for original in super::newline_variants(modules[index].1) {
		assert_contract_changes(&modules, index, &original);
	}
}

fn assert_contract_changes(modules: &[(&str, &str)], index: usize, original: &str) {
	assert!(Translations::from_modules(Locale::En, modules).is_ok());
	let mut baseline = modules.to_vec();
	baseline[index].1 = original;
	assert!(Translations::from_modules(Locale::En, &baseline).is_ok());
	assert!(super::raw::Translations::from_modules(super::raw::Locale::En, &baseline).is_ok());

	for candidate in [
		original.replace("Pilot { $name }", "Pilot"),
		original.replace("$name", "$other"),
		original.replace("caption = { title }", "caption = Fixed caption"),
		original.replace("caption = { title }", "caption = { detail }"),
		original.replace("caption = { title }", "caption = { -absent }"),
		original.replace("Pilot { $name }", "Pilot { NUMBER($name) }"),
		original.replace("title = Flight HUD", ""),
		format!("{original}\nunexpected = New key\n"),
		format!("{original}\ntitle = Duplicate\n"),
		original.replace(
			".hint = Visible HUD",
			".hint = Visible HUD\n    .hint = Duplicate",
		),
		original.replace(
			"Press { $icon } to continue",
			"Press { $icon } { $icon } to continue",
		),
	] {
		assert_ne!(candidate, original, "fixture must change the contract");
		let mut sources = modules.to_vec();
		sources[index].1 = &candidate;
		assert!(
			Translations::from_modules(Locale::En, &sources).is_err(),
			"{candidate}"
		);
		assert!(
			super::raw::Translations::from_modules(super::raw::Locale::En, &sources).is_err(),
			"{candidate}"
		);
	}

	let candidate = original
		.replace("Flight HUD", "Changed HUD")
		.replace("Pilot", "Captain");
	let mut sources = modules.to_vec();
	sources[index].1 = &candidate;
	assert_eq!(
		Translations::from_modules(Locale::En, &sources)
			.unwrap()
			.presentation()
			.hud()
			.msg_title(),
		"Changed HUD"
	);
	assert_eq!(
		super::raw::Translations::from_modules(super::raw::Locale::En, &sources)
			.unwrap()
			.presentation()
			.hud()
			.msg_title(),
		"Changed HUD"
	);
}

#[test]
fn embedded_and_installed_hud_require_only_the_selected_file() {
	use crate::texts::{self, presentation::Hud};
	use localization_runtime::LocalizationManifest;
	use std::fs;

	texts::embed_manifest! { const SELECTED = presentation::Hud; }
	let embedded = SELECTED;
	let locale = Locale::Es;
	let bytes = embedded.read(locale.as_ref(), Hud::PATH).unwrap();
	let hud = Hud::from_manifest(locale, &embedded).unwrap();
	let directory = tempfile::tempdir().unwrap();
	let files = LocalizationManifest::from_config(
		embedded.config().clone(),
		directory.path().join("localization.toml"),
	);
	let root = directory
		.path()
		.join(&files.config().translations_directory);
	let selected = root.join(locale.as_ref()).join(Hud::PATH);
	fs::create_dir_all(selected.parent().unwrap()).unwrap();
	fs::write(&selected, &bytes).unwrap();
	assert_eq!(files.read(locale.as_ref(), Hud::PATH).unwrap(), bytes);

	let installed = Hud::from_manifest(locale, &files).unwrap();
	assert_eq!(installed.msg_title(), hud.msg_title());
	assert_eq!(installed.msg_caption_hint(), hud.msg_caption_hint());
	assert_eq!(installed.msg_detail("Ada"), hud.msg_detail("Ada"));
	assert!(installed.msg_detail("Ada").contains("Ada"));

	// A compatible external update does not change the embedded catalog.
	let original = std::str::from_utf8(&bytes).unwrap();
	let edited = original.replace("Piloto", "Capitán");
	assert_ne!(edited, original);
	fs::write(&selected, &edited).unwrap();
	let updated = Hud::from_manifest(locale, &files).unwrap();
	assert!(updated.msg_detail("Ada").contains("Capitán"));
	assert!(hud.msg_detail("Ada").contains("Piloto"));

	// A usable source-language file must not mask a bad or absent translation.
	let source = root.join("en").join(Hud::PATH);
	fs::create_dir_all(source.parent().unwrap()).unwrap();
	fs::write(&source, embedded.read("en", Hud::PATH).unwrap()).unwrap();
	assert!(Hud::from_manifest(Locale::En, &files).is_ok());

	for invalid in [edited.replace("$name", "$who").into_bytes(), vec![0xff]] {
		fs::write(&selected, invalid).unwrap();
		assert!(Hud::from_manifest(locale, &files).is_err());
	}

	fs::remove_file(&selected).unwrap();
	let error = Hud::from_manifest(locale, &files).unwrap_err();
	assert!(error.to_string().contains("hud.ftl"), "{error}");
	assert!(updated.msg_detail("Ada").contains("Capitán"));
}
