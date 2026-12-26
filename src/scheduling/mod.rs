//! Native system discovery and startup lifecycle coordination.
mod access;
mod configuration;
mod lifecycle;
mod plugin;
mod readiness;
mod startup;
mod system;

pub use configuration::StartupStrategy;
pub use plugin::LocalizationStartupPlugin;
pub(crate) use readiness::CatalogReadiness;

#[cfg(test)]
#[path = "tests/resources.rs"]
mod resources_tests;

#[cfg(all(test, feature = "manifest"))]
#[path = "tests/scheduling.rs"]
mod scheduling_tests;

#[cfg(test)]
#[path = "tests/startup.rs"]
mod startup_tests;

#[cfg(all(test, feature = "manifest"))]
#[path = "tests/waiting.rs"]
mod waiting_tests;
