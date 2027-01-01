use std::{env, path::PathBuf};

fn main() -> Result<(), localization_runtime::BuildError> {
	localization_runtime::try_build()?;

	let package = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
	let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("external");
	let settings = localization_runtime::Settings {
		manifest: "external/localization.toml".into(),
	};

	localization_runtime::generate(&package, &output, &settings)
}
