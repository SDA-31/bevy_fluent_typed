mod localization;

pub use localization::{LocalizationAccessibilitySet, LocalizationPlugin, LocalizationSystems};

#[cfg(test)]
#[path = "tests/lazy.rs"]
mod lazy_tests;
