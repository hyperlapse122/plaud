use std::iter::FusedIterator;

use crate::{Error, RecordingChunk, RecordingEntry, Session};

/// Completion or drop clears local transfer state and requests a stop on the device.
pub struct RecordingTransfer<'a> {
    session: &'a mut Session,
    finished: bool,
}

impl Session {
    pub fn read_recording(
        &mut self,
        recording: RecordingEntry,
        start_offset: u32,
    ) -> Result<RecordingTransfer<'_>, Error> {
        self.start_transfer(recording.session_id, start_offset, recording.size)?;
        Ok(RecordingTransfer {
            session: self,
            finished: false,
        })
    }

    /// Reads contiguous chunks from offset zero for an incremental audio decoder.
    /// Set the entry's size to zero to follow a growing recording.
    pub fn stream_recording(
        &mut self,
        recording: RecordingEntry,
    ) -> Result<LiveRecording<'_>, Error> {
        Ok(LiveRecording {
            transfer: self.read_recording(recording, 0)?,
            chunks: LiveChunks::default(),
        })
    }
}

impl RecordingTransfer<'_> {
    pub fn next_cancellable(
        &mut self,
        cancelled: impl FnMut() -> bool,
    ) -> Result<Option<RecordingChunk>, Error> {
        if self.finished {
            return Ok(None);
        }
        let result = self.session.next_recording_chunk_cancellable(cancelled);
        self.finished = !matches!(result, Ok(Some(_)));
        result
    }

    pub fn stop(&mut self) -> Result<(), Error> {
        if std::mem::replace(&mut self.finished, true) {
            return Ok(());
        }
        self.session.stop_transfer()
    }
}

impl Iterator for RecordingTransfer<'_> {
    type Item = Result<RecordingChunk, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.finished {
            return None;
        }
        match self.session.next_recording_chunk() {
            Ok(Some(chunk)) => Some(Ok(chunk)),
            result => {
                self.finished = true;
                result.transpose()
            }
        }
    }
}

impl FusedIterator for RecordingTransfer<'_> {}

impl Drop for RecordingTransfer<'_> {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

/// Validates chunk boundaries when a caller manages transfer and decoding in separate calls.
#[derive(Default)]
pub struct LiveChunks {
    next_offset: u32,
}

impl LiveChunks {
    pub fn accept(&mut self, chunk: &RecordingChunk) -> Result<(), Error> {
        if chunk.offset != self.next_offset || chunk.data.is_empty() {
            return Err(Error::NoncontiguousRecording);
        }
        self.next_offset = u32::try_from(chunk.data.len())
            .ok()
            .and_then(|length| self.next_offset.checked_add(length))
            .ok_or(Error::NoncontiguousRecording)?;
        Ok(())
    }
}

pub struct LiveRecording<'a> {
    transfer: RecordingTransfer<'a>,
    chunks: LiveChunks,
}

impl LiveRecording<'_> {
    pub fn stop(&mut self) -> Result<(), Error> {
        self.transfer.stop()
    }
}

impl Iterator for LiveRecording<'_> {
    type Item = Result<RecordingChunk, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        let chunk = match self.transfer.next()? {
            Ok(chunk) => chunk,
            Err(error) => return Some(Err(error)),
        };
        if let Err(error) = self.chunks.accept(&chunk) {
            let _ = self.stop();
            return Some(Err(error));
        }
        Some(Ok(chunk))
    }
}

impl FusedIterator for LiveRecording<'_> {}
