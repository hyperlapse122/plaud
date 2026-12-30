# Recording files

A recording is an encrypted Ogg Opus file with a 512-byte header. This unofficial format reference describes the layout used by [plaud-library](../crates/plaud-library). See the [historical verification](verification-results.md) for the observed device and playback limits.

## Header

| Offset | Type      | Meaning                                                                    |
| ------ | --------- | -------------------------------------------------------------------------- |
| 0x00   | 8 bytes   | `PLAUD.AI`                                                                 |
| 0x08   | u16       | Version, 1                                                                 |
| 0x0A   | u16       | Size of the header, 512                                                    |
| 0x0C   | u32       | CRC-16/CCITT-FALSE of the bytes 0x10 to 0x1FF                              |
| 0x10   | 32 bytes  | Account id                                                                 |
| 0x80   | u32       | First block counter of the cipher                                          |
| 0x84   | 12 bytes  | Nonce                                                                      |
| 0x90   | u32       | Segment size. 0 means that the audio is one stream                         |
| 0x100  | 256 bytes | Audio key, encrypted with the public key of the account (RSA, PKCS#1 v1.5) |

All integers are little-endian.

## Decrypt the audio

1. Decrypt the audio key with the private key of the account. The key has 32 bytes.
2. Decrypt the bytes after the header with ChaCha20, the nonce and the block counter. If the segment size is not 0, start again at the first block counter for each segment.

The cipher does not detect a damaged file. Check the CRC of the header and the checksum of each Ogg page.

## Audio

The Ogg file has mono Opus audio in packets of 20 ms. It can have a second stream without audio, and page numbers can have gaps after a pause. The length of the recording is the last granule position of the first stream, divided by 48000.

When building a playback copy, the library checks every page before extracting the first audio stream and preserves the encrypted original. The legacy library also recognized previously verified full multi-stream copies. Native player support for those copies remains unverified. Test playback on the target platform.

## Local copies

The SDK exposes download progress, cancellation, and the number of partial bytes retained for a recording. A resumed transfer starts at the retained offset. Use the returned playback path for the verified local copy. Local trash and recorder deletion are separate operations. See the [migration ledger](migration/coverage.md) for legacy file behavior and test gaps.

A rename or restore can succeed without a playable file. The title and original remain available even when the current identity cannot open the audio. Check `playbackPath` before offering playback. Conflicts, missing files and failed writes surface as library errors. Automatic sync skips trashed and purged copies. If an unrelated, larger file has the same session ID as a playable local recording, sync preserves the old bytes and excludes the new device copy from verified cleanup.
