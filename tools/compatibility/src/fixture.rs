//! Copy only the MIT library and example, never the consuming game's workspace.
use crate::{Options, Result};
use std::{
	fs,
	path::{Path, PathBuf},
	process::{Command, Output},
};

// Bevy 0.16 calls the application exit writer EventWriter.
const EXIT_WRITER_FILES: &[&str] = &[
	"examples/minimal/src/main.rs",
	"examples/codegen/src/greeting.rs",
	"examples/codegen/src/bin/progress.rs",
	"examples/codegen/src/bin/transition.rs",
	"examples/live_reload/src/console.rs",
	"examples/live_reload/src/bin/typed_resources.rs",
	"examples/icu/src/main.rs",
];

pub(crate) struct Fixture<'a> {
	pub(crate) path: PathBuf,
	options: &'a Options,
}

impl<'a> Fixture<'a> {
	pub(crate) fn new(source: &Path, options: &'a Options, version: &str) -> Result<Self> {
		// Retain failed fixtures and audit logs as well as successful ones.
		let path = tempfile::Builder::new()
			.prefix(&format!("bevy-fluent-{version}-"))
			.tempdir()?
			.keep();
		println!("Fixture: {}", path.display());

		for name in [
			"Cargo.toml",
			"LICENSE",
			"README.md",
			"GUIDE.md",
			".rustfmt.toml",
			"src",
			"tests",
			"docs",
			"examples/minimal",
			"examples/live_reload",
			"examples/codegen",
			"examples/fluent_typed",
			"examples/icu",
			"examples/asset_source",
		] {
			copy(&source.join(name), &path.join(name))?;
		}

		let backend = crate::matrix::backend(version)?;
		let bsn = matches!(backend.as_str(), "bevy-0-19" | "bevy-0-20");

		// Probe binaries exist only in the disposable consumer.
		fs::create_dir_all(path.join("tests/consumer/src/bin"))?;

		let mut generated = vec![
			"examples/codegen",
			"examples/minimal",
			"examples/live_reload",
			"examples/icu",
			"examples/asset_source",
			"tests/consumer",
		];

		if bsn {
			copy(&source.join("examples/bsn"), &path.join("examples/bsn"))?;
			copy(
				&source.join("examples/bindings"),
				&path.join("examples/bindings"),
			)?;
			generated.extend(["examples/bsn", "examples/bindings"]);
		}

		// Keep the smallest example free of backend-forwarding features: forwarding
		// a feature to the same dependency name would also enable it on the host.
		for consumer in generated {
			let example_manifest = path.join(consumer).join("Cargo.toml");
			let original = fs::read_to_string(&example_manifest)?;
			let watch = matches!(consumer, "examples/live_reload" | "tests/consumer");
			let dependency = if watch {
				r#"path = "../..", features = ["watch"] }"#
			} else {
				r#"path = "../.." }"#
			};

			if original.matches(dependency).count() != 1 {
				return Err(format!("{consumer} runtime dependency changed").into());
			}

			let extra = if watch { ", \"watch\"" } else { "" };
			let selected = format!(
				r#"path = "../..", default-features = false, features = ["{backend}"{extra}] }}"#
			);
			fs::write(example_manifest, original.replace(dependency, &selected))?;
		}

		// The typed_resources example must still demonstrate English → Spanish
		// when the watcher starts in Spanish.
		let config = path.join("examples/live_reload/assets/localizations/localization.toml");
		let settings = fs::read_to_string(&config)?;
		fs::write(config, format!("default-language = \"es\"\n{settings}"))?;

		if matches!(backend.as_str(), "bevy-0-16" | "bevy-0-17") {
			adapt_asset_source(&path, &backend)?;

			// Native registration starts at 0.18, independently of scene support.
			for (file, native, legacy) in [
				(
					"examples/live_reload/src/bin/typed_resources.rs",
					".add_systems(Startup, show_hud)",
					".add_localized_startup_systems(show_hud)",
				),
				// Startup releases its full scope. The label only keeps a checked
				// view alive, so the recurring Res<Hud> reader needs its own demand.
				(
					"examples/live_reload/src/bin/typed_resources.rs",
					".add_systems(Last, switch_language.run_if(resource_exists::<Hud>))",
					".add_localized_systems(Last, switch_language)",
				),
				(
					"examples/minimal/src/main.rs",
					".add_systems(Startup, show_title)",
					".add_localized_startup_systems(show_title)",
				),
				(
					"examples/asset_source/src/main.rs",
					".add_systems(Startup, show_title)",
					".add_localized_startup_systems(show_title)",
				),
				(
					"examples/codegen/tests/bytes.rs",
					".add_systems(Update, move |",
					".add_localized_systems(Update, move |",
				),
				(
					"tests/consumer/catalog/macros.rs",
					".add_systems(Update, move |",
					".add_localized_systems(Update, move |",
				),
			] {
				adapt_legacy_registration(&path.join(file), native, legacy)?;
			}
		}

		if backend == "bevy-0-16" {
			let external = path.join("tests/consumer/catalog/external.rs");
			let source = fs::read_to_string(&external)?;
			fs::write(external, source.replace(".write_message(", ".send_event("))?;

			for file in EXIT_WRITER_FILES {
				let file = path.join(file);
				let source = fs::read_to_string(&file)?;
				fs::write(
					file,
					source.replace("MessageWriter<AppExit>", "EventWriter<AppExit>"),
				)?;
			}
		}

		if bsn {
			for example in ["bsn", "bindings"] {
				let manifest = path.join(format!("examples/{example}/Cargo.toml"));
				let original = fs::read_to_string(&manifest)?;
				let scene_dependency = "bevy = { version = \"0.20.0\"";

				if !original.contains(scene_dependency) {
					return Err("Example's Bevy dependency changed".into());
				}

				fs::write(
					manifest,
					original.replace(
						scene_dependency,
						&format!("bevy = {{ version = \"{version}\""),
					),
				)?;
			}

			if backend == "bevy-0-19" {
				let buttons = path.join("examples/bsn/src/buttons.rs");
				fs::write(
					&buttons,
					fs::read_to_string(&buttons)?
						.replace("buttons/native/bevy_0_20.rs", "buttons/native/bevy_0_19.rs"),
				)?;
				let tests = path.join("examples/bsn/src/tests.rs");
				fs::write(
					&tests,
					fs::read_to_string(&tests)?
						.replace("native/bevy_0_20.rs", "native/bevy_0_19.rs"),
				)?;
			}
		}

		let bsn_member = if bsn {
			", \"examples/bsn\", \"examples/bindings\""
		} else {
			""
		};

		let manifest = path.join("Cargo.toml");
		let generator = serde_json::to_string(&options.generator.to_string_lossy())?;
		let contents = fs::read_to_string(&manifest)?;

		let shared = if options.regional {
			crate::regional::prepare(&path, &backend)?;
			", \"client\""
		} else {
			""
		};

		fs::write(
			&manifest,
			format!(
				"{contents}\n[workspace]\nmembers = [\"tests/consumer\", \"examples/live_reload\", \"examples/minimal\", \"examples/codegen\", \"examples/fluent_typed\", \"examples/icu\", \"examples/asset_source\", \"version-pins\"{bsn_member}{shared}]\nresolver = \"3\"\n[patch.\"https://github.com/SDA-31/fluent_typed_codegen.git\"]\nfluent_typed_codegen = {{ path = {generator} }}\n[profile.dev]\ndebug = 0\n"
			),
		)?;
		fs::create_dir(path.join("version-pins"))?;
		fs::write(
			path.join("version-pins/lib.rs"),
			"// Resolution constraints only.\n",
		)?;
		Ok(Self { path, options })
	}

	pub(crate) fn pin(&self, names: &[String], version: &str) -> Result<()> {
		let mut manifest = String::from(
			"[package]\nname = \"bevy-version-pins\"\nversion = \"0.0.0\"\nedition = \"2024\"\n[lib]\npath = \"lib.rs\"\n[dependencies]\n",
		);

		for name in names {
			let version = crate::matrix::package_version(name, version);
			manifest.push_str(&format!(
				"{name} = {{ version = \"={version}\", default-features = false }}\n"
			));
		}

		fs::write(self.path.join("version-pins/Cargo.toml"), manifest)?;
		Ok(())
	}

	pub(crate) fn cargo(&self, arguments: &[&str], capture: bool) -> Result<Output> {
		println!("+ cargo {}", arguments.join(" "));
		let mut command = Command::new("cargo");
		command.current_dir(&self.path);

		if self.options.offline {
			command.arg("--offline");
		}

		command.args(arguments);

		if let Some(target) = &self.options.target {
			command.env("CARGO_TARGET_DIR", target);
		}

		if !capture {
			command
				.stdout(std::process::Stdio::inherit())
				.stderr(std::process::Stdio::inherit());
		}

		Ok(command.output()?)
	}

	pub(crate) fn success(&self, arguments: &[&str]) -> Result<()> {
		let result = self.cargo(arguments, false)?;

		if !result.status.success() {
			return Err(format!("cargo {} failed: {}", arguments.join(" "), result.status).into());
		}

		Ok(())
	}
}

fn adapt_asset_source(root: &Path, backend: &str) -> Result<()> {
	let example = root.join("examples/asset_source");

	for name in [
		"src/main.rs",
		"tests/support/application.rs",
		"tests/loading.rs",
	] {
		let path = example.join(name);
		let mut source = fs::read_to_string(&path)?.replace(
			"AssetSourceBuilder::new(",
			"AssetSourceBuilder::default().with_reader(",
		);

		if backend == "bevy-0-16" {
			source = source
				.replace("MessageWriter<", "EventWriter<")
				.replace(".write_message(", ".send_event(");
		}

		fs::write(path, source)?;
	}

	Ok(())
}

fn adapt_legacy_registration(path: &Path, native: &str, legacy: &str) -> Result<()> {
	let source = fs::read_to_string(path)?;

	if source.matches(native).count() != 1 {
		return Err(format!("native registration changed in {}", path.display()).into());
	}

	let runtime = if source.contains("localization_runtime::") {
		"localization_runtime"
	} else {
		"bevy_fluent_typed"
	};
	let mut source = source.replace(native, legacy);
	// A file can contain both one-shot and recurring consumers.
	let import = format!("use {runtime}::LocalizationAppExt as _;");

	if !source.contains(&import) {
		source.push_str(&format!("\n{import}\n"));
	}

	fs::write(path, source)?;
	Ok(())
}

fn copy(source: &Path, destination: &Path) -> Result<()> {
	let metadata = source.symlink_metadata()?;

	if metadata.file_type().is_symlink() {
		return Err(format!("refusing to follow fixture symlink: {}", source.display()).into());
	}

	if !metadata.is_dir() {
		fs::copy(source, destination)?;
		return Ok(());
	}

	fs::create_dir_all(destination)?;

	for entry in fs::read_dir(source)? {
		let entry = entry?;

		if matches!(
			entry.file_name().to_str(),
			Some("target" | "Cargo.lock" | ".git")
		) {
			continue;
		}

		copy(&entry.path(), &destination.join(entry.file_name()))?;
	}

	Ok(())
}

#[cfg(test)]
mod tests {
	use super::{EXIT_WRITER_FILES, Fixture};
	use crate::Options;
	use std::{fs, path::PathBuf};

	#[test]
	fn current_repository_prepares_fixtures_for_every_backend() {
		let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../..")
			.canonicalize()
			.unwrap();
		// Fixture setup only serializes this path; this check invokes no Cargo build.
		let generator = tempfile::tempdir().unwrap();
		let options = Options {
			generator: generator.path().to_path_buf(),
			target: None,
			offline: true,
			regional: true,
			versions: Vec::new(),
		};

		for version in ["0.16.1", "0.17.0", "0.18.0", "0.19.0", "0.20.0"] {
			let fixture = Fixture::new(&source, &options, version)
				.unwrap_or_else(|error| panic!("cannot prepare Bevy {version}: {error}"));
			let native = !matches!(version, "0.16.1" | "0.17.0");
			let manifest = fs::read_to_string(fixture.path.join("Cargo.toml")).unwrap();
			assert!(manifest.starts_with(&fs::read_to_string(source.join("Cargo.toml")).unwrap()));
			assert!(
				fixture
					.path
					.join("examples/asset_source/tests/support/regional.rs")
					.is_file()
			);
			let catalog = fixture
				.path
				.join("examples/asset_source/assets/localizations");

			for locale in ["en", "es", "ru", "ru-KZ"] {
				assert!(catalog.join(locale).join("menu.ftl").is_file());
			}

			let codegen = fixture
				.path
				.join("examples/codegen")
				.join(crate::incremental::CATALOG_DIR);

			for locale in ["en", "es", "ru"] {
				assert!(codegen.join(locale).join("ui/greeting.ftl").is_file());
			}

			assert!(fixture.path.join("tests/consumer/src/bin").is_dir());
			let external =
				fs::read_to_string(fixture.path.join("tests/consumer/catalog/external.rs"))
					.unwrap();
			assert_eq!(external.contains(".send_event("), version == "0.16.1");
			assert_eq!(external.contains(".write_message("), version != "0.16.1");
			assert!(
				fixture
					.path
					.join("tests/consumer/catalog/macros.rs")
					.is_file()
			);
			let minimal =
				fs::read_to_string(fixture.path.join("examples/minimal/src/main.rs")).unwrap();
			assert_eq!(
				minimal.contains(".add_systems(Startup, show_title)"),
				native
			);

			for file in EXIT_WRITER_FILES {
				let source = fs::read_to_string(fixture.path.join(file)).unwrap();
				let (expected, obsolete) = if version == "0.16.1" {
					("EventWriter<AppExit>", "MessageWriter<AppExit>")
				} else {
					("MessageWriter<AppExit>", "EventWriter<AppExit>")
				};
				assert!(source.contains(expected), "missing {expected} in {file}");
				assert!(!source.contains(obsolete), "found {obsolete} in {file}");
			}

			let config = fixture
				.path
				.join("examples/live_reload/assets/localizations/localization.toml");
			assert!(
				fs::read_to_string(config)
					.unwrap()
					.contains("default-language = \"es\"")
			);
			let registration = fs::read_to_string(
				fixture
					.path
					.join("examples/live_reload/src/bin/typed_resources.rs"),
			)
			.unwrap();
			assert_eq!(
				registration.contains(".add_systems(Startup, show_hud)"),
				native
			);
			assert_eq!(
				registration.contains(".add_localized_systems(Last, switch_language)"),
				!native
			);
			assert_eq!(
				registration
					.matches("use bevy_fluent_typed::LocalizationAppExt as _;")
					.count(),
				usize::from(!native)
			);
			assert_eq!(
				fixture.path.join("examples/bsn").is_dir(),
				matches!(version, "0.19.0" | "0.20.0")
			);

			let assets =
				fs::read_to_string(fixture.path.join("examples/asset_source/src/main.rs")).unwrap();
			assert_eq!(assets.contains("AssetSourceBuilder::new("), native);
			assert_eq!(assets.contains("EventWriter<AppExit>"), version == "0.16.1");
			fs::remove_dir_all(&fixture.path).unwrap();
		}
	}
}
