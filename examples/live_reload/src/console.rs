//! Read the label in Last, after Bevy has refreshed it in PostUpdate.
use crate::texts::Translations;
use bevy_fluent_typed::bevy::prelude::*;
use bevy_fluent_typed::{CatalogUpdate, CatalogUpdateReader, FluentCatalog, Localization};
use std::time::Duration;

pub(super) fn print_changes(label: Single<&Text, Changed<Text>>, mut previous: Local<String>) {
	if label.0 != *previous {
		println!("{}", label.0);
		previous.clone_from(&label.0);
	}
}

pub(super) fn next_language(
	label: Single<&Text>,
	mut language: ResMut<Localization<Translations>>,
	mut exit: MessageWriter<AppExit>,
) {
	// The previous label remains visible while the next file loads.
	if language.prepared_locale().is_some() {
		return;
	}

	let locale = language.locale();
	println!("{locale}: {}", label.0);

	if let Some(pair) = Translations::locales()
		.windows(2)
		.find(|pair| pair[0] == locale)
	{
		language.set_locale(pair[1]);
	} else {
		exit.write(AppExit::Success);
	}
}

// Keep watching after a rejected edit so the next save can fix it.
pub(super) fn report_edits(mut updates: CatalogUpdateReader<Translations>) {
	for update in updates.read() {
		if let CatalogUpdate::Rejected { path, error, .. } = update {
			eprintln!("{path}: {error}");
		}
	}
}

pub(super) fn report_failure(
	mut updates: CatalogUpdateReader<Translations>,
	time: Res<Time<Real>>,
	mut exit: MessageWriter<AppExit>,
) {
	for update in updates.read() {
		if let CatalogUpdate::Rejected { path, error, .. } = update {
			eprintln!("{path}: {error}");
			exit.write(AppExit::error());
			return;
		}
	}

	if time.elapsed() >= Duration::from_secs(10) {
		eprintln!("Timed out waiting for translations");
		exit.write(AppExit::error());
	}
}
