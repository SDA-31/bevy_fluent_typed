//! Exercise 0.4 generation in the disposable workspace without changing the released dependency.
use crate::Result;
use serde_json::Value;
use std::{fs, path::Path};

/// Add a regional menu to the real asset source consumer in this fixture only.
pub(crate) fn prepare(root: &Path, manifest: &mut String) -> Result<()> {
	let before = "fluent_typed_codegen = { version = \"0.3.0\"";
	let after = "fluent_typed_codegen = { version = \"0.4.0\"";

	if manifest.matches(before).count() != 1 {
		return Err("review the regional fixture against the new generator requirement".into());
	}

	*manifest = manifest.replace(before, after);
	let example = root.join("examples/asset_source");
	let catalog = example.join("assets/localizations");
	let config = catalog.join("localization.toml");
	let settings = fs::read_to_string(&config)?;
	fs::write(
		config,
		format!("{settings}\n[locales.ru-KZ]\nparent = 'ru'\n"),
	)?;

	for (tag, text) in [
		("en", include_str!("../fixtures/regional/en.ftl")),
		("es", include_str!("../fixtures/regional/es.ftl")),
		("ru", include_str!("../fixtures/regional/ru.ftl")),
		("ru-KZ", include_str!("../fixtures/regional/ru-KZ.ftl")),
	] {
		let directory = catalog.join("translations").join(tag);
		fs::create_dir_all(&directory)?;
		fs::write(directory.join("menu.ftl"), text)?;
	}

	// Reuse the asset reader probe and its backend-specific registration.
	let tests = example.join("tests");
	fs::write(
		tests.join("support/regional.rs"),
		include_str!("../fixtures/regional/menu.rs"),
	)?;
	let loading = tests.join("loading.rs");
	let mut contents = fs::read_to_string(&loading)?;
	contents.push_str("\n#[path = \"support/regional.rs\"]\nmod regional;\n");
	fs::write(loading, contents)?;
	Ok(())
}

/// A version match alone cannot prove Cargo selected the requested checkout.
pub(crate) fn verify_generator(graph: &Value, directory: &Path) -> Result<()> {
	let packages = graph["packages"]
		.as_array()
		.ok_or("missing Cargo packages")?;
	let mut matches = packages
		.iter()
		.filter(|package| package["name"] == "fluent_typed_codegen");
	let package = matches
		.next()
		.ok_or("generator absent from the resolved graph")?;
	let manifest = package["manifest_path"]
		.as_str()
		.ok_or("missing generator manifest path")?;

	if matches.next().is_some()
		|| package["version"] != "0.4.0"
		|| fs::canonicalize(manifest)? != fs::canonicalize(directory.join("Cargo.toml"))?
	{
		return Err("expected only the pinned regional generator checkout".into());
	}

	Ok(())
}
