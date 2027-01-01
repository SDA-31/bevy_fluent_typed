//! The installed menu is self-contained even when its authored source was partial.
use super::{Dir, Path, load_one, texts};
use bevy_fluent_typed::{LocalizationManifest, ModuleFailureStage, ModuleStatus};
use texts::Menu;

fn render(menu: &Menu) -> [String; 6] {
	[
		menu.msg_product().to_owned(),
		menu.msg_play().to_owned(),
		menu.msg_play_tooltip().to_owned(),
		menu.msg_quit().to_owned(),
		menu.msg_welcome("Ada").to_owned(),
		menu.msg_harvest().to_owned(),
	]
}

#[test]
fn regional_menu() {
	let locale: texts::Locale = "ru-KZ".parse().unwrap();
	let bytes = std::fs::read(concat!(env!("OUT_DIR"), "/prepared/ru-KZ/menu.ftl")).unwrap();
	let embedded = texts::embed_manifest!();
	assert_eq!(embedded.read("ru-KZ", "menu.ftl").unwrap().as_ref(), bytes);
	let menu = Menu::from_manifest(locale, &embedded).unwrap();
	let expected = render(&menu);
	assert_eq!(menu.dsc_play().tooltip.format(), menu.msg_play_tooltip());
	assert_eq!(embedded.config(), texts::manifest().config());
	assert_eq!(
		texts::Locale::default(),
		<texts::Translations as bevy_fluent_typed::FluentCatalog>::default_locale()
	);
	assert_eq!(
		expected
			.clone()
			.map(|s| s.replace(['\u{2068}', '\u{2069}'], "")),
		[
			"Orbit",
			"Начать",
			"Открыть",
			"Выход",
			"Привет, Ada!",
			"Урожай: тутовник"
		]
	);
	assert_eq!(
		Menu::from_manifest(texts::Locale::Ru, &embedded)
			.unwrap()
			.msg_harvest()
			.replace(['\u{2068}', '\u{2069}'], ""),
		"Урожай: шелковица"
	);

	let path = Path::new("localizations/ru-KZ/menu.ftl");
	let parent = Path::new("localizations/ru/menu.ftl");
	let root = Path::new(env!("OUT_DIR")).join(format!("regional-install-{}", std::process::id()));
	let installed = root.join(path);
	std::fs::create_dir_all(installed.parent().unwrap()).unwrap();
	std::fs::write(&installed, &bytes).unwrap();
	let manifest = LocalizationManifest::from_config(
		embedded.config().clone(),
		root.join("localizations/localization.toml"),
	);
	assert_eq!(
		render(&Menu::from_manifest(locale, &manifest).unwrap()),
		expected
	);

	let files = Dir::default();
	files.insert_asset(path, bytes.clone());
	let (good, status) = load_one::<Menu>(files.clone(), locale, path);
	assert_eq!(status, ModuleStatus::Ready);
	assert_eq!(render(good.world().resource::<Menu>()), expected);

	files.remove_asset(path);
	let parent_bytes = embedded.read("ru", "menu.ftl").unwrap().into_owned();
	files.insert_asset(parent, parent_bytes.clone());
	std::fs::remove_file(&installed).unwrap();
	std::fs::create_dir_all(root.join(parent).parent().unwrap()).unwrap();
	std::fs::write(root.join(parent), parent_bytes).unwrap();
	assert!(Menu::from_manifest(locale, &manifest).is_err());
	let (missing, status) = load_one::<Menu>(files.clone(), locale, path);
	assert!(
		matches!(status, ModuleStatus::Failed(ref e) if e.stage() == ModuleFailureStage::Load),
		"{status:?}"
	);
	assert!(!missing.world().contains_resource::<Menu>());

	let invalid = std::str::from_utf8(&bytes)
		.unwrap()
		.replace("$name", "$who");
	files.insert_asset(path, invalid.into_bytes());
	let (invalid, status) = load_one::<Menu>(files, locale, path);
	assert!(
		matches!(status, ModuleStatus::Failed(ref e) if e.stage() == ModuleFailureStage::Parse),
		"{status:?}"
	);
	assert!(!invalid.world().contains_resource::<Menu>());
	assert_eq!(render(good.world().resource::<Menu>()), expected);
	std::fs::remove_file(root.join(parent)).unwrap();
}
