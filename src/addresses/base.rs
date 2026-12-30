//! Only a package path needs mapping into Bevy's default asset source.
use super::validation::{validate_directory, validate_locale, validate_module};
use crate::bevy::{
	asset::{AssetMode, AssetPath, AssetPlugin},
	prelude::App,
};
use crate::{LocalizationManifest, ModuleFailure, ModuleFailureStage, PathOrigin};
use std::path::{Component, Path, PathBuf};

pub(crate) enum AssetBase {
	Explicit,
	Package(PathBuf),
	Invalid(String),
}

impl AssetBase {
	pub(crate) fn resolve(app: &App, manifest: &LocalizationManifest) -> Self {
		if manifest.path_origin() != Some(PathOrigin::Package) {
			return Self::Explicit;
		}

		let Some(plugin) = app.get_added_plugins::<AssetPlugin>().into_iter().next() else {
			return Self::Invalid("Install AssetPlugin before using a package manifest".into());
		};

		if !matches!(plugin.mode, AssetMode::Unprocessed) {
			return Self::Invalid(
				"Use an explicit LocalizationManifest for processed assets".into(),
			);
		}

		let directory = &manifest.config().translations_directory;

		if let Err(error) = validate_directory(directory) {
			return Self::Invalid(error.to_string());
		}

		let path = manifest
			.file_path()
			.expect("package manifests have a file path");
		let folder = path.parent().unwrap_or(Path::new("")).join(directory);
		let root = Path::new(&plugin.file_path);

		match relative_folder(&folder, root) {
			Some(base) => Self::Package(base),
			None => Self::Invalid(format!(
				"Translation directory '{}' is outside Bevy asset root '{}'. Set AssetPlugin.file_path or supply an explicit LocalizationManifest.",
				folder.display(),
				root.display()
			)),
		}
	}

	pub(crate) fn address(
		&self,
		manifest: &LocalizationManifest,
		locale: &str,
		module: &str,
	) -> Result<AssetPath<'static>, ModuleFailure> {
		validate_locale(locale).map_err(invalid)?;
		validate_module(module).map_err(invalid)?;

		match self {
			Self::Package(base) => Ok(AssetPath::from(base.join(locale).join(module))),
			Self::Invalid(reason) => Err(invalid(reason.clone())),
			Self::Explicit => explicit_address(manifest, locale, module),
		}
	}
}

fn relative_folder(folder: &Path, root: &Path) -> Option<PathBuf> {
	// Compare components without requiring the original TOML or source tree to exist.
	#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
	let absolute = root
		.is_absolute()
		.then(|| crate::bevy::asset::io::file::FileAssetReader::get_base_path().join(folder));
	#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
	let folder = absolute.as_deref().unwrap_or(folder);

	let folder = folder.strip_prefix(".").unwrap_or(folder);
	let root = root.strip_prefix(".").unwrap_or(root);
	let relative = folder.strip_prefix(root).ok()?;

	// A shared prefix such as ../shared is fine. Never send a parent to AssetServer.
	relative
		.components()
		.all(|part| matches!(part, Component::Normal(_)))
		.then(|| relative.to_owned())
}

fn invalid(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> ModuleFailure {
	ModuleFailure::new(ModuleFailureStage::Address, error)
}

fn explicit_address(
	manifest: &LocalizationManifest,
	locale: &str,
	module: &str,
) -> Result<AssetPath<'static>, ModuleFailure> {
	validate_directory(&manifest.config().translations_directory).map_err(invalid)?;
	let origin = manifest
		.file_path()
		.and_then(Path::to_str)
		.ok_or_else(|| invalid("file source requires a UTF-8 manifest origin"))?;
	let origin = AssetPath::try_parse(origin).map_err(invalid)?;

	if origin.label().is_some() {
		return Err(invalid("manifest origin cannot contain an asset label"));
	}

	let path = origin
		.path()
		.parent()
		.unwrap_or_else(|| Path::new(""))
		.join(&manifest.config().translations_directory)
		.join(locale)
		.join(module);
	Ok(AssetPath::from(path).with_source(origin.source().clone_owned()))
}

#[cfg(test)]
#[path = "tests/base.rs"]
mod tests;
