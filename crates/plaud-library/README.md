# Plaud recording library

Open an app-private directory with `RecordingLibrary::open(root)`. The transport
owns the device connection and supplies a `u32` session ID and advertised file
size for each recording.

1. Call `get(session_id)` to check for a local trash or purge tombstone.
2. Call `needs_download(session_id, size, private_key_der)` to check whether the
   source bytes are needed. Call `download_offset(session_id, size)` for the
   first byte still needed.
3. Call `append_chunk(session_id, size, offset, bytes)` for each chunk. Use its
   returned offset to request more data.
4. To pause or cancel, stop passing chunks. Reopen the library and call
   `download_offset` to resume. Use `discard_partial(session_id, size)` when
   the caller wants to discard the saved prefix.
5. Call `finish(session_id, size, private_key_der)` when the offset reaches the
   advertised size. You can also call it when `needs_download` returns false
   to recover missing audio or try the current owner's key again. Read
   `FinishResult::audio_error` if the original was saved without playable audio.

Pass the owner's RSA private key as PKCS#8 or PKCS#1 DER. Plain Ogg Opus needs
no key. The library does not persist the key. Call `list()`, `get(session_id)`,
and `playback_path(session_id)` to read the index and locate audio.

Before deleting from the device, refresh the device listing and check its
advertised size with `has_verified_copy(session_id, size, private_key_der)`.
The check requires an intact original and matching playable audio. Use
`plan_cleanup` to apply retention by age and count, or `check_delete` to
preflight a batch. The caller sends deletion commands and confirms the device
no longer lists each recording. Serialize device deletion with actions that
could remove the local copy.

Use `rename(session_id, title, private_key_der)`, `trash(session_id)`,
`restore(session_id, private_key_der)`, and `purge(session_id)` for local
changes. `forget_purged(session_id)` lets a later transfer download a purged
recording again. `organize(layout, private_key_der)` moves audio or rebuilds
missing playback files.

Use `synthetic_ogg(seconds)` to make mono, 20 ms Opus silence for tests.
`seal_simulated(ogg, account_id, public_key_der)` wraps it in the device file
format using an RSA public key in SubjectPublicKeyInfo or PKCS#1 DER.
Reuse a `SimulatedRecordingSeal` with `synthetic_ogg_packets(packets)` when
an emulated recording grows. Send only audio pages that will remain the same
after the recording ends.

Call `playable_prefix(downloaded, private_key_der)` for live playback. Pass a
cumulative prefix starting at byte zero. The function checks each complete
Ogg page and returns a playable snapshot when it has audio. It skips the trailing
incomplete page. Each call processes the supplied prefix again.

The library uses the version 1 `library.json` index, `originals/`, `audio/`,
and `trash/`. It syncs each accepted chunk to storage and recovers pending file
changes when the directory next opens. Finish and verification read complete
recordings into memory. Ogg validation checks every page checksum and checks Opus
headers, packet boundaries, and timing. Native decoding is the player's job.
