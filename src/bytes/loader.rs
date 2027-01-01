//! Ordered source selection for one language and logical module path.
use crate::{FluentCatalog, Module, ModuleFailure, ModuleFailureStage};
use std::{any::TypeId, error::Error, fmt, future::Future, pin::Pin, sync::Arc};

/// A configuration error detected before reading from any source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum LoaderRegistrationError {
	/// Asset manifests have their own acquisition and reload protocol.
	Manifest,
	/// The requested scope does not own a leaf parser.
	NoParser {
		/// Rust type of the requested scope.
		scope: &'static str,
	},
}

impl fmt::Display for LoaderRegistrationError {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Self::Manifest => formatter.write_str("fallback loaders require a byte source"),
			Self::NoParser { scope } => write!(formatter, "{scope} has no module parser"),
		}
	}
}

impl Error for LoaderRegistrationError {}

/// One rejected source in registration order, including sources before a success.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoaderFailure {
	/// One-based registration number. Skipped filters retain their numbers.
	pub source: usize,
	/// Shared cause of the read or validation failure.
	pub error: ModuleFailure,
}

impl LoaderFailure {
	/// Whether reading or accepting the source failed.
	pub fn stage(&self) -> ModuleFailureStage {
		self.error.stage()
	}
}

/// Mark one asynchronous source for checked partial acceptance.
/// This leaves the policy of every other registered source unchanged.
/// A handwritten provider with only a complete parser still requires a complete module.
pub fn partial<L, F>(
	load: impl Fn(L, &'static str) -> F,
) -> impl Fn(L, &'static str) -> PartialResponse<F> {
	move |locale, path| PartialResponse(load(locale, path))
}

/// Return type of a loader wrapped with [`partial`].
#[doc(hidden)]
pub struct PartialResponse<F>(F);

/// Callback accepted by the byte-source constructors and fallback builders.
/// Functions and closures returning a future of `Result<Bytes, Error>`
/// implement this automatically. Use [`partial`] to allow partial acceptance.
pub trait ModuleLoaderFn<L>: Fn(L, &'static str) -> Self::Response + Send + Sync + 'static {
	/// The asynchronous response, including the per-source acceptance policy.
	type Response: LoaderResponse;
}

impl<L, F, R> ModuleLoaderFn<L> for F
where
	F: Fn(L, &'static str) -> R + Send + Sync + 'static,
	R: LoaderResponse,
{
	type Response = R;
}

/// Adapter for a regular future or an explicitly partial loader response.
#[doc(hidden)]
pub trait LoaderResponse: Send + 'static {
	const PARTIAL: bool;

	fn read(self) -> impl Future<Output = Result<Vec<u8>, ModuleFailure>> + Send;
}

impl<F, B, E> LoaderResponse for F
where
	F: Future<Output = Result<B, E>> + Send + 'static,
	B: Into<Vec<u8>> + Send + 'static,
	E: Into<Box<dyn Error + Send + Sync>>,
{
	const PARTIAL: bool = false;

	async fn read(self) -> Result<Vec<u8>, ModuleFailure> {
		self.await
			.map(Into::into)
			.map_err(|error| ModuleFailure::new(ModuleFailureStage::Load, error))
	}
}

impl<F: LoaderResponse> LoaderResponse for PartialResponse<F> {
	const PARTIAL: bool = true;

	fn read(self) -> impl Future<Output = Result<Vec<u8>, ModuleFailure>> + Send {
		self.0.read()
	}
}

type LoadFuture = Pin<Box<dyn Future<Output = Result<Vec<u8>, ModuleFailure>> + Send>>;

type Read<C> = dyn Fn(<C as FluentCatalog>::Locale, &'static str) -> LoadFuture + Send + Sync;

#[derive(Clone)]
struct Registration<C: FluentCatalog> {
	filter: Option<TypeId>,
	partial: bool,
	read: Arc<Read<C>>,
}

impl<C: FluentCatalog> Registration<C> {
	fn new<L: ModuleLoaderFn<C::Locale>>(filter: Option<TypeId>, load: L) -> Self {
		Self {
			filter,
			partial: L::Response::PARTIAL,
			read: Arc::new(move |locale, path| Box::pin(load(locale, path).read())),
		}
	}
}

/// An immutable snapshot of the response of one applicable loader.
pub(crate) struct LoaderStep {
	/// Also the one-based number of the source that produced this response.
	pub(crate) cursor: usize,
	pub(crate) partial: bool,
	pub(crate) result: Result<Vec<u8>, ModuleFailure>,
}

/// The result of one pass through the applicable sources.
pub(crate) struct Attempt<T> {
	pub(crate) candidate: Result<T, ModuleFailure>,
	pub(crate) cursor: usize,
	pub(crate) failures: Arc<[LoaderFailure]>,
}

/// Registration is complete before any acquisition starts.
#[derive(Clone)]
pub(crate) struct ByteLoader<C: FluentCatalog>(Arc<Vec<Registration<C>>>);

impl<C: FluentCatalog> ByteLoader<C> {
	pub(crate) fn new(load: impl ModuleLoaderFn<C::Locale>) -> Self {
		Self(Arc::new(vec![Registration::new(None, load)]))
	}

	pub(crate) fn push(&mut self, filter: Option<TypeId>, load: impl ModuleLoaderFn<C::Locale>) {
		Arc::make_mut(&mut self.0).push(Registration::new(filter, load));
	}

	/// The initial cursor is zero. Resume after the last returned registration.
	pub(crate) async fn step(
		&self,
		locale: C::Locale,
		module: &Module<C>,
		cursor: usize,
	) -> Option<LoaderStep> {
		let (index, source) = self
			.0
			.iter()
			.enumerate()
			.skip(cursor)
			.find(|(_, source)| source.filter.is_none_or(|scope| scope == module.scope))?;

		Some(LoaderStep {
			cursor: index + 1,
			partial: source.partial,
			result: (source.read)(locale, module.path).await,
		})
	}

	/// Parse each response before deciding whether another source is needed.
	pub(crate) async fn attempt<T>(
		&self,
		locale: C::Locale,
		module: &Module<C>,
		mut cursor: usize,
		mut failures: Vec<LoaderFailure>,
		accept: impl Fn(bool, Vec<u8>) -> Result<T, ModuleFailure>,
	) -> Attempt<T> {
		while let Some(step) = self.step(locale, module, cursor).await {
			cursor = step.cursor;
			let candidate = step.result.and_then(|bytes| accept(step.partial, bytes));

			match candidate {
				Ok(value) => {
					return Attempt {
						candidate: Ok(value),
						cursor,
						failures: failures.into(),
					};
				}
				Err(error) => failures.push(LoaderFailure {
					source: cursor,
					error,
				}),
			}
		}

		let last = failures.last().expect("the first loader is unfiltered");

		Attempt {
			candidate: Err(last.error.clone()),
			cursor,
			failures: failures.into(),
		}
	}
}
