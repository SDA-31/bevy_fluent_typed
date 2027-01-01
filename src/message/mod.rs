mod deferred;
mod view;

pub use view::View;

pub use deferred::{CatalogUpdate, CatalogUpdateReader, Msg, ReloadCatalogs, UpdateTarget};

pub(crate) use deferred::MsgIdentity;

#[allow(
	deprecated,
	reason = "Preserve the compatibility alias in its module facade"
)]
pub use deferred::Message;

#[cfg(test)]
#[path = "tests/msg.rs"]
mod msg_tests;
