//! Trace actual module reads, including requests for missing files.
use bevy_fluent_typed::bevy::asset::io::{
	AssetReader, AssetReaderError, PathStream, Reader as Stream, memory::MemoryAssetReader,
};
use std::{
	path::{Path, PathBuf},
	sync::{Arc, Mutex},
};

pub(super) type Reads = Arc<Mutex<Vec<PathBuf>>>;

pub(super) struct Reader {
	pub inner: MemoryAssetReader,
	pub reads: Reads,
}

impl AssetReader for Reader {
	async fn read<'a>(&'a self, path: &'a Path) -> Result<impl Stream + 'a, AssetReaderError> {
		self.reads.lock().unwrap().push(path.to_owned());
		self.inner.read(path).await
	}

	async fn read_meta<'a>(&'a self, path: &'a Path) -> Result<impl Stream + 'a, AssetReaderError> {
		self.inner.read_meta(path).await
	}

	async fn read_directory<'a>(
		&'a self,
		path: &'a Path,
	) -> Result<Box<PathStream>, AssetReaderError> {
		self.inner.read_directory(path).await
	}

	async fn is_directory<'a>(&'a self, path: &'a Path) -> Result<bool, AssetReaderError> {
		self.inner.is_directory(path).await
	}
}
