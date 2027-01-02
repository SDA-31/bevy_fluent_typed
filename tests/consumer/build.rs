use localization_runtime::{CatalogBuildOptions, FtlOutputOptions};
use std::{env, path::PathBuf};

fn main() -> Result<(), localization_runtime::BuildError> {
	let root = PathBuf::from(env::var_os("OUT_DIR").unwrap());
	let bundle = root.join("all.ftl");
	let options = CatalogBuildOptions::default()
		.with_output_directory("catalog")
		.with_ftl_output(FtlOutputOptions::single_file(bundle.to_str().unwrap()));
	localization_runtime::try_build_with_options(options)?;

	let package = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
	let output = root.join("external");
	let settings = localization_runtime::Settings {
		manifest: "external/localization.toml".into(),
	};

	localization_runtime::generate(&package, &output, &settings)
}
