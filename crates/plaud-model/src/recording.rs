use std::sync::Arc;

use plaud_library::{
    seal_simulated, synthetic_ogg, synthetic_ogg_packets, SimulatedRecordingSeal, AUDIO_HEADER_SIZE,
};

use crate::config::MAX_SECONDS;

const PACKETS_PER_SECOND: u32 = 50;
const OGG_HEADER_PAGES: usize = 2;

pub(crate) struct Recording {
    pub(crate) session_id: u32,
    pub(crate) running_since: Option<u64>,
    pub(crate) recorded_ms: u64,
    pub(crate) live: Option<LiveFile>,
}

impl Recording {
    pub(crate) fn duration_ms(&self, now: u64) -> u64 {
        self.recorded_ms.saturating_add(
            self.running_since
                .map_or(0, |start| now.saturating_sub(start)),
        )
    }

    pub(crate) fn position(&self, now: u64) -> u32 {
        // The status field counts raw audio bytes in the original model.
        (self.duration_ms(now).saturating_add(10) / 20)
            .saturating_mul(30)
            .min(u64::from(u32::MAX)) as u32
    }

    pub(crate) fn finish(self, now: u64) -> FinishedRecording {
        let duration_ms = self.duration_ms(now);
        let file = self
            .live
            .map(|live| Arc::from(live.seal.seal(&audio(duration_ms))));
        FinishedRecording { duration_ms, file }
    }
}

pub(crate) struct FinishedRecording {
    duration_ms: u64,
    pub(crate) file: Option<Arc<[u8]>>,
}

impl FinishedRecording {
    pub(crate) fn new(duration_ms: u64) -> Self {
        Self {
            duration_ms,
            file: None,
        }
    }

    pub(crate) fn prepare(&mut self, account: &str, key_der: &[u8]) -> Result<&Arc<[u8]>, String> {
        if self.file.is_none() {
            self.file = Some(seal_simulated(&audio(self.duration_ms), account, key_der)?.into());
        }
        Ok(self.file.as_ref().unwrap())
    }
}

pub(crate) struct LiveFile {
    seal: SimulatedRecordingSeal,
    ahead: Vec<u8>,
    page_ends: Vec<usize>,
}

impl LiveFile {
    pub(crate) fn new(account: &str, key_der: &[u8]) -> Result<Self, String> {
        Ok(Self {
            seal: SimulatedRecordingSeal::new(account, key_der)?,
            ahead: Vec::new(),
            page_ends: Vec::new(),
        })
    }

    pub(crate) fn read(&mut self, duration_ms: u64) -> &[u8] {
        // The current last page may still change. Encrypt ahead and send only complete earlier pages.
        let visible = ((audio_packets(duration_ms) - 1) / PACKETS_PER_SECOND) as usize;
        let index = OGG_HEADER_PAGES + visible - 1;
        if index >= self.page_ends.len().saturating_sub(1) {
            let ahead_seconds = (visible as u32 * 2 + 1).clamp(16, MAX_SECONDS);
            let plain = synthetic_ogg(ahead_seconds);
            self.page_ends.clear();
            let mut body = plain.as_slice();
            while let Some(&segments) = body.get(26) {
                let data_start = 27 + usize::from(segments);
                let data_size: usize = body[27..data_start]
                    .iter()
                    .map(|&size| usize::from(size))
                    .sum();
                body = &body[data_start + data_size..];
                self.page_ends
                    .push(AUDIO_HEADER_SIZE + plain.len() - body.len());
            }
            self.ahead = self.seal.seal(&plain);
        }
        &self.ahead[..self.page_ends[index]]
    }
}

fn audio_packets(duration_ms: u64) -> u32 {
    (duration_ms.saturating_add(10) / 20).clamp(1, u64::from(MAX_SECONDS * PACKETS_PER_SECOND))
        as u32
}

fn audio(duration_ms: u64) -> Vec<u8> {
    let packets = audio_packets(duration_ms);
    if packets.is_multiple_of(PACKETS_PER_SECOND) {
        synthetic_ogg(packets / PACKETS_PER_SECOND)
    } else {
        synthetic_ogg_packets(packets)
    }
}

pub(crate) struct Transfer {
    pub(crate) session_id: u32,
    pub(crate) offset: usize,
    pub(crate) end: Option<usize>,
    pub(crate) source: TransferSource,
}

pub(crate) enum TransferSource {
    Finished(Arc<[u8]>),
    Live,
}
