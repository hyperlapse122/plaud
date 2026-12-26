# Recording files

A recording is an encrypted Ogg Opus file with a header of 512 bytes. This document is unofficial.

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

The recording library verifies the checksums of every page before extracting the first stream for new playback copies. The original remains unchanged. A previously verified full multi-stream copy can still pass byte verification. This does not guarantee that a native player supports that container. Test playback separately on the target device.
