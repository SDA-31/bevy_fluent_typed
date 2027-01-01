//! Resolve exact release families and test consumers in separate Cargo graphs.
use crate::{Options, Result, fixture::Fixture};
use serde_json::Value;
use std::{collections::BTreeSet, fs, path::Path};

pub(crate) fn backend(version: &str) -> Result<String> {
	let parts: Vec<_> = version.split('.').collect();

	if parts.len() != 3
		|| parts[0] != "0"
		|| !matches!(parts[1], "16" | "17" | "18" | "19" | "20")
		|| parts[2].is_empty()
		|| !parts[2].bytes().all(|byte| byte.is_ascii_digit())
		|| parts[2].parse::<u32>().is_err()
		|| (parts[1] == "16" && parts[2].parse::<u32>() == Ok(0))
	{
		return Err(format!("unsupported exact Bevy release: {version}").into());
	}

	Ok(format!("bevy-0-{}", parts[1]))
}

pub(crate) fn check(source: &Path, options: &Options, version: &str, host: &str) -> Result<()> {
	let backend = backend(version)?;
	let fixture = Fixture::new(source, options, version)?;
	fixture.pin(&["bevy".into()], version)?;
	let features = format!("{backend},watch");
	let args = [
		"metadata",
		"--format-version=1",
		"--filter-platform",
		host,
		"--no-default-features",
		"--features",
		&features,
	];
	let graph = metadata(&fixture, &args)?;
	let mut active = dependency_tree(&fixture, "localization-live-reload-example", "")?;

	if matches!(backend.as_str(), "bevy-0-19" | "bevy-0-20") {
		active.extend(dependency_tree(&fixture, "localization-bsn-example", "")?);
	}

	let family = official_packages(&graph)
		.filter(|package| {
			active.contains(&(
				package["name"].as_str().unwrap().to_owned(),
				package["version"].as_str().unwrap().to_owned(),
			))
		})
		.map(|package| package["name"].as_str().unwrap().to_owned())
		.collect::<BTreeSet<_>>();
	fixture.pin(&family.into_iter().collect::<Vec<_>>(), version)?;
	let graph = metadata(&fixture, &args)?;
	let mut active = dependency_tree(&fixture, "localization-live-reload-example", "")?;

	if matches!(backend.as_str(), "bevy-0-19" | "bevy-0-20") {
		active.extend(dependency_tree(&fixture, "localization-bsn-example", "")?);
	}

	validate_engine_versions(&graph, &active, version)?;
	crate::regional::verify_generator(&graph, &options.generator)?;

	if options.regional {
		crate::regional::check_shared(&fixture)?;
		fixture.success(&[
			"test",
			"--locked",
			"-p",
			"localization-asset-source-example",
			"--test",
			"loading",
			"regional::",
		])?;
		fixture.success(&[
			"test",
			"--locked",
			"-p",
			"localization-icu-example",
			"--test",
			"formatting",
		])?;
	}

	crate::legacy::check(&fixture, &backend)?;
	crate::consumer::check(
		&fixture,
		matches!(backend.as_str(), "bevy-0-19" | "bevy-0-20"),
	)?;

	fs::write(
		fixture.path.join("verified-metadata.json"),
		serde_json::to_vec_pretty(&graph)?,
	)?;
	let mut runtime = dependency_tree(&fixture, "bevy_fluent_typed", &format!("{backend},watch"))?;
	runtime.extend(dependency_tree(
		&fixture,
		"bevy_fluent_typed",
		&format!("{backend},watch,diagnostics"),
	)?);
	let host = dependency_tree(&fixture, "bevy_fluent_typed", "build")?;

	if host
		.iter()
		.any(|(name, _)| name == "bevy" || name.starts_with("bevy_0_") || name == "bevy_internal")
	{
		return Err("build-only facade unexpectedly depends on Bevy".into());
	}

	if !host.iter().any(|(name, _)| name == "fluent_typed_codegen") {
		return Err("build facade is missing its generator".into());
	}

	fixture.success(&[
		"check",
		"--locked",
		"-p",
		"bevy_fluent_typed",
		"--no-default-features",
		"--features",
		"build",
	])?;
	let target_graph = fixture.cargo(
		&[
			"tree",
			"--locked",
			"-p",
			"localization-codegen-example",
			"--edges",
			"normal,no-proc-macro",
			"--prefix",
			"none",
			"--format",
			"{p} features=[{f}]",
		],
		true,
	)?;

	if !target_graph.status.success() {
		return Err(String::from_utf8_lossy(&target_graph.stderr)
			.into_owned()
			.into());
	}

	let target_graph = String::from_utf8(target_graph.stdout)?;

	for line in target_graph.lines() {
		if line.starts_with("fluent_typed_codegen ")
			&& line.split("features=[").nth(1).is_some_and(|features| {
				features
					.trim_end_matches(']')
					.split(',')
					.any(|feature| matches!(feature, "build" | "manifest"))
			}) {
			return Err(format!("generation feature entered target graph: {line}").into());
		}

		if matches!(
			line.split_whitespace().next(),
			Some("prettyplease" | "tempfile")
		) {
			return Err(
				format!("host-only generator dependency entered target graph: {line}").into(),
			);
		}
	}

	if !runtime
		.iter()
		.any(|(name, _)| name == "fluent_typed_codegen")
		|| runtime.iter().any(|(name, _)| {
			matches!(
				name.as_str(),
				"bevy_fluent_codegen_bridge" | "prettyplease" | "bevy_scene" | "bevy_scene_macros"
			)
		}) {
		return Err(
			"minimal runtime needs the generator runtime without the build toolchain, bridge or scenes"
				.into(),
		);
	}

	for features in [
		format!("{backend},watch"),
		format!("{backend},manifest,watch"),
		format!("{backend},watch,diagnostics"),
		format!("{backend},manifest,watch,diagnostics"),
	] {
		fixture.success(&[
			"test",
			"--locked",
			"-p",
			"bevy_fluent_typed",
			"--no-default-features",
			"--features",
			&features,
		])?;
	}
	if backend == "bevy-0-18" {
		fixture.success(&[
			"test",
			"--locked",
			"-p",
			"bevy_fluent_typed",
			"--lib",
			"--no-default-features",
			"--features",
			"bevy-0-18,manifest,watch,bevy_0_18/multi_threaded",
			"--",
			"--include-ignored",
			"--test-threads=1",
		])?;
	}

	let consumer = ["--locked", "-p", "localization-consumer-tests"];
	fixture.success(&[&["test"][..], &consumer].concat())?;
	fixture.success(&[&["test"][..], &consumer, &["--features", "parser"]].concat())?;

	fixture.success(&["test", "--locked", "-p", "localization-example"])?;
	fixture.success(&["test", "--locked", "-p", "localization-live-reload-example"])?;
	fixture.success(&["test", "--locked", "-p", "localization-codegen-example"])?;
	for binary in ["progress", "transition"] {
		fixture.success(&[
			"run",
			"--locked",
			"-p",
			"localization-codegen-example",
			"--bin",
			binary,
		])?;
	}

	fixture.success(&["test", "--locked", "-p", "localization-icu-example"])?;
	fixture.success(&["run", "--locked", "-p", "localization-icu-example"])?;

	fixture.success(&[
		"test",
		"--locked",
		"-p",
		"localization-asset-source-example",
	])?;
	fixture.success(&["run", "--locked", "-p", "localization-asset-source-example"])?;

	if matches!(backend.as_str(), "bevy-0-19" | "bevy-0-20") {
		fixture.success(&["test", "--locked", "-p", "localization-bindings-example"])?;
		fixture.success(&["test", "--locked", "-p", "localization-bsn-example"])?;
		fixture.success(&["run", "--locked", "-p", "localization-bsn-example"])?;
		fixture.success(&[
			"clippy",
			"--locked",
			"-p",
			"localization-bsn-example",
			"--all-targets",
			"--",
			"-D",
			"warnings",
		])?;
	}

	let direct = "localization-fluent-typed-example";
	let dependencies = dependency_tree(&fixture, direct, &backend)?;

	if !dependencies
		.iter()
		.any(|(name, _)| name == "fluent_typed_codegen")
	{
		return Err("the direct example lost the common runtime dependency".into());
	}

	fixture.success(&[
		"test",
		"--locked",
		"-p",
		direct,
		"--no-default-features",
		"--features",
		&backend,
	])?;

	crate::incremental::check(&fixture)?;

	if matches!(backend.as_str(), "bevy-0-19" | "bevy-0-20") {
		// Verify root, group and leaf without making the consumer forward backend
		// features to its build dependency merely to cfg-gate a test.
		fs::write(
			fixture
				.path
				.join("tests/consumer/src/bin/immutable_types_probe.rs"),
			r#"use localization_runtime::bevy::{ecs::component::Immutable, prelude::*};
localization_runtime::translations!(mod texts);

fn immutable<T: Resource + Component<Mutability = Immutable>>() {}

fn main() {
    immutable::<texts::Translations>();
    immutable::<texts::Presentation>();
    immutable::<texts::presentation::Hud>();
}
"#,
		)?;
		fixture.success(
			&[
				&["check"][..],
				&consumer,
				&["--bin", "immutable_types_probe"],
			]
			.concat(),
		)?;
	}

	fs::write(
		fixture
			.path
			.join("tests/consumer/src/bin/immutable_probe.rs"),
		"localization_runtime::translations!(mod texts);\nfn mutable(_: localization_runtime::bevy::prelude::ResMut<texts::Translations>) {}\nfn main() {}\n",
	)?;
	let probe = fixture.cargo(
		&[&["check"][..], &consumer, &["--bin", "immutable_probe"]].concat(),
		true,
	)?;
	fs::write(fixture.path.join("immutability-probe.log"), &probe.stderr)?;
	let diagnostic = String::from_utf8_lossy(&probe.stderr);
	let valid = if matches!(backend.as_str(), "bevy-0-19" | "bevy-0-20") {
		!probe.status.success() && immutable_resource_error(&diagnostic)
	} else {
		probe.status.success()
	};

	if !valid {
		return Err(format!("unexpected resource mutability result:\n{diagnostic}").into());
	}

	if matches!(backend.as_str(), "bevy-0-19" | "bevy-0-20") {
		let conflicting = format!("bevy-0-17,{backend}");

		for (features, expected, log) in [
			("", "select one Bevy backend", "missing-backend.log"),
			(
				conflicting.as_str(),
				"Bevy backends are mutually exclusive",
				"conflicting-backends.log",
			),
		] {
			let result = fixture.cargo(
				&[
					"check",
					"--locked",
					"-p",
					"bevy_fluent_typed",
					"--no-default-features",
					"--features",
					features,
				],
				true,
			)?;
			fs::write(fixture.path.join(log), &result.stderr)?;

			if result.status.success()
				|| !String::from_utf8_lossy(&result.stderr).contains(expected)
			{
				return Err(format!(
					"backend selection probe did not produce {expected}: {}",
					String::from_utf8_lossy(&result.stderr)
				)
				.into());
			}
		}
	}

	println!("PASS {version}: runtime, generated resources, examples and mutability contract");
	Ok(())
}

/// Bevy 0.16.1's published renderer requires the independently patched color crate.
pub(crate) fn package_version<'a>(name: &str, version: &'a str) -> &'a str {
	if name == "bevy_color" && version == "0.16.1" {
		"0.16.2"
	} else {
		version
	}
}

fn immutable_resource_error(diagnostic: &str) -> bool {
	// Rust may describe only the unsatisfied bound, without spelling Immutable.
	diagnostic.contains("error[E0271]")
		&& diagnostic.contains("<Translations as Component>::Mutability == Mutable")
		&& diagnostic.contains("required by a bound in `ResMut`")
}

fn metadata(fixture: &Fixture<'_>, arguments: &[&str]) -> Result<Value> {
	let result = fixture.cargo(arguments, true)?;

	if !result.status.success() {
		return Err(String::from_utf8_lossy(&result.stderr).into_owned().into());
	}

	Ok(serde_json::from_slice(&result.stdout)?)
}

fn official_packages(graph: &Value) -> impl Iterator<Item = &Value> {
	graph["packages"]
		.as_array()
		.unwrap()
		.iter()
		.filter(|package| {
			// This official proc-macro package omits repository metadata in some
			// engine releases; it must still participate in exact release pinning.
			if package["name"] == "bevy_ecs_macros" && package["source"].is_string() {
				return true;
			}

			package["repository"].as_str().is_some_and(|repository| {
				repository.trim_end_matches('/').trim_end_matches(".git")
					== "https://github.com/bevyengine/bevy"
			})
		})
}

fn validate_engine_versions(
	graph: &Value,
	active: &BTreeSet<(String, String)>,
	version: &str,
) -> Result<()> {
	let official: BTreeSet<_> = official_packages(graph)
		.map(|package| {
			(
				package["name"].as_str().unwrap(),
				package["version"].as_str().unwrap(),
			)
		})
		.collect();

	for (name, resolved) in active {
		let expected = package_version(name, version);

		// Optional backends can contain an older package with different repository
		// metadata, e.g. bevy_mikktspace before it became an independent project.
		if official.contains(&(name.as_str(), resolved.as_str())) && resolved != expected {
			return Err(
				format!("wrong engine package: {name} {resolved} (expected {expected})").into(),
			);
		}
	}

	Ok(())
}

fn dependency_tree(
	fixture: &Fixture<'_>,
	package: &str,
	features: &str,
) -> Result<BTreeSet<(String, String)>> {
	// Metadata resolves every workspace member; tree's package selection describes
	// the consumer actually being compiled, without another member's defaults.
	let result = fixture.cargo(
		&[
			"tree",
			"-p",
			package,
			"--no-default-features",
			"--features",
			features,
			"--prefix",
			"none",
			"--edges",
			"normal,build",
			"--format",
			"{p}",
		],
		true,
	)?;

	if !result.status.success() {
		return Err(String::from_utf8_lossy(&result.stderr).into_owned().into());
	}

	fs::write(
		fixture.path.join(format!("{package}-dependencies.txt")),
		&result.stdout,
	)?;
	let text = String::from_utf8(result.stdout)?;
	let mut packages = BTreeSet::new();

	for line in text.lines() {
		let mut fields = line.split_whitespace();
		let name = fields.next().ok_or("missing package name in cargo tree")?;
		let version = fields
			.next()
			.and_then(|value| value.strip_prefix('v'))
			.ok_or("missing package version in cargo tree")?;
		packages.insert((name.into(), version.into()));
	}

	Ok(packages)
}

#[cfg(test)]
mod tests {
	#[test]
	fn stable_backend_accepts_patches_and_rejects_prereleases() {
		assert_eq!(super::backend("0.20.0").unwrap(), "bevy-0-20");
		assert_eq!(super::backend("0.20.1").unwrap(), "bevy-0-20");

		for version in [
			"0.20.0-rc.1",
			"0.20.0-rc.3",
			"0.20.0-dev",
			"0.20.0-rc.2",
			"0.20.0-rc.2\n",
		] {
			assert!(super::backend(version).is_err());
		}
	}

	#[test]
	fn engine_version_validation_keeps_metadata_for_each_package_version_separate() {
		// Cargo metadata contains optional 0.16 packages even for a 0.17 consumer.
		let graph = serde_json::json!({ "packages": [
			{"name": "bevy_ecs", "version": "0.17.0", "repository": "https://github.com/bevyengine/bevy"},
			{"name": "bevy_mikktspace", "version": "0.16.1", "repository": "https://github.com/bevyengine/bevy"},
			{"name": "bevy_mikktspace", "version": "0.17.0-dev", "repository": "https://github.com/bevyengine/bevy_mikktspace"}
		] });
		let active = [
			("bevy_ecs".into(), "0.17.0".into()),
			("bevy_mikktspace".into(), "0.17.0-dev".into()),
		]
		.into();
		assert!(super::validate_engine_versions(&graph, &active, "0.17.0").is_ok());
	}

	#[test]
	fn engine_version_validation_still_rejects_wrong_official_patches() {
		let graph = serde_json::json!({ "packages": [
			{"name": "bevy_ecs", "version": "0.17.3", "repository": "https://github.com/bevyengine/bevy"}
		] });
		let active = [("bevy_ecs".into(), "0.17.3".into())].into();
		let error = super::validate_engine_versions(&graph, &active, "0.17.0").unwrap_err();
		assert_eq!(
			error.to_string(),
			"wrong engine package: bevy_ecs 0.17.3 (expected 0.17.0)"
		);
	}

	#[test]
	fn color_patch_is_specific_to_the_published_0161_release_family() {
		assert_eq!(super::package_version("bevy_color", "0.16.1"), "0.16.2");
		assert_eq!(super::package_version("bevy_ecs", "0.16.1"), "0.16.1");
		assert_eq!(super::package_version("bevy_color", "0.17.0"), "0.17.0");
	}

	#[test]
	fn mutability_probe_requires_the_actual_resource_bound_failure() {
		assert!(super::immutable_resource_error(
			"error[E0271]: type mismatch resolving `<Translations as Component>::Mutability == Mutable`\nnote: required by a bound in `ResMut`"
		));
		assert!(!super::immutable_resource_error(
			"error[E0433]: could not find Immutable or Mutable"
		));
	}

	#[test]
	fn official_family_includes_unlabelled_ecs_macros_but_not_separate_projects() {
		let graph = serde_json::json!({ "packages": [
			{"name": "bevy", "repository": "https://github.com/bevyengine/bevy"},
			{"name": "bevy_ecs_macros", "source": "registry+https://github.com/rust-lang/crates.io-index"},
			{"name": "bevy_mikktspace", "repository": "https://github.com/bevyengine/bevy_mikktspace"},
			{"name": "bevy_fluent_typed", "repository": "https://github.com/SDA-31/bevy_fluent_typed"}
		] });
		let names: Vec<_> = super::official_packages(&graph)
			.map(|package| package["name"].as_str().unwrap())
			.collect();
		assert_eq!(names, ["bevy", "bevy_ecs_macros"]);
	}

	#[test]
	fn runner_accepts_concrete_releases_within_supported_backend_ranges() {
		// The runner pins one reproducible release; library requirements admit patches.
		for version in ["0.16.1", "0.17.0", "0.17.3", "0.18.1", "0.19.1", "0.20.0"] {
			assert!(super::backend(version).is_ok());
		}

		for version in [
			"0.15.0",
			"0.16.0",
			"0.20.0-rc.2",
			"0.19",
			"0.19.*",
			"0.19.+1",
			"0.19.0-rc.1",
			"0.19.0\n",
		] {
			assert!(super::backend(version).is_err());
		}
	}
}
