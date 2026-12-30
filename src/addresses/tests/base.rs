use super::relative_folder;
use std::path::Path;

#[test]
fn only_one_complete_root_is_removed() {
	for (directory, root, expected) in [
		("assets/localizations/.", "assets", "localizations"),
		("assets/localizations", ".", "assets/localizations"),
		("./Resources/Localizations", "./Resources/", "Localizations"),
		("./assets/pack/texts", "assets/pack", "texts"),
		("assets/assets", "assets", "assets"),
		("assets", "assets", ""),
		("assets/./assets/.", "./assets", "assets"),
		("../shared/.", "../shared", ""),
		("../shared", "../shared", ""),
		("../shared/lang", "../shared", "lang"),
	] {
		assert_eq!(
			relative_folder(Path::new(directory), Path::new(root)).as_deref(),
			Some(Path::new(expected)),
			"{directory} under {root}"
		);
	}

	for directory in [
		"assets2/localizations",
		"assets-old/localizations",
		"other/assets",
		"../shared",
		"assets/../other",
	] {
		assert!(relative_folder(Path::new(directory), Path::new("assets")).is_none());
	}
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
#[test]
fn absolute_root_uses_the_file_readers_base_without_accessing_the_source_tree() {
	let base = crate::bevy::asset::io::file::FileAssetReader::get_base_path();
	let directory = Path::new("unused-root/texts");

	assert_eq!(
		relative_folder(directory, &base.join("unused-root")).as_deref(),
		Some(Path::new("texts"))
	);
	assert!(relative_folder(directory, &base.join("other-root")).is_none());
}
