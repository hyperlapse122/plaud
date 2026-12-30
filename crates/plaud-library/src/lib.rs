#![forbid(unsafe_code)]

mod audio;
mod library;
mod ogg;
mod storage;

pub use audio::{
    apply_audio_cipher, audio_problem, crc16, decrypt_audio, is_encrypted_audio,
    parse_audio_header, playable_prefix, seal_simulated, AudioHeader, AudioProblem, LiveDecoder,
    SimulatedRecordingSeal, AUDIO_HEADER_SIZE, AUDIO_MAGIC,
};
pub use library::{
    audio_name, clean_title, sha256, CleanupRule, DeletePlan, FileDisposition, FileResult,
    FinishResult, KeepReason, Layout, LibraryError, OrganizeResult, RecordingLibrary,
    RecordingState, SourceRecording, StoredRecording,
};
pub use ogg::{
    check_ogg, encode_ogg_opus, ogg_duration_seconds, playback_ogg, synthetic_ogg,
    synthetic_ogg_packets, OggError,
};
