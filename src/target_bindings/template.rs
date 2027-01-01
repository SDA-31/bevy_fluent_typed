use crate::bevy::ecs::{
	error::Result,
	template::{FromTemplate, Template, TemplateContext},
};
use crate::{FluentScope, LocalizationTarget, Localized, Msg};
use std::{error::Error, fmt, marker::PhantomData};

#[doc(hidden)]
pub struct LocalizedTemplate<T: LocalizationTarget, S: FluentScope> {
	message: Option<Msg<S>>,
	locale: Option<<S::Catalog as crate::FluentCatalog>::Locale>,
	pub(crate) fallback: Option<Option<<S::Catalog as crate::FluentCatalog>::Locale>>,
	pub(crate) placeholder: String,
	marker: PhantomData<fn() -> T>,
}

impl<T: LocalizationTarget, S: FluentScope> Default for LocalizedTemplate<T, S> {
	fn default() -> Self {
		Self {
			message: None,
			locale: None,
			fallback: None,
			placeholder: String::new(),
			marker: PhantomData,
		}
	}
}

impl<T: LocalizationTarget, S: FluentScope> LocalizedTemplate<T, S> {
	/// Pin the resulting binding to a language accepted by the provider.
	#[must_use = "use the returned template to apply this locale"]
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

	/// Capture a formatter without reading or requesting the catalog.
	pub fn new(
		format: impl Fn(&crate::View<'_, S>) -> std::result::Result<String, crate::FormatError>
		+ Send
		+ Sync
		+ 'static,
	) -> Self {
		Self::from(Msg::new(format))
	}
}

impl<T: LocalizationTarget, S: FluentScope> From<Msg<S>> for LocalizedTemplate<T, S> {
	fn from(message: Msg<S>) -> Self {
		Self {
			message: Some(message),
			locale: None,
			fallback: None,
			placeholder: String::new(),
			marker: PhantomData,
		}
	}
}

impl<T: LocalizationTarget, S: FluentScope> From<Localized<T, S>> for LocalizedTemplate<T, S> {
	fn from(binding: Localized<T, S>) -> Self {
		Self {
			message: Some(binding.message),
			locale: binding.locale,
			fallback: binding.fallback,
			placeholder: binding.placeholder,
			marker: PhantomData,
		}
	}
}

impl<T: LocalizationTarget, S: FluentScope> Template for LocalizedTemplate<T, S> {
	type Output = Localized<T, S>;

	fn build_template(&self, _: &mut TemplateContext) -> Result<Self::Output> {
		let Some(message) = &self.message else {
			return Err(MissingFormatter.into());
		};

		let mut binding = Localized::from(message.clone());
		binding.locale = self.locale;
		binding.fallback = self.fallback;
		binding.placeholder = self.placeholder.clone();
		Ok(binding)
	}

	fn clone_template(&self) -> Self {
		Self {
			message: self.message.clone(),
			locale: self.locale,
			fallback: self.fallback,
			placeholder: self.placeholder.clone(),
			marker: PhantomData,
		}
	}
}

impl<T: LocalizationTarget, S: FluentScope> FromTemplate for Localized<T, S> {
	type Template = LocalizedTemplate<T, S>;
}

#[derive(Debug)]
struct MissingFormatter;

impl fmt::Display for MissingFormatter {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		formatter.write_str("Localized requires a formatting closure or Msg: use Localized::new(|scope| ...) or Localized::from(message)")
	}
}

impl Error for MissingFormatter {}
