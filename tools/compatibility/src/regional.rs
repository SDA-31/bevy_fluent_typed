//! Exercise regional catalog assembly and delivery in the disposable workspace.
use crate::{Result, fixture::Fixture};
use serde_json::Value;
use std::process::Command;
use std::{fs, path::Path};

/// Add a regional menu to the real asset source consumer in this fixture only.
pub(crate) fn prepare(root: &Path, backend: &str) -> Result<()> {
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
		let directory = catalog.join(tag);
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

	let client = root.join("client");
	fs::create_dir_all(client.join("src"))?;
	let minimal = root.join("examples/minimal");
	let manifest = fs::read_to_string(minimal.join("Cargo.toml"))?
		.replace("localization-example", "shared-client")
		.replace(
			"assets/localizations/localization.toml",
			"../shared/localization.toml",
		)
		.replace("\"../..\"", "\"..\"");
	fs::write(client.join("Cargo.toml"), manifest)?;
	fs::copy(minimal.join("build.rs"), client.join("build.rs"))?;
	fs::copy(
		tests.join("support/requests.rs"),
		client.join("src/requests.rs"),
	)?;
	let mut program = include_str!("../fixtures/regional/shared_manifest.rs").to_owned();

	if matches!(backend, "bevy-0-16" | "bevy-0-17") {
		program = program.replace(
			"AssetSourceBuilder::new(",
			"AssetSourceBuilder::default().with_reader(",
		);
	}

	fs::write(client.join("src/main.rs"), program)?;
	let shared = root.join("shared");

	for (locale, title) in [("es", "Jugar"), ("en", "Play")] {
		let folder = shared.join(locale);
		fs::create_dir_all(&folder)?;
		fs::write(folder.join("menu.ftl"), format!("play = {title}\n"))?;
	}

	fs::write(
		shared.join("localization.toml"),
		"source-language = 'en'\ntranslations-directory = '.'\n",
	)?;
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

	let selected = Command::new("cargo")
		.current_dir(directory)
		.args(["metadata", "--format-version=1", "--no-deps"])
		.output()?;
	if !selected.status.success() {
		return Err(String::from_utf8_lossy(&selected.stderr)
			.into_owned()
			.into());
	}
	let selected: Value = serde_json::from_slice(&selected.stdout)?;
	let version = selected["packages"]
		.as_array()
		.and_then(|list| list.iter().find(|p| p["name"] == "fluent_typed_codegen"))
		.and_then(|p| p["version"].as_str())
		.ok_or("missing selected version")?;

	if matches.next().is_some()
		|| package["version"] != version
		|| fs::canonicalize(manifest)? != fs::canonicalize(directory.join("Cargo.toml"))?
	{
		return Err("expected only the selected fluent_typed_codegen checkout".into());
	}

	Ok(())
}

/// Run the compiled binary outside Cargo. Neither the TOML nor its original tree ships.
pub(crate) fn check_shared(fixture: &Fixture<'_>) -> Result<()> {
	let build = fixture.cargo(
		&[
			"build",
			"--locked",
			"-p",
			"shared-client",
			"--message-format=json-render-diagnostics",
		],
		true,
	)?;
	if !build.status.success() {
		return Err(String::from_utf8_lossy(&build.stderr).into_owned().into());
	}

	let binary = build
		.stdout
		.split(|&byte| byte == b'\n')
		.filter_map(|line| serde_json::from_slice::<Value>(line).ok())
		.filter(|item| item["target"]["name"] == "shared-client")
		.find_map(|item| item["executable"].as_str().map(std::path::PathBuf::from))
		.ok_or("missing shared client executable")?;
	let install = tempfile::tempdir()?;
	let client = install.path().join("client");
	fs::create_dir(&client)?;
	let exe = client.join(binary.file_name().ok_or("missing executable name")?);
	fs::copy(binary, &exe)?;
	let shared = install.path().join("shared/es");
	fs::create_dir_all(&shared)?;
	fs::write(shared.join("menu.ftl"), "play = Iniciar\n")?;
	let result = Command::new(exe)
		.current_dir(client)
		.env_remove("CARGO_MANIFEST_DIR")
		.status()?;
	if !result.success() {
		return Err(format!("shared manifest failed: {result}").into());
	}
	Ok(())
}
