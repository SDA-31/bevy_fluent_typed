mod systems;

pub use systems::{IntoLocalizedSystems, LocalizationAppExt, localized};

pub(crate) use systems::{CatalogReadiness, ParameterTypes};

#[cfg(test)]
#[path = "tests/systems.rs"]
mod systems_tests;
