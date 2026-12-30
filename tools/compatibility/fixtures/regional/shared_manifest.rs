//! This disposable client is built against ../shared and run from a fresh installation.
mod requests;
use bevy_fluent_typed::{
	Localization, LocalizationManifest, LocalizationPlugin, Manual, ModuleFailureStage,
	ModuleStatus,
	bevy::{
		asset::{
			AssetPlugin,
			io::{
				AssetSourceBuilder, AssetSourceId,
				memory::{Dir, MemoryAssetReader},
			},
		},
		prelude::*,
	},
};
use std::{
	path::Path,
	time::{Duration, Instant},
};
bevy_fluent_typed::translations!(mod texts);

fn main() {
	assert_eq!(texts::MANIFEST_PATH, "../shared/localization.toml");
	assert!(!Path::new("../shared/localization.toml").exists());
	let menu = Path::new("../shared/es/menu.ftl");
	let files = Dir::default();
	files.insert_asset(Path::new("es/menu.ftl"), std::fs::read(menu).unwrap());
	check("assets", texts::manifest(), files.clone(), None);
	check("../shared", texts::manifest(), files, Some("Iniciar"));
	std::fs::remove_file(menu).unwrap();
	check(
		"assets",
		texts::embed_manifest!(),
		Dir::default(),
		Some("Jugar"),
	);
}

fn check(root: &str, manifest: LocalizationManifest, files: Dir, expected: Option<&str>) {
	type State = Localization<texts::Translations, Manual>;
	let reads = requests::Reads::default();
	let tracking = reads.clone();
	let source = AssetSourceBuilder::new(move || {
		Box::new(requests::Reader {
			inner: MemoryAssetReader {
				root: files.clone(),
			},
			reads: tracking.clone(),
		})
	});
	let mut app = App::new();
	app.register_asset_source(AssetSourceId::Default, source)
		.insert_resource(State::new(texts::Locale::Es))
		.add_plugins((
			MinimalPlugins,
			AssetPlugin {
				file_path: root.into(),
				watch_for_changes_override: Some(false),
				..default()
			},
			LocalizationPlugin::<texts::Translations, Manual>::new(manifest),
		));
	app.finish();
	app.cleanup();
	app.world_mut()
		.resource_mut::<State>()
		.load::<texts::Menu>();
	let deadline = Instant::now() + Duration::from_secs(10);

	loop {
		app.update();
		let status = app.world().resource::<State>().status::<texts::Menu>();

		match (&status, expected) {
			(ModuleStatus::Ready, Some(text)) => {
				assert_eq!(app.world().resource::<texts::Menu>().msg_play(), text);
				break;
			}
			(ModuleStatus::Failed(error), None) => {
				assert_eq!(error.stage(), ModuleFailureStage::Address);
				for part in ["../shared", "assets", "explicit LocalizationManifest"] {
					assert!(
						error.to_string().replace('\\', "/").contains(part),
						"{error}"
					);
				}
				break;
			}
			(ModuleStatus::Ready | ModuleStatus::Failed(_), _) => panic!("{root}: {status:?}"),
			_ => assert!(Instant::now() < deadline, "timeout: {status:?}"),
		}
		std::thread::sleep(Duration::from_millis(5));
	}

	let reads = reads.lock().unwrap();

	if root == "../shared" {
		assert_eq!(&**reads, &[Path::new("es/menu.ftl")]);
	} else {
		assert!(reads.is_empty(), "{reads:?}");
	}
}
