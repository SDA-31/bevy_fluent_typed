//! Deferred typed messages and catalog reload notifications.
use crate::bevy::ecs as bevy_ecs;
use crate::{FluentCatalog, FluentScope, FormatError, ModuleFailure, View};

type Formatter<C> = dyn Fn(&View<'_, C>) -> Result<String, FormatError> + Send + Sync;
use std::{
	fmt,
	marker::PhantomData,
	ptr,
	sync::{Arc, Weak},
};

/// Store a formatter and its arguments for a catalog scope.
///
/// A [`crate::Localized`] binding can render the same message again after a
/// language switch or reload. Capture owned arguments so the closure can use
/// the current catalog on each call. See the [binding example](crate::Localized)
/// for a title shared with a text entity.
///
/// Creating a message never loads its scope. For manual use, call
/// [`Self::render`] with an available catalog. Automatic bindings can invoke
/// formatters concurrently on Bevy workers in any order.
///
/// # Numbers
///
/// Keep the original value and reusable formatters in the closure. Choose
/// a formatter for the catalog's current language before passing a string
/// to Fluent. Capturing a formatted number would preserve the previous
/// language's digits on a switch.
///
/// The [ICU4X example](https://github.com/SDA-31/bevy_fluent_typed/tree/main/examples/icu)
/// shares formatters through a Bevy resource and `Arc`. Other formatters and
/// [numeric arguments](https://github.com/SDA-31/fluent_typed_codegen/blob/3ee2e7aad1109a8267ad1656cf8c4aa961382f5a/docs/formatting.md#choose-a-selector)
/// also work. Changing an external resource does not invalidate a captured
/// value. Replace the binding when the value or formatting options change.
pub struct Msg<C: FluentScope>(Arc<Formatter<C>>);

/// Deprecated name for [`Msg`]; constructors and binding conversions are unchanged.
#[deprecated(note = "use `Msg` instead")]
pub type Message<C> = Msg<C>;

/// Weak formatter identity used to invalidate bindings without retaining captures.
/// Its control block prevents allocation-address reuse until the identity retires.
pub(crate) struct MsgIdentity<C: FluentScope>(Weak<Formatter<C>>);

impl<C: FluentScope> MsgIdentity<C> {
	pub(crate) fn matches(&self, message: &Msg<C>) -> bool {
		// Keep the allocation's identity alive without retaining captured values.
		// The weak control block prevents address reuse until this identity retires.
		ptr::addr_eq(self.0.as_ptr(), Arc::as_ptr(&message.0))
	}
}

impl<C: FluentScope> Clone for Msg<C> {
	fn clone(&self) -> Self {
		Self(Arc::clone(&self.0))
	}
}

impl<C: FluentScope> Msg<C> {
	/// Store a thread-safe formatting closure; cloning shares the closure via `Arc`.
	pub fn new(
		format: impl Fn(&View<'_, C>) -> Result<String, FormatError> + Send + Sync + 'static,
	) -> Self {
		Self(Arc::new(format))
	}

	#[cfg(test)]
	pub(crate) fn same_formatter(&self, other: &Self) -> bool {
		Arc::ptr_eq(&self.0, &other.0)
	}

	pub(crate) fn identity(&self) -> MsgIdentity<C> {
		MsgIdentity(Arc::downgrade(&self.0))
	}

	/// Store fixed text returned unchanged for every locale and catalog snapshot.
	pub fn literal(value: &'static str) -> Self {
		Self::new(move |_| Ok(value.into()))
	}

	/// Invoke the stored formatter with this catalog; results are not cached.
	///
	/// # Errors
	/// Returns the closure's error unchanged. Binding fallbacks apply only
	/// when this message is attached to a target.
	pub fn render(&self, catalog: &C) -> Result<String, FormatError> {
		(self.0)(&View::new(catalog))
	}

	/// Render once against a borrowed full or limited version.
	///
	/// # Errors
	/// Returns the closure's error without retrying.
	pub fn render_view(&self, view: &View<'_, C>) -> Result<String, FormatError> {
		(self.0)(view)
	}
}

impl<C: FluentScope> fmt::Debug for Msg<C> {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		formatter.write_str("Msg(<typed formatter>)")
	}
}

/// Which readers received the result of one acquisition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateTarget {
	/// A complete catalog resource.
	Module,
	/// A checked binding.
	View,
	/// The same response served both sides.
	Both,
}

/// The host application decides how to present successful/rejected acquisitions.
/// Successful target leaves report `Loaded` when their locale is committed.
/// Failures during automatic switching report `Rejected`. Before a manual
/// commit, inspect failures through `Localization::preparation_status`.
#[cfg_attr(feature = "bevy-0-16", derive(crate::bevy::prelude::Event))]
#[cfg_attr(not(feature = "bevy-0-16"), derive(crate::bevy::prelude::Message))]
#[non_exhaustive]
pub enum CatalogUpdate<C: FluentCatalog> {
	/// One requested module of the reported locale passed loading and validation.
	/// Every successful reload publishes a fresh candidate; idle frames keep identity.
	Loaded {
		/// Language whose candidate was accepted, including unchanged loads.
		locale: C::Locale,
		/// Logical module whose checked candidate was published.
		path: String,
		/// Readers that received this result.
		target: UpdateTarget,
		/// Ordered failures that preceded this outcome, including a final rejection.
		failures: Arc<[crate::LoaderFailure]>,
	},
	/// A load failed. Same-language reloads retain the last good leaf; failed
	/// target preparation keeps the active locale's resources usable.
	Rejected {
		/// Affected active or prepared target language; optional for provider diagnostics.
		locale: Option<C::Locale>,
		/// Logical module path; source errors may also contain the concrete asset address.
		path: String,
		/// Readers that received this result.
		target: UpdateTarget,
		/// Ordered failures that preceded this outcome, including a final rejection.
		failures: Arc<[crate::LoaderFailure]>,
		/// The failed attempt shared with [`crate::ModuleStatus::Failed`].
		error: ModuleFailure,
	},
}

impl<C: FluentCatalog> CatalogUpdate<C> {
	/// Whether this changed the selected side of the given leaf or a child of the group.
	pub fn affects<S: crate::Observation<C>>(&self) -> bool {
		let (path, target) = match self {
			Self::Loaded { path, target, .. } | Self::Rejected { path, target, .. } => {
				(path, target)
			}
		};

		(*target == UpdateTarget::Both || (*target == UpdateTarget::View) == S::VIEW)
			&& S::paths().contains(&path.as_str())
	}
}

impl<C: FluentCatalog> fmt::Debug for CatalogUpdate<C> {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Self::Loaded { locale, path, .. } => formatter
				.debug_struct("Loaded")
				.field("locale", &locale.as_ref())
				.field("path", path)
				.finish(),
			Self::Rejected {
				locale,
				path,
				error,
				..
			} => formatter
				.debug_struct("Rejected")
				.field("locale", &locale.as_ref().map(AsRef::as_ref))
				.field("path", path)
				.field("error", error)
				.finish(),
		}
	}
}

/// Bevy system parameter for reading this provider's reload notifications.
///
/// An alias for `EventReader<CatalogUpdate<C>>` on Bevy 0.16 and
/// `MessageReader<CatalogUpdate<C>>` on newer backends. Iterate with `.read()`;
/// the underlying engine type remains usable directly.
pub type CatalogUpdateReader<'w, 's, C> =
	crate::compatibility::MessageReader<'w, 's, CatalogUpdate<C>>;

/// Retry all currently requested modules without exposing asset handles.
/// Also retries requested target leaves during locale preparation.
///
/// Per-module requests wait for the current localization-owned load, then coalesce
/// into one fresh read. Works without watching, including recovery
/// after a module was absent during the initial load.
/// Custom asset sources can send this after installing a compatible translation
/// pack. Finish the installation first and keep one coherent source revision
/// available until loading completes; this request does not snapshot an archive.
/// Automatic watching of an archive requires support from its asset source.
/// Watcher/direct AssetServer reloads bypass this queue. Bevy exposes no request
/// generation before opening its reader or in `AssetLoadFailedEvent` (including
/// `read_to_end` failures), so overlapping external reloads cannot be guaranteed
/// to publish in original request order.
#[cfg_attr(feature = "bevy-0-16", derive(crate::bevy::prelude::Event))]
#[cfg_attr(not(feature = "bevy-0-16"), derive(crate::bevy::prelude::Message))]
pub struct ReloadCatalogs<C: FluentCatalog>(PhantomData<fn() -> C>);

impl<C: FluentCatalog> Default for ReloadCatalogs<C> {
	fn default() -> Self {
		Self(PhantomData)
	}
}
