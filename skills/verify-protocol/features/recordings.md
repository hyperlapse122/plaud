# Recording library

Run `cargo test --locked -p plaud-library`. Use synthetic recording fixtures.

Check the header, file ranges, Ogg page checksums, duration, and the selected playback stream where the suite has assertions. After an interrupted download, compare the partial file length with the next request's offset. Check that a damaged or incomplete copy cannot authorize deletion from the recorder. For library changes, keep the original and the local metadata in the comparison.

Verify audio playback separately on each native player using [verify](../../verify/SKILL.md).
