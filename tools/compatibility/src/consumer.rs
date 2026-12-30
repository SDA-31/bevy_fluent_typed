//! Compile applications outside the crate to exercise consumer-only diagnostics.
use crate::{Result, fixture::Fixture};
use std::fs;

const PRELUDE: &str = r#"#![deny(unused_must_use)]
use localization_runtime::{bevy::{ecs as bevy_ecs, prelude::*}, *};
localization_runtime::translations!(mod texts);
use texts::{Translations, presentation::Hud};
"#;

const HANDLERS: &str = r#"
fn observe(_: Option<PassiveCatalog<Hud>>) {}

fn update(event: &CatalogUpdate<Translations>) {
    if let CatalogUpdate::Rejected { error, .. } = event {
        eprintln!("{error}");
    }
    match event {
        CatalogUpdate::Loaded { .. } => {}
        CatalogUpdate::Rejected { .. } => {}
        _ => {}
    }
}

fn phase(status: PreparationStatus) {
    match status {
        PreparationStatus::Idle | PreparationStatus::Preparing | PreparationStatus::Ready
        | PreparationStatus::CommitPending | PreparationStatus::Failed(_) => {}
        _ => {}
    }
}

fn main() {
    App::new().add_systems(Update, observe);
}
"#;

pub(crate) fn check(fixture: &Fixture<'_>, scenes: bool) -> Result<()> {
	let mut modifiers = vec![
		"Localized::<Text, Hud>::new(|_| String::new()).with_locale(texts::Locale::Es)",
		"LocalizationPlugin::<Translations>::new(texts::manifest()).with_cache_policy(CachePolicy::None)",
		"ScopeRegistration::<Translations>::new::<Hud>().with_parent::<texts::Presentation>()",
	];

	if scenes {
		modifiers.push(
			"<Localized<Text, Hud> as bevy_ecs::template::FromTemplate>::Template::default().with_locale(texts::Locale::Es)",
		);
	}

	let used = modifiers
		.iter()
		.map(|expr| format!("let _configured = {expr};\n"))
		.collect::<String>();
	let valid = format!("{HANDLERS}\nfn configured() {{ {used} }}");
	probe(fixture, &valid, None)?;
	probe(
		fixture,
		r#"fn main() { let _ = LocalizationManifest::parse("", "localization.toml"); }"#,
		Some(("E0599", 1)),
	)?;
	let removed = fixture.cargo(
		&[
			"check",
			"--locked",
			"-p",
			"bevy_fluent_typed",
			"--no-default-features",
			"--features",
			"codegen",
		],
		true,
	)?;
	if removed.status.success()
		|| !["does not", "feature", "codegen"]
			.iter()
			.all(|part| String::from_utf8_lossy(&removed.stderr).contains(part))
	{
		return Err(format!(
			"unexpected result for removed codegen feature: {}",
			String::from_utf8_lossy(&removed.stderr)
		)
		.into());
	}
	probe(
		fixture,
		&HANDLERS.replace("_ => {}", ""),
		Some(("E0004", 2)),
	)?;
	probe(
		fixture,
		"#[derive(Resource)] struct Settings; fn bad(_: Option<PassiveCatalog<Settings>>) {} fn main() {}",
		Some(("E0277", 1)),
	)?;
	let ignored = format!("fn main() {{ {}; }}", modifiers.join(";\n"));
	probe(
		fixture,
		&ignored,
		Some(("unused_must_use", modifiers.len())),
	)
}

fn probe(fixture: &Fixture<'_>, source: &str, expected: Option<(&str, usize)>) -> Result<()> {
	let path = fixture
		.path
		.join("tests/consumer/src/bin/consumer_contract.rs");
	fs::write(&path, format!("{PRELUDE}{source}\n"))?;
	let result = fixture.cargo(
		&[
			"check",
			"--locked",
			"-p",
			"localization-consumer-tests",
			"--bin",
			"consumer_contract",
			"--message-format=json",
		],
		true,
	)?;
	let diagnostics: Vec<_> = result
		.stdout
		.split(|b| *b == b'\n')
		.filter_map(|line| serde_json::from_slice::<serde_json::Value>(line).ok())
		.filter(|entry| entry["message"]["level"] == "error")
		.collect();
	let passed = match expected {
		None => result.status.success(),
		Some((code, count)) => {
			!result.status.success()
				&& diagnostics.len() >= count
				&& diagnostics
					.iter()
					.all(|entry| entry["message"]["code"]["code"] == code)
		}
	};

	if !passed {
		let output = diagnostics
			.iter()
			.filter_map(|entry| entry["message"]["rendered"].as_str())
			.collect::<String>();
		return Err(format!(
			"consumer contract {expected:?} failed: {output}{}",
			String::from_utf8_lossy(&result.stderr)
		)
		.into());
	}

	fs::remove_file(path)?;
	Ok(())
}
