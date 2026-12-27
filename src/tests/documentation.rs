//! Public recipes must keep runtime and build dependency versions aligned.
#[test]
fn registry_setup_uses_matching_versions_without_source_overrides() {
	for (name, source) in [
		("README", include_str!("../../README.md")),
		("Rustdoc", include_str!("../../docs/quickstart.md")),
	] {
		let (_, setup) = source.split_once("```toml").expect("Cargo.toml example");
		let (setup, _) = setup.split_once("```").expect("end of Cargo.toml example");
		let setup = setup.replace("\r\n", "\n");

		for section in ["dependencies", "build-dependencies"] {
			let table = format!("[{section}.bevy_fluent_typed]\n");
			let inline = format!("[{section}]\n");
			let dependency = if let Some((_, body)) = setup.split_once(&table) {
				body.split("\n[").next().unwrap()
			} else {
				setup
					.split_once(&inline)
					.and_then(|(_, body)| body.split("\n[").next())
					.and_then(|body| {
						body.lines()
							.find(|line| line.starts_with("bevy_fluent_typed ="))
					})
					.unwrap_or_else(|| panic!("{name} missing {section}"))
			};

			assert!(
				dependency.contains(concat!("version = \"", env!("CARGO_PKG_VERSION"), "\"")),
				"{name} {section}: {dependency}"
			);
			assert!(!dependency.contains("path ="), "{name}: {dependency}");
			assert!(!dependency.contains("git ="), "{name}: {dependency}");
		}

		assert!(!source.contains("[patch.crates-io]"), "{name}");
		assert!(source.contains("migrations/README.md"), "{name}");
	}
}
