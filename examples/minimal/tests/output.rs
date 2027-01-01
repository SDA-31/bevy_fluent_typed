use std::{
	fs,
	path::Path,
	process::{Command, Output, Stdio},
	time::{Duration, Instant},
};

// Bound a broken headless runner without adding test deadlines to the example.
const PROCESS_TIMEOUT: Duration = Duration::from_secs(15);
const POLL_INTERVAL: Duration = Duration::from_millis(10);

fn run_example(root: Option<&Path>) -> Output {
	let mut command = Command::new(env!("CARGO_BIN_EXE_localization-example"));

	if let Some(root) = root {
		command.env("BEVY_ASSET_ROOT", root);
	} else {
		command.env_remove("BEVY_ASSET_ROOT");
	}

	let mut child = command
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn()
		.unwrap();
	let deadline = Instant::now() + PROCESS_TIMEOUT;

	while child.try_wait().unwrap().is_none() {
		if Instant::now() >= deadline {
			let _ = child.kill();
			let output = child.wait_with_output().unwrap();
			panic!("example did not finish before timeout: {output:?}");
		}

		std::thread::sleep(POLL_INTERVAL);
	}

	child.wait_with_output().unwrap()
}

#[test]
fn prints_title_once_and_exits_successfully() {
	let output = run_example(None);
	assert!(output.status.success(), "{:?}", output);
	assert_eq!(String::from_utf8(output.stdout).unwrap().trim(), "Ready");
}

fn assert_catalog_failure(root: &Path, stage: &str) {
	let output = run_example(Some(root));
	assert_eq!(output.status.code(), Some(1), "{output:?}");
	assert!(output.stdout.is_empty(), "{output:?}");

	let stderr = String::from_utf8(output.stderr).unwrap();
	assert!(stderr.contains(&format!("hud.ftl ({stage}):")), "{stderr}");
}

#[test]
fn reports_missing_and_invalid_catalogs_instead_of_waiting_for_startup() {
	let root = tempfile::tempdir().unwrap();
	let hud = root
		.path()
		.join("assets/localizations/en/presentation/hud.ftl");
	fs::create_dir_all(hud.parent().unwrap()).unwrap();

	assert_catalog_failure(root.path(), "Load");
	fs::write(&hud, "title = { $who }\n").unwrap();
	assert_catalog_failure(root.path(), "Parse");
}

#[test]
fn deployed_catalog_uses_one_asset_root_without_a_runtime_toml_file() {
	let root = tempfile::tempdir().unwrap();
	let hud = root
		.path()
		.join("assets/localizations/en/presentation/hud.ftl");
	fs::create_dir_all(hud.parent().unwrap()).unwrap();
	fs::write(hud, "title = Installed\n").unwrap();

	let output = run_example(Some(root.path()));
	assert!(output.status.success(), "{output:?}");
	assert_eq!(
		String::from_utf8(output.stdout).unwrap().trim(),
		"Installed"
	);
}
