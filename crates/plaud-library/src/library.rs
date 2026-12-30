use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{Local, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use unicode_normalization::UnicodeNormalization;

use crate::audio::{
    check_recording_header, is_encrypted_audio, open_playback, AudioProblem, AUDIO_HEADER_SIZE,
};
use crate::storage::{Move, Storage, STAGED_AUDIO};

pub(crate) type Result<T> = std::result::Result<T, LibraryError>;

#[derive(Debug, Error)]
pub enum LibraryError {
    #[error("Recording library I/O failed: {0}")]
    Io(#[from] io::Error),
    #[error("The recording index could not be read or written: {0}")]
    Index(#[from] serde_json::Error),
    #[error("Unsupported recording index version {0}")]
    IndexVersion(u32),
    #[error("The recording index contains an invalid entry")]
    InvalidIndex,
    #[error("The recording library path is invalid")]
    InvalidPath,
    #[error("Recording {0} is not in the library")]
    MissingRecording(u32),
    #[error("Recording {0} is in the local trash or has been purged")]
    DeletedHere(u32),
    #[error("Recording {0} is in a different state")]
    InvalidState(u32),
    #[error("The advertised recording size must be greater than zero")]
    EmptyRecording,
    #[error("The device file has {size} bytes, but the library file has {expected}")]
    DeviceFileShrank { size: u32, expected: u64 },
    #[error("Expected recording offset {expected}, got {actual}")]
    UnexpectedOffset { expected: u32, actual: u32 },
    #[error("The retried chunk differs from the saved recording prefix")]
    ChunkMismatch,
    #[error("The chunk exceeds the advertised recording size")]
    ChunkTooLong,
    #[error("The download has {received} of {size} bytes")]
    IncompleteDownload { received: u32, size: u32 },
    #[error("The device file does not continue the file in the library")]
    RecordingChanged,
    #[error("The replacement recording is not playable: {0}")]
    UnplayableReplacement(AudioProblem),
    #[error(transparent)]
    Audio(#[from] AudioProblem),
    #[error("A file already exists at {0}")]
    FileConflict(String),
    #[error("Recording {0} is not on the device")]
    MissingSourceRecording(u32),
    #[error("Recording {0} has no verified copy in the library. Nothing was deleted")]
    NoVerifiedCopy(u32),
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    #[default]
    Day,
    Month,
    Flat,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RecordingState {
    Stored,
    Trashed,
    Purged,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredRecording {
    pub session_id: u32,
    pub size: u32,
    pub sha256: String,
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f64>,
    /// Playback file relative to the library directory.
    pub audio: Option<String>,
    pub state: RecordingState,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FinishResult {
    pub recording: StoredRecording,
    pub audio_error: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FileDisposition {
    Done,
    Unchanged,
    Unplayable,
    Conflict,
    Missing,
    Failed,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileResult {
    pub session_id: u32,
    pub result: FileDisposition,
    pub path: String,
    pub error: Option<String>,
}

impl FileResult {
    fn new(session_id: u32, result: FileDisposition, path: String) -> Self {
        Self {
            session_id,
            result,
            path,
            error: None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OrganizeResult {
    pub files: Vec<FileResult>,
    pub untracked: Vec<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SourceRecording {
    pub session_id: u32,
    pub size: u32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CleanupRule {
    pub keep_days: u32,
    pub keep_newest: usize,
    pub now_unix_seconds: Option<u64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KeepReason {
    Recent,
    NoVerifiedCopy,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DeletePlan {
    pub delete: Vec<SourceRecording>,
    pub keep: Vec<(u32, KeepReason)>,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Manifest {
    version: u32,
    layout: Layout,
    recordings: BTreeMap<u32, StoredRecording>,
}

impl Default for Manifest {
    fn default() -> Self {
        Self {
            version: 1,
            layout: Layout::Day,
            recordings: BTreeMap::new(),
        }
    }
}

impl Manifest {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.version != 1 {
            return Err(LibraryError::IndexVersion(self.version));
        }
        for (&id, entry) in &self.recordings {
            let valid_path = entry.audio.as_ref().is_none_or(|path| {
                entry.state == RecordingState::Stored
                    && path.starts_with("audio/")
                    && path.ends_with(".ogg")
                    && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
            });
            if id != entry.session_id || !valid_path {
                return Err(LibraryError::InvalidIndex);
            }
        }
        Ok(())
    }

    fn require(&self, id: u32, state: RecordingState) -> Result<&StoredRecording> {
        let entry = self
            .recordings
            .get(&id)
            .ok_or(LibraryError::MissingRecording(id))?;
        if entry.state == state {
            Ok(entry)
        } else {
            Err(LibraryError::InvalidState(id))
        }
    }
}

pub fn sha256(data: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(64);
    for byte in Sha256::digest(data) {
        encoded.push(char::from(HEX[(byte >> 4) as usize]));
        encoded.push(char::from(HEX[(byte & 15) as usize]));
    }
    encoded
}

pub fn clean_title(title: &str) -> Option<String> {
    let clean: String = title
        .nfc()
        .map(|character| {
            if character.is_control()
                || matches!(
                    character,
                    '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
                )
            {
                ' '
            } else {
                character
            }
        })
        .collect();
    let compact = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let title: String = compact.trim_matches(['.', ' ']).chars().take(60).collect();
    // Reserve 24 bytes for the local timestamp, space, and extension.
    let trimmed = title[..title.floor_char_boundary(255 - 24)].trim_matches(['.', ' ']);
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn date_parts(session_id: u32) -> (String, String, String) {
    let utc = Utc
        .timestamp_opt(i64::from(session_id), 0)
        .single()
        .unwrap();
    let date = utc.with_timezone(&Local);
    (
        date.format("%Y-%m").to_string(),
        date.format("%Y-%m-%d").to_string(),
        date.format("%H-%M-%S").to_string(),
    )
}

fn name_with_date(day: &str, time: &str, title: Option<&str>) -> String {
    match title {
        Some(title) => format!("{day}_{time} {title}.ogg"),
        None => format!("{day}_{time}.ogg"),
    }
}

/// Makes a playback filename using local time and a sanitized optional title.
pub fn audio_name(session_id: u32, title: Option<&str>) -> String {
    let (_, day, time) = date_parts(session_id);
    name_with_date(&day, &time, title.and_then(clean_title).as_deref())
}

fn audio_path(session_id: u32, title: Option<&str>, layout: Layout) -> String {
    let (month, day, time) = date_parts(session_id);
    let name = name_with_date(&day, &time, title.and_then(clean_title).as_deref());
    match layout {
        Layout::Day => format!("audio/{month}/{day}/{name}"),
        Layout::Month => format!("audio/{month}/{name}"),
        Layout::Flat => format!("audio/{name}"),
    }
}

fn original_path(session_id: u32) -> String {
    format!("originals/{session_id}.bin")
}

fn partial_path(session_id: u32, size: u32) -> String {
    format!("originals/{session_id}.bin.{size}.part")
}

fn trash_original(session_id: u32) -> String {
    format!("trash/{session_id}.bin")
}

fn trash_audio(session_id: u32) -> String {
    format!("trash/{session_id}.ogg")
}

fn body(file: &[u8]) -> &[u8] {
    if is_encrypted_audio(file) {
        &file[AUDIO_HEADER_SIZE..]
    } else {
        file
    }
}

fn intact(recording: &StoredRecording, bytes: &[u8]) -> bool {
    bytes.len() == recording.size as usize && sha256(bytes) == recording.sha256
}

/// A recording library stored in an app-private directory.
pub struct RecordingLibrary {
    files: Storage,
}

impl RecordingLibrary {
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        Ok(Self {
            files: Storage::open(root.as_ref())?,
        })
    }

    pub fn layout(&self) -> Result<Layout> {
        self.files.with_manifest(|manifest| Ok(manifest.layout))
    }

    pub fn list(&self) -> Result<Vec<StoredRecording>> {
        self.files
            .with_manifest(|manifest| Ok(manifest.recordings.into_values().collect()))
    }

    pub fn get(&self, session_id: u32) -> Result<Option<StoredRecording>> {
        self.files
            .with_manifest(|mut manifest| Ok(manifest.recordings.remove(&session_id)))
    }

    pub fn original_path(&self, session_id: u32) -> Result<PathBuf> {
        self.files
            .with_manifest(|_| self.files.path(&original_path(session_id)))
    }

    pub fn playback_path(&self, session_id: u32) -> Result<Option<PathBuf>> {
        self.files.with_manifest(|manifest| {
            let Some(path) = manifest
                .recordings
                .get(&session_id)
                .and_then(|entry| entry.audio.as_deref())
            else {
                return Ok(None);
            };
            if self.files.size(path)?.unwrap_or(0) == 0 {
                return Ok(None);
            }
            Ok(Some(self.files.path(path)?))
        })
    }

    pub fn needs_download(&self, session_id: u32, size: u32, key_der: &[u8]) -> Result<bool> {
        self.files.with_manifest(|manifest| {
            let known = manifest.recordings.get(&session_id);
            if known.is_some_and(|entry| entry.state != RecordingState::Stored) {
                return Ok(false);
            }
            self.check_download(&manifest, session_id, size)?;
            let Some(known) = known.filter(|entry| entry.size == size) else {
                return Ok(true);
            };
            let Some(original) = self.intact_original(known)? else {
                return Ok(true);
            };
            Ok(matches!(
                open_playback(&original, key_der),
                Err(AudioProblem::Damaged(_))
            ))
        })
    }

    pub fn download_offset(&self, session_id: u32, size: u32) -> Result<u32> {
        self.files.with_manifest(|manifest| {
            self.check_download(&manifest, session_id, size)?;
            self.offset(&partial_path(session_id, size), size)
        })
    }

    pub fn append_chunk(
        &self,
        session_id: u32,
        size: u32,
        offset: u32,
        bytes: &[u8],
    ) -> Result<u32> {
        self.files.with_manifest(|manifest| {
            self.check_download(&manifest, session_id, size)?;
            let path = partial_path(session_id, size);
            let expected = self.offset(&path, size)?;
            if offset > expected {
                return Err(LibraryError::UnexpectedOffset {
                    expected,
                    actual: offset,
                });
            }
            let end = u32::try_from(bytes.len())
                .ok()
                .and_then(|len| offset.checked_add(len))
                .filter(|&end| end <= size)
                .ok_or(LibraryError::ChunkTooLong)?;
            if bytes.is_empty() {
                return Ok(expected);
            }
            let mut file = self.files.open_write(&path)?;
            file.seek(SeekFrom::Start(u64::from(offset)))?;
            let overlap = bytes.len().min((expected - offset) as usize);
            if overlap > 0 {
                let mut saved = vec![0; overlap];
                file.read_exact(&mut saved)?;
                if saved != bytes[..overlap] {
                    return Err(LibraryError::ChunkMismatch);
                }
            }
            file.write_all(&bytes[overlap..])?;
            file.sync_all()?;
            self.files.sync_parent(&path)?;
            Ok(end.max(expected))
        })
    }

    pub fn discard_partial(&self, session_id: u32, size: u32) -> Result<()> {
        self.files
            .with_manifest(|_| self.files.remove(&partial_path(session_id, size)))
    }

    fn check_download(&self, manifest: &Manifest, session_id: u32, size: u32) -> Result<()> {
        let previous = manifest.recordings.get(&session_id);
        if previous.is_some_and(|entry| entry.state != RecordingState::Stored) {
            return Err(LibraryError::DeletedHere(session_id));
        }
        if size == 0 {
            return Err(LibraryError::EmptyRecording);
        }
        let local = self.files.size(&original_path(session_id))?.unwrap_or(0);
        let expected = local.max(previous.map_or(0, |entry| u64::from(entry.size)));
        if u64::from(size) < expected {
            return Err(LibraryError::DeviceFileShrank { size, expected });
        }
        Ok(())
    }

    fn offset(&self, path: &str, size: u32) -> Result<u32> {
        let count = self.files.size(path)?.unwrap_or(0);
        if count > u64::from(size) {
            self.files.remove(path)?;
            return Ok(0);
        }
        Ok(count as u32)
    }

    pub fn finish(&self, session_id: u32, size: u32, key_der: &[u8]) -> Result<FinishResult> {
        self.files.with_manifest(|mut manifest| {
            self.check_download(&manifest, session_id, size)?;
            let previous = manifest.recordings.get(&session_id);
            let path = original_path(session_id);
            let partial = partial_path(session_id, size);
            let local = self.files.read(&path)?;
            let intact_local = local
                .as_deref()
                .filter(|bytes| previous.is_some_and(|entry| intact(entry, bytes)));
            let count = self.offset(&partial, size)?;
            let downloaded = count == size;
            let original = if downloaded {
                self.files
                    .read(&partial)?
                    .ok_or(LibraryError::IncompleteDownload { received: 0, size })?
            } else if let Some(original) =
                intact_local.filter(|bytes| count == 0 && bytes.len() == size as usize)
            {
                original.to_vec()
            } else {
                return Err(LibraryError::IncompleteDownload {
                    received: count,
                    size,
                });
            };

            if let Err(error) = check_recording_header(&original) {
                if downloaded {
                    self.files.remove(&partial)?;
                }
                return Err(error.into());
            }
            let opened = open_playback(&original, key_der);
            if downloaded {
                let continues = intact_local.is_some_and(|old| {
                    is_encrypted_audio(old) == is_encrypted_audio(&original)
                        && body(&original).starts_with(body(old))
                });
                if !continues {
                    let same_local = local.as_deref() == Some(original.as_slice());
                    let had_playable =
                        intact_local.is_some_and(|old| open_playback(old, key_der).is_ok());
                    let replacing =
                        local.is_some() || previous.is_some_and(|entry| entry.audio.is_some());
                    let rejection = if had_playable {
                        Some(LibraryError::RecordingChanged)
                    } else if replacing && !same_local {
                        opened
                            .as_ref()
                            .err()
                            .cloned()
                            .map(LibraryError::UnplayableReplacement)
                    } else {
                        None
                    };
                    if let Some(error) = rejection {
                        self.files.remove(&partial)?;
                        return Err(error);
                    }
                }
            }
            let mut recording = StoredRecording {
                session_id,
                size,
                sha256: sha256(&original),
                title: previous.and_then(|entry| entry.title.clone()),
                seconds: previous.and_then(|entry| entry.seconds),
                audio: previous.and_then(|entry| entry.audio.clone()),
                state: RecordingState::Stored,
            };
            let mut moves = Vec::new();
            let mut removes = Vec::new();
            let mut audio_error = None;
            match opened {
                Err(problem) => audio_error = Some(problem.to_string()),
                Ok((_, playable)) => {
                    let playback_path =
                        audio_path(session_id, recording.title.as_deref(), manifest.layout);
                    let owned = recording.audio.as_deref() == Some(playback_path.as_str());
                    if self.audio_conflicts(
                        &manifest,
                        session_id,
                        &playback_path,
                        owned,
                        Some(&playable.bytes),
                    )? {
                        audio_error = Some(LibraryError::FileConflict(playback_path).to_string());
                    } else {
                        if self.files.read(&playback_path)?.as_deref()
                            != Some(playable.bytes.as_slice())
                        {
                            self.files.atomic_write(STAGED_AUDIO, &playable.bytes)?;
                            moves.push(Move::new(STAGED_AUDIO, &playback_path));
                        }
                        if let Some(old) = recording.audio.replace(playback_path.clone()) {
                            if old != playback_path
                                && !self.same_existing_file(&old, &playback_path)?
                            {
                                removes.push(old);
                            }
                        }
                        recording.seconds = Some(playable.seconds);
                    }
                }
            }
            if downloaded {
                moves.push(Move::new(partial, path));
            }
            if moves.is_empty() && removes.is_empty() && previous == Some(&recording) {
                return Ok(FinishResult {
                    recording,
                    audio_error,
                });
            }
            manifest.recordings.insert(session_id, recording.clone());
            self.files.commit(manifest, moves, removes)?;
            Ok(FinishResult {
                recording,
                audio_error,
            })
        })
    }

    fn intact_original(&self, recording: &StoredRecording) -> Result<Option<Vec<u8>>> {
        Ok(self
            .files
            .read(&original_path(recording.session_id))?
            .filter(|bytes| intact(recording, bytes)))
    }

    fn verify(
        &self,
        manifest: &Manifest,
        session_id: u32,
        size: u32,
        key_der: &[u8],
    ) -> Result<bool> {
        let Some(recording) = manifest
            .recordings
            .get(&session_id)
            .filter(|entry| entry.state == RecordingState::Stored && entry.size == size)
        else {
            return Ok(false);
        };
        let Some(audio) = recording.audio.as_deref() else {
            return Ok(false);
        };
        let Some(original) = self.intact_original(recording)? else {
            return Ok(false);
        };
        let Some(audio) = self.files.read(audio)? else {
            return Ok(false);
        };
        let Ok((plain, expected)) = open_playback(&original, key_der) else {
            return Ok(false);
        };
        Ok(audio == expected.bytes || audio == plain.as_ref())
    }

    pub fn has_verified_copy(&self, session_id: u32, size: u32, key_der: &[u8]) -> Result<bool> {
        self.files
            .with_manifest(|manifest| self.verify(&manifest, session_id, size, key_der))
    }

    pub fn plan_cleanup(
        &self,
        available: &[SourceRecording],
        rule: CleanupRule,
        key_der: &[u8],
    ) -> Result<DeletePlan> {
        let now = rule.now_unix_seconds.unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs()
        });
        let age = u64::from(rule.keep_days) * 86_400;
        let mut available = available.to_vec();
        available.sort_by_key(|entry| std::cmp::Reverse(entry.session_id));
        self.files.with_manifest(|manifest| {
            let mut plan = DeletePlan::default();
            for (index, entry) in available.into_iter().enumerate() {
                let too_recent = now
                    .checked_sub(u64::from(entry.session_id))
                    .is_none_or(|elapsed| elapsed < age);
                if index < rule.keep_newest || too_recent {
                    plan.keep.push((entry.session_id, KeepReason::Recent));
                } else if self.verify(&manifest, entry.session_id, entry.size, key_der)? {
                    plan.delete.push(entry);
                } else {
                    plan.keep
                        .push((entry.session_id, KeepReason::NoVerifiedCopy));
                }
            }
            Ok(plan)
        })
    }

    pub fn check_delete(
        &self,
        available: &[SourceRecording],
        session_ids: &[u32],
        key_der: &[u8],
        without_copy: bool,
    ) -> Result<()> {
        self.files.with_manifest(|manifest| {
            for &session_id in session_ids {
                let entry = available
                    .iter()
                    .find(|entry| entry.session_id == session_id)
                    .ok_or(LibraryError::MissingSourceRecording(session_id))?;
                if !without_copy && !self.verify(&manifest, session_id, entry.size, key_der)? {
                    return Err(LibraryError::NoVerifiedCopy(session_id));
                }
            }
            Ok(())
        })
    }

    pub fn rename(&self, session_id: u32, title: &str, key_der: &[u8]) -> Result<FileResult> {
        self.files.with_manifest(|mut manifest| {
            let mut recording = manifest
                .require(session_id, RecordingState::Stored)?
                .clone();
            recording.title = clean_title(title);
            self.place(&mut manifest, recording, key_der)
        })
    }

    pub fn organize(&self, layout: Layout, key_der: &[u8]) -> Result<OrganizeResult> {
        self.files.with_manifest(|mut manifest| {
            manifest.layout = layout;
            self.files
                .commit(manifest.clone(), Vec::new(), Vec::new())?;
            let stored: Vec<_> = manifest
                .recordings
                .values()
                .filter(|entry| entry.state == RecordingState::Stored)
                .cloned()
                .collect();
            let mut files = Vec::new();
            for recording in stored {
                files.push(self.place(&mut manifest, recording, key_der)?);
            }
            let tracked: BTreeSet<_> = manifest
                .recordings
                .values()
                .filter_map(|entry| entry.audio.as_deref())
                .collect();
            let untracked = self
                .files
                .files("audio", true)?
                .into_iter()
                .filter(|path| !tracked.contains(path.as_str()))
                .collect();
            Ok(OrganizeResult { files, untracked })
        })
    }

    fn place(
        &self,
        manifest: &mut Manifest,
        recording: StoredRecording,
        key_der: &[u8],
    ) -> Result<FileResult> {
        let id = recording.session_id;
        let path = audio_path(id, recording.title.as_deref(), manifest.layout);
        match self.place_at(manifest, recording, &path, key_der) {
            Ok(result) => Ok(result),
            Err(error) => {
                *manifest = self.files.recover_manifest()?;
                Ok(FileResult {
                    session_id: id,
                    result: FileDisposition::Failed,
                    path,
                    error: Some(error.to_string()),
                })
            }
        }
    }

    fn place_at(
        &self,
        manifest: &mut Manifest,
        mut recording: StoredRecording,
        path: &str,
        key_der: &[u8],
    ) -> Result<FileResult> {
        let session_id = recording.session_id;
        let mut result = FileResult::new(session_id, FileDisposition::Done, path.into());
        let mut moves = Vec::new();
        if let Some(current) = recording.audio.as_deref().filter(|p| *p == path) {
            if self.files.exists(current)? {
                result.result = FileDisposition::Unchanged;
                if manifest.recordings.get(&session_id) != Some(&recording) {
                    self.save_recording(manifest, recording, moves)?;
                }
                return Ok(result);
            }
        }

        let current = recording.audio.as_deref();
        let has_current = match current {
            Some(path) => self.files.size(path)?.is_some(),
            None => false,
        };
        if let Some(current) = current.filter(|_| has_current) {
            let owned = self.same_existing_file(current, path)?;
            if self.audio_conflicts(manifest, session_id, path, owned, None)? {
                result.result = FileDisposition::Conflict;
                return Ok(result);
            }
            moves.push(Move::new(current, path));
            recording.audio = Some(path.into());
        } else {
            let Some(original) = self.intact_original(&recording)? else {
                result.result = FileDisposition::Missing;
                return Ok(result);
            };
            match open_playback(&original, key_der) {
                Ok((_, playable)) => {
                    if self.audio_conflicts(
                        manifest,
                        session_id,
                        path,
                        false,
                        Some(&playable.bytes),
                    )? {
                        result.result = FileDisposition::Conflict;
                        return Ok(result);
                    }
                    self.files.atomic_write(STAGED_AUDIO, &playable.bytes)?;
                    moves.push(Move::new(STAGED_AUDIO, path));
                    recording.audio = Some(path.into());
                    recording.seconds = Some(playable.seconds);
                }
                Err(problem) => {
                    recording.audio = None;
                    recording.seconds = None;
                    result.result = FileDisposition::Unplayable;
                    result.error = Some(problem.to_string());
                }
            }
        }
        self.save_recording(manifest, recording, moves)?;
        Ok(result)
    }

    fn same_existing_file(&self, a: &str, b: &str) -> Result<bool> {
        Ok(a == b
            || (self.files.exists(a)? && self.files.exists(b)? && self.files.same_file(a, b)?))
    }

    fn audio_conflicts(
        &self,
        manifest: &Manifest,
        session_id: u32,
        path: &str,
        owned: bool,
        expected: Option<&[u8]>,
    ) -> Result<bool> {
        let target_exists = self.files.exists(path)?;
        for entry in manifest
            .recordings
            .values()
            .filter(|entry| entry.session_id != session_id)
        {
            if let Some(other) = entry.audio.as_deref() {
                if other == path || (target_exists && self.same_existing_file(other, path)?) {
                    return Ok(true);
                }
            }
        }
        if !target_exists {
            return Ok(false);
        }
        if !self.files.path(path)?.is_file() {
            return Ok(true);
        }
        if owned {
            return Ok(false);
        }
        let Some(expected) = expected else {
            return Ok(true);
        };
        Ok(self.files.read(path)?.as_deref() != Some(expected))
    }

    fn save_recording(
        &self,
        manifest: &mut Manifest,
        recording: StoredRecording,
        moves: Vec<Move>,
    ) -> Result<()> {
        manifest.recordings.insert(recording.session_id, recording);
        self.files.commit(manifest.clone(), moves, Vec::new())
    }

    fn move_present(&self, from: &str, to: &str, moves: &mut Vec<Move>) -> Result<()> {
        if self.files.size(from)?.is_some() {
            if self.files.exists(to)? {
                return Err(LibraryError::FileConflict(to.into()));
            }
            moves.push(Move::new(from, to));
        }
        Ok(())
    }

    pub fn trash(&self, session_id: u32) -> Result<StoredRecording> {
        self.files.with_manifest(|mut manifest| {
            let mut recording = manifest
                .recordings
                .get(&session_id)
                .ok_or(LibraryError::MissingRecording(session_id))?
                .clone();
            match recording.state {
                RecordingState::Trashed => return Ok(recording),
                RecordingState::Purged => return Err(LibraryError::InvalidState(session_id)),
                RecordingState::Stored => {}
            }
            let mut moves = Vec::new();
            self.move_present(
                &original_path(session_id),
                &trash_original(session_id),
                &mut moves,
            )?;
            if let Some(audio) = recording.audio.take() {
                self.move_present(&audio, &trash_audio(session_id), &mut moves)?;
            }
            recording.state = RecordingState::Trashed;
            self.save_recording(&mut manifest, recording.clone(), moves)?;
            Ok(recording)
        })
    }

    pub fn restore(&self, session_id: u32, key_der: &[u8]) -> Result<FileResult> {
        self.files.with_manifest(|mut manifest| {
            let mut recording = manifest
                .recordings
                .get(&session_id)
                .ok_or(LibraryError::MissingRecording(session_id))?
                .clone();
            let path = audio_path(session_id, recording.title.as_deref(), manifest.layout);
            let mut result = FileResult::new(session_id, FileDisposition::Done, path.clone());
            match recording.state {
                RecordingState::Stored => {
                    result.result = FileDisposition::Unchanged;
                    return Ok(result);
                }
                RecordingState::Purged => return Err(LibraryError::InvalidState(session_id)),
                RecordingState::Trashed => {}
            }
            let mut moves = Vec::new();
            let trashed_audio = trash_audio(session_id);
            let trashed_original = trash_original(session_id);
            if self.files.size(&trashed_audio)?.is_some() {
                if self.audio_conflicts(&manifest, session_id, &path, false, None)? {
                    result.result = FileDisposition::Conflict;
                    return Ok(result);
                }
                moves.push(Move::new(trashed_audio, &path));
                recording.audio = Some(path.clone());
            } else {
                match self
                    .files
                    .read(&trashed_original)?
                    .filter(|bytes| intact(&recording, bytes))
                {
                    Some(original) => match open_playback(&original, key_der) {
                        Ok((_, playable)) => {
                            if self.audio_conflicts(
                                &manifest,
                                session_id,
                                &path,
                                false,
                                Some(&playable.bytes),
                            )? {
                                result.result = FileDisposition::Conflict;
                                return Ok(result);
                            }
                            self.files.atomic_write(STAGED_AUDIO, &playable.bytes)?;
                            moves.push(Move::new(STAGED_AUDIO, &path));
                            recording.audio = Some(path);
                            recording.seconds = Some(playable.seconds);
                        }
                        Err(problem) => {
                            result.result = FileDisposition::Unplayable;
                            result.error = Some(problem.to_string());
                        }
                    },
                    None => result.result = FileDisposition::Missing,
                }
            }
            self.move_present(&trashed_original, &original_path(session_id), &mut moves)?;
            if recording.audio.is_none() {
                recording.seconds = None;
            }
            recording.state = RecordingState::Stored;
            self.save_recording(&mut manifest, recording, moves)?;
            Ok(result)
        })
    }

    pub fn purge(&self, session_id: u32) -> Result<StoredRecording> {
        self.files.with_manifest(|mut manifest| {
            let entry = manifest
                .recordings
                .get(&session_id)
                .ok_or(LibraryError::MissingRecording(session_id))?;
            if entry.state == RecordingState::Purged {
                return Ok(entry.clone());
            }
            self.purge_all(&mut manifest, &[session_id])?;
            Ok(manifest.recordings[&session_id].clone())
        })
    }

    pub fn empty_trash(&self, sessions: Option<&[u32]>) -> Result<Vec<u32>> {
        self.files.with_manifest(|mut manifest| {
            let sessions: Vec<_> = sessions.map_or_else(
                || {
                    manifest
                        .recordings
                        .values()
                        .filter(|entry| entry.state == RecordingState::Trashed)
                        .map(|entry| entry.session_id)
                        .collect()
                },
                |ids| ids.to_vec(),
            );
            self.purge_all(&mut manifest, &sessions)?;
            Ok(sessions)
        })
    }

    fn purge_all(&self, manifest: &mut Manifest, ids: &[u32]) -> Result<()> {
        for &id in ids {
            manifest.require(id, RecordingState::Trashed)?;
        }
        if ids.is_empty() {
            return Ok(());
        }
        let partials = self.files.files("originals", false)?;
        let mut removes = Vec::new();
        for &id in ids {
            manifest.recordings.get_mut(&id).unwrap().state = RecordingState::Purged;
            removes.extend([trash_original(id), trash_audio(id)]);
            let prefix = format!("originals/{id}.bin.");
            removes.extend(
                partials
                    .iter()
                    .filter(|path| {
                        path.strip_prefix(&prefix)
                            .and_then(|name| name.strip_suffix(".part"))
                            .is_some_and(|size| size.parse::<u32>().is_ok())
                    })
                    .cloned(),
            );
        }
        self.files.commit(manifest.clone(), Vec::new(), removes)
    }

    pub fn forget_purged(&self, session_id: u32) -> Result<()> {
        self.files.with_manifest(|mut manifest| {
            manifest.require(session_id, RecordingState::Purged)?;
            manifest.recordings.remove(&session_id);
            self.files.commit(manifest, Vec::new(), Vec::new())
        })
    }
}
