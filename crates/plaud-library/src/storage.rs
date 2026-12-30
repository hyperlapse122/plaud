use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};

use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use crate::library::{LibraryError, Manifest, Result};

const INDEX: &str = "library.json";
const JOURNAL: &str = ".library.pending.json";
pub(crate) const STAGED_AUDIO: &str = ".library-stage.ogg";

pub(crate) struct Storage {
    root: PathBuf,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Move {
    from: String,
    to: String,
}

impl Move {
    pub(crate) fn new(from: impl Into<String>, to: impl Into<String>) -> Self {
        Self {
            from: from.into(),
            to: to.into(),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Transaction {
    manifest: Manifest,
    moves: Vec<Move>,
    removes: Vec<String>,
}

impl Storage {
    pub(crate) fn open(root: &Path) -> Result<Self> {
        create_dir_all(root)?;
        let storage = Self {
            root: root.canonicalize()?,
        };
        storage.with_manifest(|_| Ok(()))?;
        Ok(storage)
    }

    pub(crate) fn with_manifest<T>(&self, run: impl FnOnce(Manifest) -> Result<T>) -> Result<T> {
        let lock = self.open_write(".library.lock")?;
        lock.lock()?;
        run(self.recover_manifest()?)
    }

    // Call while holding the library lock.
    pub(crate) fn recover_manifest(&self) -> Result<Manifest> {
        if let Some(journal) = self.read(JOURNAL)? {
            self.apply(serde_json::from_slice(&journal)?)?;
        } else {
            self.remove(STAGED_AUDIO)?;
        }
        let manifest = match self.read(INDEX)? {
            Some(bytes) => serde_json::from_slice(&bytes)?,
            None => Manifest::default(),
        };
        manifest.validate()?;
        Ok(manifest)
    }

    pub(crate) fn commit(
        &self,
        manifest: Manifest,
        moves: Vec<Move>,
        removes: Vec<String>,
    ) -> Result<()> {
        manifest.validate()?;
        for step in &moves {
            self.path(&step.from)?;
            self.ensure_parent(&step.to)?;
        }
        for path in &removes {
            self.path(path)?;
        }
        let transaction = Transaction {
            manifest,
            moves,
            removes,
        };
        self.atomic_write(JOURNAL, &serde_json::to_vec(&transaction)?)?;
        self.apply(transaction)
    }

    // Install the journal before changing files. Recovery can repeat a rename
    // whose source has already moved, then finish publishing the index.
    fn apply(&self, transaction: Transaction) -> Result<()> {
        transaction.manifest.validate()?;
        for step in transaction.moves {
            let from = self.path(&step.from)?;
            let to = self.path(&step.to)?;
            match fs::rename(&from, &to) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound && to.is_file() => {}
                Err(error) => return Err(error.into()),
            }
            sync_dir(from.parent().unwrap())?;
            if from.parent() != to.parent() {
                sync_dir(to.parent().unwrap())?;
            }
        }
        let mut manifest = serde_json::to_vec_pretty(&transaction.manifest)?;
        manifest.push(b'\n');
        self.atomic_write(INDEX, &manifest)?;
        for path in transaction.removes {
            self.remove(&path)?;
        }
        self.remove(JOURNAL)
    }

    pub(crate) fn path(&self, relative: &str) -> Result<PathBuf> {
        let mut path = self.root.clone();
        for component in Path::new(relative).components() {
            let Component::Normal(part) = component else {
                return Err(LibraryError::InvalidPath);
            };
            path.push(part);
            match path.symlink_metadata() {
                Ok(metadata) if metadata.is_symlink() => return Err(LibraryError::InvalidPath),
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
        if path == self.root {
            return Err(LibraryError::InvalidPath);
        }
        Ok(path)
    }

    fn ensure_parent(&self, path: &str) -> Result<PathBuf> {
        let path = self.path(path)?;
        let mut created = Vec::new();
        let mut parent = path.parent().unwrap();
        while !parent.exists() {
            created.push(parent);
            parent = parent.parent().unwrap();
        }
        for folder in created.into_iter().rev() {
            create_dir_all(folder)?;
            sync_dir(folder.parent().unwrap())?;
        }
        Ok(path)
    }

    pub(crate) fn read(&self, path: &str) -> Result<Option<Vec<u8>>> {
        optional(fs::read(self.path(path)?))
    }

    pub(crate) fn size(&self, path: &str) -> Result<Option<u64>> {
        let Some(metadata) = optional(fs::metadata(self.path(path)?))? else {
            return Ok(None);
        };
        if !metadata.is_file() {
            return Err(LibraryError::InvalidPath);
        }
        Ok(Some(metadata.len()))
    }

    pub(crate) fn exists(&self, path: &str) -> Result<bool> {
        Ok(optional(fs::metadata(self.path(path)?))?.is_some())
    }

    pub(crate) fn same_file(&self, a: &str, b: &str) -> Result<bool> {
        let a = self.path(a)?;
        let b = self.path(b)?;
        #[cfg(unix)]
        {
            let (a, b) = (a.metadata()?, b.metadata()?);
            Ok(a.dev() == b.dev() && a.ino() == b.ino())
        }
        #[cfg(not(unix))]
        {
            Ok(a.canonicalize()? == b.canonicalize()?)
        }
    }

    pub(crate) fn atomic_write(&self, path: &str, bytes: &[u8]) -> Result<()> {
        let path = self.ensure_parent(path)?;
        let parent = path.parent().unwrap();
        let mut temp = NamedTempFile::new_in(parent)?;
        temp.write_all(bytes)?;
        temp.as_file().sync_all()?;
        temp.persist(&path).map_err(|failure| failure.error)?;
        sync_dir(parent)
    }

    pub(crate) fn open_write(&self, path: &str) -> Result<File> {
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        options.mode(0o600);
        Ok(options.open(self.ensure_parent(path)?)?)
    }

    pub(crate) fn remove(&self, path: &str) -> Result<()> {
        let path = self.path(path)?;
        if optional(fs::remove_file(&path))?.is_some() {
            sync_dir(path.parent().unwrap())?;
        }
        Ok(())
    }

    pub(crate) fn sync_parent(&self, path: &str) -> Result<()> {
        sync_dir(self.path(path)?.parent().unwrap())
    }

    pub(crate) fn files(&self, folder: &str, prune_empty: bool) -> Result<Vec<String>> {
        let mut files = Vec::new();
        self.collect(folder, prune_empty, &mut files)?;
        files.sort();
        Ok(files)
    }

    fn collect(&self, folder: &str, prune_empty: bool, files: &mut Vec<String>) -> Result<()> {
        let directory = self.path(folder)?;
        let Some(entries) = optional(fs::read_dir(&directory))? else {
            return Ok(());
        };
        for entry in entries {
            let entry = entry?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| LibraryError::InvalidPath)?;
            let relative = format!("{folder}/{name}");
            if entry.file_type()?.is_dir() && prune_empty {
                self.collect(&relative, true, files)?;
                if fs::read_dir(entry.path())?.next().is_none() {
                    fs::remove_dir(entry.path())?;
                    sync_dir(&directory)?;
                }
            } else {
                files.push(relative);
            }
        }
        Ok(())
    }
}

fn optional<T>(result: io::Result<T>) -> Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn create_dir_all(path: &Path) -> io::Result<()> {
    let mut options = DirBuilder::new();
    options.recursive(true);
    #[cfg(unix)]
    options.mode(0o700);
    options.create(path)
}

#[cfg(unix)]
fn sync_dir(path: &Path) -> Result<()> {
    Ok(File::open(path)?.sync_all()?)
}

#[cfg(not(unix))]
fn sync_dir(_path: &Path) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{sha256, synthetic_ogg, RecordingLibrary, RecordingState, StoredRecording};

    #[test]
    fn committed_move_replaces_the_existing_destination() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(directory.path()).unwrap();
        storage.atomic_write("a.ogg", &[1, 2, 3]).unwrap();
        storage.atomic_write("b.ogg", &[9]).unwrap();
        storage
            .with_manifest(|manifest| {
                storage.commit(manifest, vec![Move::new("a.ogg", "b.ogg")], vec![])
            })
            .unwrap();
        assert_eq!(storage.read("a.ogg").unwrap(), None);
        assert_eq!(storage.read("b.ogg").unwrap(), Some(vec![1, 2, 3]));
    }

    #[test]
    fn completes_publish_after_an_interruption_between_file_moves() {
        let directory = tempfile::tempdir().unwrap();
        let audio = synthetic_ogg(1);
        let size = audio.len() as u32;
        let session_id = 10;
        let mut manifest = serde_json::to_value(Manifest::default()).unwrap();
        manifest["recordings"][session_id.to_string()] = serde_json::to_value(StoredRecording {
            session_id,
            size,
            sha256: sha256(&audio),
            title: None,
            seconds: Some(1.0),
            audio: Some("audio/recording.ogg".into()),
            state: RecordingState::Stored,
        })
        .unwrap();
        let journal = Transaction {
            manifest: serde_json::from_value(manifest).unwrap(),
            moves: vec![
                Move::new(STAGED_AUDIO, "audio/recording.ogg"),
                Move::new("originals/10.part", "originals/10.bin"),
            ],
            removes: Vec::new(),
        };

        let storage = Storage::open(directory.path()).unwrap();
        storage.atomic_write(STAGED_AUDIO, &audio).unwrap();
        storage.atomic_write("originals/10.part", &audio).unwrap();
        storage.ensure_parent("audio/recording.ogg").unwrap();
        storage
            .atomic_write(JOURNAL, &serde_json::to_vec(&journal).unwrap())
            .unwrap();
        fs::rename(
            directory.path().join(STAGED_AUDIO),
            directory.path().join("audio/recording.ogg"),
        )
        .unwrap();

        let restored = RecordingLibrary::open(directory.path()).unwrap();
        assert!(restored.has_verified_copy(session_id, size, &[]).unwrap());
        assert_eq!(
            fs::read(restored.playback_path(session_id).unwrap().unwrap()).unwrap(),
            audio
        );
    }
}
