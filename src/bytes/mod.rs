mod loader;
mod source;

pub(crate) use loader::{Attempt, ByteLoader};
pub use loader::{LoaderFailure, LoaderRegistrationError, ModuleLoaderFn, partial};
pub(crate) use source::{ByteSource, reconcile};

#[cfg(test)]
#[path = "tests/source.rs"]
mod source_tests;
