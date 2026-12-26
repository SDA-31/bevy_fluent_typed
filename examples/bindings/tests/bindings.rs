use std::{
	process::{Command, Stdio},
	time::{Duration, Instant},
};

const PROCESS_TIMEOUT: Duration = Duration::from_secs(15);
const POLL_INTERVAL: Duration = Duration::from_millis(10);

#[test]
fn native_and_custom_bindings_follow_their_languages_and_release_their_scopes() {
	for arguments in [&[][..], &["--no-cache"][..]] {
		let stdout = run(
			env!("CARGO_BIN_EXE_localization-bindings-example"),
			arguments,
		);
		assert_eq!(
			stdout.lines().collect::<Vec<_>>(),
			[
				"en: Pilot Ada | Flight HUD | Pilot Ada",
				"languages: English | Español | Русский",
				"es: Piloto Ada | Panel de vuelo | Piloto Ada",
				"languages: English | Español | Русский",
				"ru: Пилот Ada | Панель полёта | Пилот Ada",
				"languages: English | Español | Русский",
				"updated: Пилот Grace | Панель полёта | Пилот Grace",
				"remaining: Панель полёта",
				"unloaded",
				"item/en: Health potion | Health potion",
				"item/ru: Зелье лечения | Зелье лечения",
				"item/es: Poción de salud | Poción de salud",
			]
		);
	}
}

fn run(binary: &str, arguments: &[&str]) -> String {
	let mut child = Command::new(binary)
		.args(arguments)
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn()
		.unwrap();
	let deadline = Instant::now() + PROCESS_TIMEOUT;

	while child.try_wait().unwrap().is_none() {
		if Instant::now() >= deadline {
			let _ = child.kill();
			let output = child.wait_with_output().unwrap();
			panic!("binding example did not finish: {output:?}");
		}

		std::thread::sleep(POLL_INTERVAL);
	}

	let output = child.wait_with_output().unwrap();
	assert!(output.status.success(), "{output:?}");
	String::from_utf8(output.stdout)
		.unwrap()
		.replace(['\u{2068}', '\u{2069}'], "")
}
