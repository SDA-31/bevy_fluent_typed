use fluent_typed::{BuildOptions, FtlOutputOptions, build_from_locales_folder};
use std::{env, process::ExitCode};

fn main() -> ExitCode {
	let out = env::var("OUT_DIR").expect("Cargo sets OUT_DIR");
	let options = BuildOptions::default()
		.with_locales_folder("assets/localizations")
		.with_output_file_path(&format!("{out}/l10n.rs"))
		.with_ftl_output(FtlOutputOptions::multi_file(&out))
		.without_format();

	build_from_locales_folder(options)
}
