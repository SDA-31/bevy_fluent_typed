mod loader;
mod preparation;

pub(crate) use loader::{ModuleAsset, ModuleLoader};
pub(crate) use preparation::{
	AssetAttempt, PreparationAttempts, PreparationGuard, PreparedModuleAsset, PreparedModuleLoader,
};

#[cfg(test)]
#[path = "tests/loader.rs"]
mod loader_tests;
