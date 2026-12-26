use std::process::Command;

fn run(binary: &str) -> String {
	let output = Command::new(binary).output().unwrap();
	assert!(output.status.success(), "{:?}", output);
	String::from_utf8(output.stdout)
		.unwrap()
		.replace(['\u{2068}', '\u{2069}'], "")
}

#[test]
fn a_single_label_follows_the_language_on_disk() {
	let stdout = run(env!("CARGO_BIN_EXE_localization-live-reload-example"));
	assert_eq!(
		stdout.lines().collect::<Vec<_>>(),
		["en: Pilot Ada", "es: Piloto Ada", "ru: Пилот Ada"]
	);
}

#[test]
fn typed_resources_switch_languages() {
	let stdout = run(env!("CARGO_BIN_EXE_typed_resources"));
	assert_eq!(
		stdout.lines().collect::<Vec<_>>(),
		["Flight HUD: Pilot Ada", "Panel de vuelo", "Piloto Ada"]
	);
}
