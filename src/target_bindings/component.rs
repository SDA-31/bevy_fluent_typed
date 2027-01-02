#[cfg(not(any(feature = "bevy-0-19", feature = "bevy-0-20")))]
use crate::bevy::ecs::query::QueryData as TargetData;
#[cfg(any(feature = "bevy-0-19", feature = "bevy-0-20"))]
use crate::bevy::ecs::query::SingleEntityQueryData as TargetData;
use crate::bevy::{
	ecs as bevy_ecs,
	ecs::query::ArchetypeFilter,
	prelude::{Component, EntityWorldMut},
};
use crate::{FluentScope, LocalizationUpdate, Msg};
use std::{fmt, marker::PhantomData};

/// Choose when a target receives its translated value in PostUpdate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetUpdatePhase {
	/// Before UI/text layout.
	BeforeLayout,
	/// After the text refresh and UI post-layout on every backend.
	/// On Bevy 0.19/0.20 this also precedes accessibility export.
	AfterLayout,
}

/// Whether an adapter finished through its query or needs exclusive entity access.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateResult {
	/// Updated, already correct, or intentionally waiting for application data.
	Done,
	/// Run `apply` after the query borrows end, without forcing a message read.
	Deferred,
}

/// Apply translated text through one native Bevy query and optional structural work.
///
/// Implement on a local component; [`Default`] is not required. Built-in and
/// application adapters use this same contract. Non-component field markers are
/// not supported.
///
/// `Data` and `Filter` describe components on the binding's entity; the engine
/// adds `Entity`, `Localized<Self, _>` and private tracking metadata. Do not request
/// the binding itself or whole-entity mutable access in `Data`.
///
/// A minimal manual adapter declares Data/Filter and implements `apply`. The
/// default `update` requests that sequential callback without forcing a message
/// read. Override `update` for disjoint query writes; large sets may run on Bevy
/// workers. `needs_update` optionally skips Idle work and informs scheduling.
/// Neither callback may change its binding; `apply` must not despawn the entity.
///
/// Spawn the target and its binding together. When the binding's deferred add
/// callback runs, an absent target causes the binding to be removed with a warning.
/// No target or neighboring component is created, even if it implements Default.
/// After a successful attachment, required query data can wait while an
/// application-owned target is absent. Reinserting it resumes updates.
///
/// Application components implement this trait directly. Only Data/Filter and
/// `apply` are required; override the default hooks for change tracking or direct
/// query writes when needed. Applications own target and neighbor construction.
///
/// Compare before writing to preserve change ticks. Combine context invalidation
/// with `LocalizationUpdate::component_changed` for native change tracking that
/// excludes confirmed own writes. Explicit `bypass_change_detection` writes
/// remain untracked. `CachePolicy::None` formats only when a callback reads text;
/// Rendered retains output until invalidated. Deferred `matches` verification
/// occurs after the whole batch and its hooks, and is available to every adapter.
/// AccessibleLabel uses its normal immutable insertion hooks; the runtime does
/// not independently own, repair or recreate AccessibilityNode.
///
/// A component without Default can be a target:
///
/// ```
/// use bevy_fluent_typed::bevy::{ecs as bevy_ecs, prelude::{Component, EntityWorldMut}};
/// use bevy_fluent_typed::{LocalizationTarget, LocalizationUpdate};
///
/// #[derive(Component)]
/// struct NoDefault(String);
///
/// impl LocalizationTarget for NoDefault {
///     type Data = &'static mut Self;
///     type Filter = ();
///
///     fn apply(entity: &mut EntityWorldMut<'_>, update: &mut LocalizationUpdate<'_>) {
///         let Some(target) = entity.get_mut::<Self>() else {
///             return;
///         };
///
///         update.set_text(target.map_unchanged(|target| &mut target.0));
///     }
/// }
/// ```
///
/// A non-component field marker cannot be a target:
///
/// ```compile_fail,E0277
/// use bevy_fluent_typed::bevy::prelude::EntityWorldMut;
/// use bevy_fluent_typed::{LocalizationTarget, LocalizationUpdate};
///
/// #[derive(Default)]
/// struct FieldMarker;
///
/// impl LocalizationTarget for FieldMarker {
///     type Data = ();
///     type Filter = ();
///
///     fn apply(_: &mut EntityWorldMut<'_>, _: &mut LocalizationUpdate<'_>) {}
/// }
/// ```
pub trait LocalizationTarget: Component {
	/// Components on the binding's entity, using native Bevy query syntax.
	///
	/// Reference lifetimes in this description are `'static`; actual items borrow
	/// the running query. Bevy 0.19/0.20 require `SingleEntityQueryData` so separate
	/// rows remain safe for parallel iteration. Older backends use `QueryData`.
	type Data: TargetData + 'static;

	/// Structural membership: `()`, `With`, `Without`, tuples and nested `Or`.
	///
	/// `Changed`/`Added` are not membership filters: a catalog can change without
	/// changing the target. Inspect ticks in Data instead. While excluded, the
	/// target is left untouched; reentry uses the latest catalog and Msg. Installing
	/// the binding still retains its scope in Lazy, regardless of this filter.
	///
	/// ```compile_fail
	/// use bevy_fluent_typed::bevy::{ecs as bevy_ecs, prelude::{Changed, Component, EntityWorldMut, Text}};
	/// use bevy_fluent_typed::LocalizationTarget;
	///
	/// #[derive(Component, Default)]
	/// struct ChangedOnly;
	/// impl LocalizationTarget for ChangedOnly {
	///     type Data = Option<&'static mut Text>;
	///     type Filter = Changed<Text>;
	///
	///     fn apply(_: &mut EntityWorldMut<'_>, _: &mut bevy_fluent_typed::LocalizationUpdate<'_>) {}
	/// }
	/// ```
	type Filter: ArchetypeFilter + 'static;

	/// Text layout is the default; semantic accessibility labels run after layout.
	const PHASE: TargetUpdatePhase = TargetUpdatePhase::BeforeLayout;

	/// Cheap optional eligibility check for work scheduling and Idle skipping.
	///
	/// The default always runs `update`. This method only inspects query data;
	/// it must have no side effects and may run on a compute worker. Scheduling
	/// and execution can evaluate it more than once in one pass. Returning false
	/// postpones work: catalog/readiness invalidation stays pending until resumed.
	fn needs_update(_data: &TargetItem<'_, '_, Self>, _update: &LocalizationUpdate<'_>) -> bool {
		true
	}

	/// Handle existing query data without structural changes.
	///
	/// Done includes unchanged output and an intentional wait for application data.
	/// Deferred requests `apply` after query borrows end. The default defers; no text
	/// is requested until a callback calls `LocalizationUpdate::text`. This method
	/// may run on Bevy workers; do not rely on thread identity or entity order.
	fn update(
		_data: TargetItem<'_, '_, Self>,
		_update: &mut LocalizationUpdate<'_>,
	) -> UpdateResult {
		UpdateResult::Deferred
	}

	/// Finish an update that [`Self::update`] deferred.
	///
	/// Runs sequentially after the query pass. Read `update.text()` only if needed;
	/// already available neighbor data can be used without invoking Msg. If query
	/// membership changes before this callback runs, its write remains pending.
	fn apply(entity: &mut EntityWorldMut<'_>, update: &mut LocalizationUpdate<'_>);

	/// Confirm a deferred write after the whole batch and its insertion hooks.
	///
	/// Return true only when the relevant outputs equal `text`. A successful
	/// confirmation prevents own writes from looking like application edits on
	/// the next pass. The default does not acknowledge them; it remains correct
	/// but can require an additional message read with output caching disabled.
	fn matches(_data: TargetReadItem<'_, '_, Self>, _text: &str) -> bool {
		false
	}
}

/// One item of an adapter's native query, with the query's actual borrow lifetimes.
///
/// This alias keeps adapter signatures consistent across the supported Bevy
/// versions; Bevy 0.16 has only one lifetime on its native `QueryItem` alias.
#[cfg(feature = "bevy-0-16")]
pub type TargetItem<'w, 's, T> =
	crate::bevy::ecs::query::QueryItem<'w, <T as LocalizationTarget>::Data>;

/// One item of an adapter's native query, with the query's actual borrow lifetimes.
#[cfg(not(feature = "bevy-0-16"))]
pub type TargetItem<'w, 's, T> =
	crate::bevy::ecs::query::QueryItem<'w, 's, <T as LocalizationTarget>::Data>;

/// Read-only view of an adapter's same query, used for deferred confirmation.
#[cfg(feature = "bevy-0-16")]
pub type TargetReadItem<'w, 's, T> = crate::bevy::ecs::query::QueryItem<
	'w,
	<<T as LocalizationTarget>::Data as crate::bevy::ecs::query::QueryData>::ReadOnly,
>;

/// Read-only view of an adapter's same query, used for deferred confirmation.
#[cfg(not(feature = "bevy-0-16"))]
pub type TargetReadItem<'w, 's, T> = crate::bevy::ecs::query::QueryItem<
	'w,
	's,
	<<T as LocalizationTarget>::Data as crate::bevy::ecs::query::QueryData>::ReadOnly,
>;

#[derive(Component)]
#[component(on_add = crate::bindings::added::<Localized<T, S>>, on_remove = crate::bindings::removed::<Localized<T, S>>)]
/// Update a component when its message, language or catalog changes.
///
/// # Bind a title
///
/// Spawn the target and its binding on the same entity. The first type
/// parameter names the component to update. The second selects the catalog.
/// For a `title` message in `presentation/hud.ftl`, reuse a [`Msg`] as
/// shown here or pass a closure directly to [`Self::new`].
///
/// ```ignore
/// use bevy::prelude::*;
/// use bevy_fluent_typed::{Localized, Msg};
/// use texts::presentation::Hud;
///
/// fn spawn_title(mut commands: Commands) {
///     let title = Msg::<Hud>::new(|hud| hud.msg_title());
///     let binding = Localized::<Text, _>::from(title);
///     commands.spawn((Text::default(), binding));
/// }
/// ```
///
/// The binding follows the active language. Use [`Self::with_locale`] to pin
/// one label or [`Self::with_fallback_locale`] to retry a failed translation.
/// [`Self::status`] tells you which language supplied the text.
/// A clone shares the formatter and captured values through `Arc` but updates
/// independently. Replace the message when those values change.
///
/// # Lifetime
///
/// In [`crate::Lazy`], an attached binding retains its scope. Constructing or
/// cloning a detached binding requests nothing. Full and Manual keep their
/// own loading policies. Until the catalog is available, the binding supplies
/// an empty string unless you set [`Self::with_placeholder`]. A pending
/// language switch keeps the active translation.
///
/// The plugin never creates the target. If it is missing when the deferred
/// add hook runs, the plugin warns with the entity, target type and scope,
/// then removes the binding. Removing the target later pauses updates until
/// you reinsert it. Reattaching the binding checks the target again.
///
/// # Refresh
///
/// Give each target one localization writer. Bound text replaces edits, so
/// keep editable drafts separate. By default, a change to the message, catalog
/// or eligibility triggers formatting. With [`crate::CachePolicy::None`], a
/// repair can format again. Custom adapters can request text lazily.
///
/// - Built-in text bindings write only their own component. A `TextSpan`
///   needs a parent text hierarchy supplied by the application.
/// - Implement [`LocalizationTarget`] on a component to update it or neighbors
///   declared in its query. No `Default` implementation or separate registration
///   is required. The application creates those components.
/// - Bevy 0.19 and 0.20 accept these constructors in BSN scenes.
///   `AccessibleLabel` relies on Bevy's hooks for its accessibility node.
/// - For numbers that follow the active language, see [`Msg`].
///   The renderer handles fonts, shaping and bidirectional layout.
pub struct Localized<T: LocalizationTarget, S: FluentScope> {
	pub(crate) message: Msg<S>,
	pub(crate) locale: Option<<S::Catalog as crate::FluentCatalog>::Locale>,
	pub(crate) fallback: Option<Option<<S::Catalog as crate::FluentCatalog>::Locale>>,
	pub(crate) placeholder: String,
	pub(crate) requested: Option<<S::Catalog as crate::FluentCatalog>::Locale>,
	pub(crate) status: super::failure::OwnedStatus<<S::Catalog as crate::FluentCatalog>::Locale>,
	marker: PhantomData<fn() -> T>,
}

impl<T: LocalizationTarget, S: FluentScope> fmt::Debug for Localized<T, S> {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		formatter
			.debug_struct("Localized")
			.field("locale", &self.locale.as_ref().map(AsRef::as_ref))
			.field("message", &self.message)
			.finish()
	}
}

impl<T: LocalizationTarget, S: FluentScope> Localized<T, S> {
	/// Language requested for the latest attempt, even when a fallback supplied the text.
	pub fn requested_locale(&self) -> Option<<S::Catalog as crate::FluentCatalog>::Locale> {
		self.requested
	}

	/// Read the current [`crate::BindingStatus`] without requesting a new translation.
	pub fn status(&self) -> crate::BindingStatus<'_, <S::Catalog as crate::FluentCatalog>::Locale> {
		self.status.status()
	}

	/// Pin this binding to a language accepted by the provider while retaining automatic updates.
	#[must_use = "insert the returned binding to apply this locale"]
	pub fn with_locale(mut self, locale: <S::Catalog as crate::FluentCatalog>::Locale) -> Self {
		assert!(
			<S::Catalog as crate::FluentCatalog>::accepts_locale(locale),
			"locale must belong to the provider"
		);
		self.locale = Some(locale);
		self
	}

	/// Retry the entire formatter once in this language if the first attempt fails.
	#[must_use]
	pub fn with_fallback_locale(
		mut self,
		locale: <S::Catalog as crate::FluentCatalog>::Locale,
	) -> Self {
		assert!(
			<S::Catalog as crate::FluentCatalog>::accepts_locale(locale),
			"locale must belong to the provider"
		);
		self.fallback = Some(Some(locale));
		self
	}

	/// Retry in the provider's startup language.
	#[must_use]
	pub fn with_default_fallback(self) -> Self {
		self.with_fallback_locale(<S::Catalog as crate::FluentCatalog>::default_locale())
	}

	/// Disable any inherited fallback for this label.
	#[must_use]
	pub fn without_fallback_locale(mut self) -> Self {
		self.fallback = Some(None);
		self
	}

	/// Text to show while waiting or after a final failure. Defaults to empty.
	#[must_use]
	pub fn with_placeholder(mut self, text: impl Into<String>) -> Self {
		self.placeholder = text.into();
		self
	}

	/// Capture a formatter without reading or requesting the scope.
	///
	/// The closure receives a [`crate::View`] when the binding needs a refresh.
	/// Use [`Self::with_fallback_locale`] to retry a failed call in another
	/// language or [`Self::with_placeholder`] to choose what to show on failure.
	pub fn new(
		format: impl Fn(&crate::View<'_, S>) -> std::result::Result<String, crate::FormatError>
		+ Send
		+ Sync
		+ 'static,
	) -> Self {
		Self::from(Msg::new(format))
	}
}

impl<T: LocalizationTarget, S: FluentScope> From<Msg<S>> for Localized<T, S> {
	fn from(message: Msg<S>) -> Self {
		Self {
			message,
			locale: None,
			fallback: None,
			placeholder: String::new(),
			status: super::failure::OwnedStatus::Waiting,
			requested: None,
			marker: PhantomData,
		}
	}
}

impl<T: LocalizationTarget, S: FluentScope> Clone for Localized<T, S> {
	fn clone(&self) -> Self {
		Self {
			message: self.message.clone(),
			locale: self.locale,
			fallback: self.fallback,
			placeholder: self.placeholder.clone(),
			status: super::failure::OwnedStatus::Waiting,
			requested: None,
			marker: PhantomData,
		}
	}
}
