use super::{invalid, wire, Client, PlaudClient, PlaudError, Result};
use plaud_library::{self as library, RecordingLibrary, RecordingState, SourceRecording};
use std::sync::Arc;
use std::{collections::BTreeMap, sync::atomic::Ordering};
use wire::RecordingEntry;

/// Receives one complete Ogg Opus file per batch. Return false to finish listening.
#[uniffi::export(callback_interface)]
pub trait LiveAudio: Send + Sync {
    fn play(&self, ogg: Vec<u8>) -> bool;
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct Recording {
    pub session_id: u32,
    pub size: u32,
    pub title: String,
    pub seconds: u32,
    pub on_device: bool,
    pub downloaded: bool,
    pub trashed: bool,
    pub playback_path: Option<String>,
    pub partial_bytes: u32,
}

#[derive(Clone, Copy, Debug, uniffi::Record)]
pub struct Progress {
    pub session_id: u32,
    pub received: u32,
    pub total: u32,
}

impl Client {
    fn remote(&mut self) -> Result<Vec<RecordingEntry>> {
        let d = self.connected()?;
        d.recorder.require_idle()?;
        Ok(d.session.list_recordings()?)
    }

    fn sources(&mut self) -> Result<Vec<SourceRecording>> {
        Ok(self
            .remote()?
            .into_iter()
            .map(|r| SourceRecording {
                session_id: r.session_id,
                size: r.size,
            })
            .collect())
    }

    fn delete_and_verify(&mut self, id: u32) -> Result<()> {
        let session = &mut self.connected()?.session;
        session.delete_recording(id)?;
        if session
            .list_recordings()?
            .iter()
            .any(|r| r.session_id == id)
        {
            return Err(invalid("The recorder still lists the recording."));
        }
        Ok(())
    }

    fn find(&mut self, id: u32) -> Result<RecordingEntry> {
        self.remote()?
            .into_iter()
            .find(|e| e.session_id == id)
            .ok_or_else(|| invalid("The recording is no longer on the recorder."))
    }
}

fn library_edit(edit: library::FileResult) -> Result<()> {
    use library::FileDisposition::*;
    // Unplayable still commits the metadata edit and preserves the original.
    let fallback = match edit.result {
        Done | Unchanged | Unplayable => return Ok(()),
        Conflict => "Another file already uses this name.",
        Missing => "The local recording file is missing.",
        Failed => "The local recording could not be updated.",
    };
    Err(PlaudError::Library {
        reason: edit.error.unwrap_or_else(|| fallback.into()),
    })
}

impl PlaudClient {
    fn check_cancelled(&self, generation: u64) -> Result<()> {
        if self.generation.load(Ordering::SeqCst) == generation {
            Ok(())
        } else {
            Err(PlaudError::Cancelled)
        }
    }

    fn set_progress(&self, value: Option<Progress>) {
        *self.transfer.lock().unwrap_or_else(|e| e.into_inner()) = value;
    }

    fn copy(
        &self,
        c: &mut Client,
        lib: &RecordingLibrary,
        entry: RecordingEntry,
        generation: u64,
    ) -> Result<()> {
        let RecordingEntry { session_id, size } = entry;
        self.check_cancelled(generation)?;
        if lib.needs_download(session_id, size, c.private_key()?)? {
            let mut received = lib.download_offset(session_id, size)?;
            if received < size {
                let mut transfer = c.connected()?.session.read_recording(entry, received)?;
                self.set_progress(Some(Progress {
                    session_id,
                    received,
                    total: size,
                }));
                let result = (|| {
                    let mut pending = Vec::with_capacity(32 * 1024);
                    loop {
                        let chunk =
                            transfer.next_cancellable(|| self.check_cancelled(generation).is_err());
                        let chunk = match (self.check_cancelled(generation), chunk) {
                            (Ok(()), Ok(Some(chunk))) => chunk,
                            (cancelled, result) => {
                                if !pending.is_empty() {
                                    lib.append_chunk(session_id, size, received, &pending)?;
                                }
                                cancelled?;
                                result?;
                                break;
                            }
                        };
                        if chunk.offset.checked_sub(received) != Some(pending.len() as u32)
                            || chunk.data.is_empty()
                            || chunk.data.len() > (size - chunk.offset) as usize
                        {
                            return Err(wire::Error::NoncontiguousRecording.into());
                        }
                        pending.extend_from_slice(&chunk.data);
                        // Save the first packet immediately. Batch later fsync calls on mobile storage.
                        if received != 0
                            && pending.len() < 32 * 1024
                            && pending.len() < (size - received) as usize
                        {
                            continue;
                        }
                        received = lib.append_chunk(session_id, size, received, &pending)?;
                        pending.clear();
                        self.set_progress(Some(Progress {
                            session_id,
                            received,
                            total: size,
                        }));
                    }
                    self.check_cancelled(generation)
                })();
                self.set_progress(None);
                result?;
            }
        }
        let finished = lib.finish(session_id, size, c.private_key()?)?;
        if let Some(reason) = finished.audio_error {
            return Err(PlaudError::Library { reason });
        }
        Ok(())
    }
}

#[uniffi::export]
impl PlaudClient {
    pub fn recordings(&self) -> Result<Vec<Recording>> {
        let mut c = self.lock();
        let lib = c.library(&self.directory)?;
        let mut items = BTreeMap::new();
        for local in lib.list()? {
            if local.state == RecordingState::Purged {
                continue;
            }
            let id = local.session_id;
            let trashed = local.state == RecordingState::Trashed;
            let path = if trashed {
                None
            } else {
                lib.playback_path(id)?
            };
            items.insert(
                id,
                Recording {
                    session_id: id,
                    size: local.size,
                    title: local.title.unwrap_or_default(),
                    seconds: local.seconds.unwrap_or_default().round() as u32,
                    on_device: false,
                    downloaded: true,
                    trashed,
                    playback_path: path.map(|p| p.to_string_lossy().into_owned()),
                    partial_bytes: 0,
                },
            );
        }
        if c.device
            .as_ref()
            .is_some_and(|d| !d.session.is_closed() && d.recorder.id() == 0)
        {
            for entry in c.remote()? {
                let id = entry.session_id;
                let item = items.entry(id).or_insert_with(|| Recording {
                    session_id: id,
                    size: entry.size,
                    title: String::new(),
                    seconds: 0,
                    on_device: true,
                    downloaded: false,
                    trashed: false,
                    playback_path: None,
                    partial_bytes: 0,
                });
                item.on_device = true;
                if !item.trashed && (!item.downloaded || item.size < entry.size) {
                    item.size = entry.size;
                    item.downloaded = false;
                    if !lib
                        .get(id)?
                        .is_some_and(|r| r.state == RecordingState::Purged)
                    {
                        item.partial_bytes = lib.download_offset(id, entry.size)?;
                    }
                }
            }
        }
        Ok(items.into_values().rev().collect())
    }

    pub fn download(&self, session_id: u32) -> Result<()> {
        let generation = self.generation.load(Ordering::SeqCst);
        let mut c = self.lock();
        let lib = c.library(&self.directory)?;
        let entry = c.find(session_id)?;
        if lib
            .get(session_id)?
            .is_some_and(|r| r.state == RecordingState::Purged)
        {
            lib.forget_purged(session_id)?;
        }
        self.copy(&mut c, &lib, entry, generation)
    }

    pub fn auto_sync(&self) -> Result<()> {
        let generation = self.generation.load(Ordering::SeqCst);
        let mut c = self.lock();
        let lib = c.library(&self.directory)?;
        let mut first_problem = None;
        for entry in c.remote()? {
            self.check_cancelled(generation)?;
            if lib
                .get(entry.session_id)?
                .is_some_and(|r| r.state != RecordingState::Stored)
            {
                continue;
            }
            if lib.needs_download(entry.session_id, entry.size, c.private_key()?)?
                || lib.playback_path(entry.session_id)?.is_none()
            {
                match self.copy(&mut c, &lib, entry, generation) {
                    Err(error @ PlaudError::Library { .. }) => {
                        first_problem.get_or_insert(error);
                    }
                    other => other?,
                }
            }
        }
        self.check_cancelled(generation)?;
        first_problem.map_or(Ok(()), Err)
    }

    pub fn rename(&self, session_id: u32, title: String) -> Result<()> {
        let c = self.lock();
        let result = c
            .library(&self.directory)?
            .rename(session_id, &title, c.private_key()?)?;
        library_edit(result)
    }

    pub fn trash(&self, session_id: u32) -> Result<()> {
        self.lock().library(&self.directory)?.trash(session_id)?;
        Ok(())
    }

    pub fn restore(&self, session_id: u32) -> Result<()> {
        let c = self.lock();
        let result = c
            .library(&self.directory)?
            .restore(session_id, c.private_key()?)?;
        library_edit(result)
    }

    pub fn empty_trash(&self) -> Result<()> {
        self.lock().library(&self.directory)?.empty_trash(None)?;
        Ok(())
    }

    pub fn deletable(&self) -> Result<Vec<u32>> {
        let mut c = self.lock();
        let lib = c.library(&self.directory)?;
        let entries = c.sources()?;
        let plan = lib.plan_cleanup(&entries, library::CleanupRule::default(), c.private_key()?)?;
        Ok(plan.delete.into_iter().map(|e| e.session_id).collect())
    }

    /// Checks every local copy before deleting anything. Returns confirmed IDs in request order.
    pub fn delete_verified_recordings(&self, session_ids: Vec<u32>) -> Result<Vec<u32>> {
        let mut seen = std::collections::BTreeSet::new();
        if session_ids.iter().any(|id| !seen.insert(*id)) {
            return Err(invalid("Select each recording only once."));
        }
        let mut c = self.lock();
        let entries = c.sources()?;
        let lib = c.library(&self.directory)?;
        lib.check_delete(&entries, &session_ids, c.private_key()?, false)?;

        let mut deleted = Vec::new();
        for id in session_ids {
            let result = (|| {
                if !deleted.is_empty() {
                    let entry = c.find(id)?;
                    if !lib.has_verified_copy(id, entry.size, c.private_key()?)? {
                        return Err(invalid("The local copy no longer matches the recording."));
                    }
                }
                c.delete_and_verify(id)
            })();
            if let Err(error) = result {
                if deleted.is_empty() {
                    return Err(error);
                }
                return Err(PlaudError::PartialDeletion {
                    deleted,
                    failed: id,
                    reason: error.to_string(),
                });
            }
            deleted.push(id);
        }
        Ok(deleted)
    }

    pub fn delete_from_device(&self, session_id: u32) -> Result<()> {
        self.delete_verified_recordings(vec![session_id])
            .map(|_| ())
    }

    /// Only after explicit confirmation of the loss of this particular recording.
    pub fn delete_without_copy(&self, session_id: u32, expected_size: u32) -> Result<()> {
        let mut c = self.lock();
        let entry = c.find(session_id)?;
        if entry.size != expected_size {
            return Err(invalid(
                "The recording changed. Review the new size before deleting it.",
            ));
        }
        c.library(&self.directory)?.check_delete(
            &[SourceRecording {
                session_id,
                size: entry.size,
            }],
            &[session_id],
            c.private_key()?,
            true,
        )?;
        c.delete_and_verify(session_id)
    }

    /// Calls the listener on the calling thread, outside the client lock.
    pub fn monitor_live(&self, listener: Box<dyn LiveAudio>) -> Result<()> {
        let generation = self.generation.load(Ordering::SeqCst);
        let (connection, mut decoder) = {
            let mut c = self.lock();
            let decoder = library::LiveDecoder::new(c.private_key()?);
            let d = c.connected()?;
            let super::Recorder::Running { id, .. } = d.recorder else {
                return Err(invalid("Start or resume a recording first."));
            };
            d.session.start_transfer(id, 0, 0)?;
            (d.connection.clone(), decoder)
        };
        let result = (|| loop {
            self.check_cancelled(generation)?;
            let chunk = {
                let mut c = self.lock();
                let d = c.connected()?;
                if !Arc::ptr_eq(&connection, &d.connection) {
                    return Err(PlaudError::Disconnected);
                }
                d.session
                    .next_recording_chunk_cancellable(|| self.check_cancelled(generation).is_err())
            };
            self.check_cancelled(generation)?;
            let Some(chunk) = chunk? else { return Ok(()) };
            let batches =
                decoder
                    .push(chunk.offset, &chunk.data)
                    .map_err(|e| PlaudError::Library {
                        reason: e.to_string(),
                    })?;
            for batch in batches {
                self.check_cancelled(generation)?;
                if !listener.play(batch) {
                    return Ok(());
                }
            }
        })();
        let mut c = self.lock();
        if let Some(d) = c
            .device
            .as_mut()
            .filter(|d| Arc::ptr_eq(&connection, &d.connection))
        {
            let stop = d.session.stop_transfer();
            result?;
            stop?;
            return Ok(());
        }
        result
    }

    pub fn monitor(&self, seconds: u32) -> Result<Vec<u8>> {
        if !(1..=60).contains(&seconds) {
            return Err(invalid("Choose a live preview between 1 and 60 seconds."));
        }
        let generation = self.generation.load(Ordering::SeqCst);
        let mut c = self.lock();
        let key = c.private_key()?.to_vec();
        let d = c.connected()?;
        let super::Recorder::Running { id, .. } = d.recorder else {
            return Err(invalid("Start or resume a recording first."));
        };
        let mut stream = d.session.read_recording(
            RecordingEntry {
                session_id: id,
                size: 0,
            },
            0,
        )?;
        let mut contiguous = wire::LiveChunks::default();
        let mut bytes = Vec::new();
        let mut last = None;
        loop {
            let chunk = stream.next_cancellable(|| self.check_cancelled(generation).is_err());
            self.check_cancelled(generation)?;
            let Some(chunk) = chunk? else { break };
            contiguous.accept(&chunk)?;
            bytes.extend_from_slice(&chunk.data);
            if bytes.len() > 16 * 1024 * 1024 {
                return Err(invalid("The live recording exceeded the preview buffer."));
            }
            if let Some(ogg) =
                library::playable_prefix(&bytes, &key).map_err(|e| PlaudError::Library {
                    reason: e.to_string(),
                })?
            {
                if library::ogg_duration_seconds(&ogg).unwrap_or_default() >= f64::from(seconds) {
                    return Ok(ogg);
                }
                last = Some(ogg);
            }
        }
        last.ok_or_else(|| invalid("No complete audio page arrived."))
    }
}
