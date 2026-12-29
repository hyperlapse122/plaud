use std::fs;
use std::path::Path;

use plaud_library::{
    audio_name, clean_title, seal_simulated, sha256, synthetic_ogg, AudioProblem, CleanupRule,
    FileDisposition, FinishResult, KeepReason, Layout, LibraryError, RecordingLibrary,
    RecordingState, SourceRecording,
};
use rsa::pkcs8::{EncodePrivateKey, EncodePublicKey};
use rsa::PrivateKey;
use tempfile::tempdir;

const FIRST: u32 = 1_798_264_800;
const SECOND: u32 = FIRST + 86_400;

fn finish(library: &RecordingLibrary, id: u32, audio: &[u8]) -> FinishResult {
    let size = audio.len() as u32;
    assert_eq!(library.append_chunk(id, size, 0, audio).unwrap(), size);
    library.finish(id, size, &[]).unwrap()
}

#[test]
fn resumes_an_interrupted_download_after_reopening_and_replays_matching_chunks() {
    let folder = tempdir().unwrap();
    let file = synthetic_ogg(2);
    let size = file.len() as u32;
    let library = RecordingLibrary::open(folder.path()).unwrap();
    assert!(library.needs_download(FIRST, size, &[]).unwrap());
    assert_eq!(library.download_offset(FIRST, size).unwrap(), 0);
    assert_eq!(
        library.append_chunk(FIRST, size, 0, &file[..70]).unwrap(),
        70
    );
    assert!(matches!(
        library.finish(FIRST, size, &[]),
        Err(LibraryError::IncompleteDownload { received: 70, .. })
    ));
    drop(library);

    let library = RecordingLibrary::open(folder.path()).unwrap();
    assert_eq!(library.download_offset(FIRST, size).unwrap(), 70);
    assert!(matches!(
        library.append_chunk(FIRST, size, 71, b"x"),
        Err(LibraryError::UnexpectedOffset { .. })
    ));
    assert!(matches!(
        library.append_chunk(FIRST, size, 0, b"x"),
        Err(LibraryError::ChunkMismatch)
    ));
    assert!(matches!(
        library.append_chunk(FIRST, size, 70, &file),
        Err(LibraryError::ChunkTooLong)
    ));
    assert_eq!(
        library.append_chunk(FIRST, size, 0, &file[..100]).unwrap(),
        100
    );
    assert_eq!(
        library
            .append_chunk(FIRST, size, 100, &file[100..])
            .unwrap(),
        size
    );
    let result = library.finish(FIRST, size, &[]).unwrap();
    assert_eq!(result.audio_error, None);
    assert_eq!(result.recording.seconds, Some(2.0));
    assert_eq!(
        fs::read(library.original_path(FIRST).unwrap()).unwrap(),
        file
    );
    assert_eq!(
        fs::read(library.playback_path(FIRST).unwrap().unwrap()).unwrap(),
        file
    );
    assert_eq!(
        RecordingLibrary::open(folder.path())
            .unwrap()
            .list()
            .unwrap(),
        vec![result.recording]
    );
    assert!(!library.needs_download(FIRST, size, &[]).unwrap());
    assert!(library.has_verified_copy(FIRST, size, &[]).unwrap());
}

#[test]
fn isolates_partials_by_advertised_size_and_can_discard_one() {
    let folder = tempdir().unwrap();
    let library = RecordingLibrary::open(folder.path()).unwrap();
    library.append_chunk(FIRST, 70, 0, b"first").unwrap();
    library.append_chunk(FIRST, 90, 0, b"second").unwrap();
    library.discard_partial(FIRST, 70).unwrap();
    library.discard_partial(FIRST, 70).unwrap();
    assert_eq!(library.download_offset(FIRST, 70).unwrap(), 0);
    assert_eq!(library.download_offset(FIRST, 90).unwrap(), 6);
}

#[test]
fn accepts_a_continuation_and_preserves_it_when_the_device_file_shrinks_or_changes() {
    let folder = tempdir().unwrap();
    let library = RecordingLibrary::open(folder.path()).unwrap();
    let grown = synthetic_ogg(2);
    let initial = &grown[..grown.len() - (27 + 50 * 31)];
    assert!(finish(&library, FIRST, initial).audio_error.is_none());
    let playback = library.playback_path(FIRST).unwrap().unwrap();
    assert_ne!(fs::read(&playback).unwrap(), grown);
    let complete = finish(&library, FIRST, &grown);
    assert_eq!(library.playback_path(FIRST).unwrap().unwrap(), playback);
    assert_eq!(fs::read(playback).unwrap(), grown);
    assert!(!folder.path().join(".library-stage.ogg").exists());
    assert_eq!(complete.recording.seconds, Some(2.0));
    let size = grown.len() as u32;
    assert!(matches!(
        library.download_offset(FIRST, size - 1),
        Err(LibraryError::DeviceFileShrank { .. })
    ));

    let other = synthetic_ogg(3);
    let other_size = other.len() as u32;
    library.append_chunk(FIRST, other_size, 0, &other).unwrap();
    assert!(matches!(
        library.finish(FIRST, other_size, &[]),
        Err(LibraryError::RecordingChanged)
    ));
    assert_eq!(
        fs::read(library.playback_path(FIRST).unwrap().unwrap()).unwrap(),
        grown
    );
    assert!(library.has_verified_copy(FIRST, size, &[]).unwrap());
}

#[test]
fn redownloads_damaged_audio_and_keeps_good_playback_when_replacement_fails() {
    let folder = tempdir().unwrap();
    let library = RecordingLibrary::open(folder.path()).unwrap();
    let good = synthetic_ogg(1);
    let size = good.len() as u32;
    let mut damaged = good.clone();
    *damaged.last_mut().unwrap() ^= 1;
    assert!(finish(&library, FIRST, &damaged)
        .audio_error
        .unwrap()
        .contains("checksum"));
    assert!(!library.has_verified_copy(FIRST, size, &[]).unwrap());
    assert!(library.needs_download(FIRST, size, &[]).unwrap());
    assert!(finish(&library, FIRST, &good).audio_error.is_none());

    let original = library.original_path(FIRST).unwrap();
    let audio = library.playback_path(FIRST).unwrap().unwrap();
    fs::remove_file(&original).unwrap();
    library.append_chunk(FIRST, size, 0, &damaged).unwrap();
    assert!(matches!(
        library.finish(FIRST, size, &[]),
        Err(LibraryError::UnplayableReplacement(_))
    ));
    assert!(!original.exists());
    assert_eq!(fs::read(audio).unwrap(), good);
    assert!(finish(&library, FIRST, &good).audio_error.is_none());
    fs::write(&original, &damaged).unwrap();
    assert!(!library.has_verified_copy(FIRST, size, &[]).unwrap());
    assert!(library.needs_download(FIRST, size, &[]).unwrap());
    assert!(finish(&library, FIRST, &good).audio_error.is_none());
}

#[test]
fn retains_an_unplayable_original_until_the_owner_can_open_it() {
    let folder = tempdir().unwrap();
    let library = RecordingLibrary::open(folder.path()).unwrap();
    let private = PrivateKey::new(&mut getrandom::SysRng, 2048).unwrap();
    let key = private.to_pkcs8_der().unwrap();
    let public = private.to_public_key().to_public_key_der().unwrap();
    let ogg = synthetic_ogg(1);
    let good = seal_simulated(&ogg, "simulated-account", public.as_bytes()).unwrap();
    let size = good.len() as u32;
    let mut damaged = good.clone();
    damaged[0x30] ^= 1;
    library.append_chunk(FIRST, size, 0, &damaged).unwrap();
    assert!(matches!(
        library.finish(FIRST, size, key.as_bytes()),
        Err(LibraryError::Audio(AudioProblem::Damaged(_)))
    ));
    assert_eq!(library.download_offset(FIRST, size).unwrap(), 0);
    let result = finish(&library, FIRST, &good);
    assert!(result.audio_error.is_some());
    assert!(result.recording.audio.is_none());
    assert!(!library.has_verified_copy(FIRST, size, &[]).unwrap());
    assert_eq!(
        library.rename(FIRST, "Meeting", &[]).unwrap().result,
        FileDisposition::Unplayable
    );
    assert!(!library.needs_download(FIRST, size, key.as_bytes()).unwrap());
    let result = library.finish(FIRST, size, key.as_bytes()).unwrap();
    assert_eq!(result.recording.title.as_deref(), Some("Meeting"));
    assert_eq!(result.audio_error, None);
    assert_eq!(
        fs::read(library.playback_path(FIRST).unwrap().unwrap()).unwrap(),
        ogg
    );
    assert!(library
        .has_verified_copy(FIRST, size, key.as_bytes())
        .unwrap());
}

#[test]
fn names_organizes_rebuilds_and_protects_existing_files() {
    let folder = tempdir().unwrap();
    let library = RecordingLibrary::open(folder.path()).unwrap();
    let first = synthetic_ogg(1);
    finish(&library, FIRST, &first);
    finish(&library, SECOND, &synthetic_ogg(2));
    assert_eq!(clean_title(" ..// "), None);
    assert_eq!(clean_title("a\0b\\c").as_deref(), Some("a b c"));
    assert_eq!(clean_title("e\u{301}").as_deref(), Some("é"));
    assert_eq!(clean_title(&"가".repeat(99)).unwrap().chars().count(), 60);
    let rename = library.rename(FIRST, "../주간/회의: 1", &[]).unwrap();
    assert_eq!(rename.result, FileDisposition::Done);
    assert_eq!(
        Path::new(&rename.path).file_name().unwrap(),
        audio_name(FIRST, Some("주간 회의 1")).as_str()
    );
    let current = folder.path().join(&rename.path);
    let conflict = current.with_file_name(audio_name(FIRST, Some("Mine")));
    fs::write(&conflict, b"mine").unwrap();
    assert_eq!(
        library.rename(FIRST, "Mine", &[]).unwrap().result,
        FileDisposition::Conflict
    );
    assert_eq!(fs::read(&conflict).unwrap(), b"mine");
    fs::remove_file(&conflict).unwrap();
    let old_day = current.parent().unwrap();
    fs::remove_file(&current).unwrap();
    let foreign = folder.path().join("audio/note.txt");
    fs::write(&foreign, b"mine").unwrap();
    let reorganized = library.organize(Layout::Month, &[]).unwrap();
    assert_eq!(
        reorganized
            .files
            .iter()
            .map(|file| file.result)
            .collect::<Vec<_>>(),
        vec![FileDisposition::Done; 2]
    );
    assert_eq!(reorganized.untracked, vec!["audio/note.txt"]);
    assert!(!old_day.exists());
    assert_eq!(
        fs::read(library.playback_path(FIRST).unwrap().unwrap()).unwrap(),
        first
    );
    library.rename(FIRST, "meeting", &[]).unwrap();
    assert_eq!(
        library.rename(FIRST, "Meeting", &[]).unwrap().result,
        FileDisposition::Done
    );
    assert_eq!(library.layout().unwrap(), Layout::Month);
}

#[test]
fn persists_trash_and_purge_and_restores_playback_without_the_original() {
    let folder = tempdir().unwrap();
    let library = RecordingLibrary::open(folder.path()).unwrap();
    let audio = synthetic_ogg(1);
    let size = audio.len() as u32;
    finish(&library, FIRST, &audio);
    let path = library.playback_path(FIRST).unwrap().unwrap();
    library.trash(FIRST).unwrap();
    assert!(!path.exists());
    assert!(!library.has_verified_copy(FIRST, size, &[]).unwrap());
    assert!(matches!(
        library.download_offset(FIRST, size),
        Err(LibraryError::DeletedHere(FIRST))
    ));

    fs::remove_file(folder.path().join(format!("trash/{FIRST}.bin"))).unwrap();
    fs::write(&path, b"conflict").unwrap();
    assert_eq!(
        library.restore(FIRST, &[]).unwrap().result,
        FileDisposition::Conflict
    );
    assert_eq!(
        library.get(FIRST).unwrap().unwrap().state,
        RecordingState::Trashed
    );
    fs::remove_file(&path).unwrap();
    assert_eq!(
        library.restore(FIRST, &[]).unwrap().result,
        FileDisposition::Done
    );
    assert_eq!(fs::read(&path).unwrap(), audio);
    assert!(!library.has_verified_copy(FIRST, size, &[]).unwrap());
    library.trash(FIRST).unwrap();
    assert_eq!(library.empty_trash(None).unwrap(), vec![FIRST]);
    assert_eq!(
        fs::read_dir(folder.path().join("trash")).unwrap().count(),
        0
    );
    let reopened = RecordingLibrary::open(folder.path()).unwrap();
    assert_eq!(reopened.purge(FIRST).unwrap().state, RecordingState::Purged);
    assert!(!reopened.needs_download(FIRST, size, &[]).unwrap());
    reopened.forget_purged(FIRST).unwrap();
    assert!(reopened.needs_download(FIRST, size, &[]).unwrap());
}

#[test]
fn checks_all_requested_copies_and_applies_retention_before_device_deletion() {
    let folder = tempdir().unwrap();
    let library = RecordingLibrary::open(folder.path()).unwrap();
    let audio = synthetic_ogg(1);
    let size = audio.len() as u32;
    finish(&library, FIRST, &audio);
    finish(&library, SECOND, &audio);
    let first = SourceRecording {
        session_id: FIRST,
        size,
    };
    let second = SourceRecording {
        session_id: SECOND,
        size,
    };
    let available = [first, second];
    let now_unix_seconds = Some(u64::from(SECOND) + 3_600);
    let rule = CleanupRule {
        now_unix_seconds,
        ..CleanupRule::default()
    };
    assert_eq!(
        library.plan_cleanup(&available, rule, &[]).unwrap().delete,
        vec![second, first]
    );
    assert_eq!(
        library
            .plan_cleanup(
                &available,
                CleanupRule {
                    keep_days: 1,
                    ..rule
                },
                &[]
            )
            .unwrap()
            .delete,
        vec![first]
    );
    assert!(library
        .plan_cleanup(
            &available,
            CleanupRule {
                keep_newest: 2,
                ..rule
            },
            &[]
        )
        .unwrap()
        .delete
        .is_empty());
    fs::write(library.playback_path(SECOND).unwrap().unwrap(), b"broken").unwrap();
    assert!(matches!(
        library.check_delete(&available, &[FIRST, SECOND], &[], false),
        Err(LibraryError::NoVerifiedCopy(SECOND))
    ));
    assert_eq!(
        library.plan_cleanup(&available, rule, &[]).unwrap().keep,
        vec![(SECOND, KeepReason::NoVerifiedCopy)]
    );
    assert!(library
        .check_delete(&available, &[FIRST], &[], false)
        .is_ok());
    assert!(library
        .check_delete(&available, &[SECOND], &[], true)
        .is_ok());
    assert!(matches!(
        library.check_delete(&available, &[9], &[], true),
        Err(LibraryError::MissingSourceRecording(9))
    ));
}

#[test]
fn opens_the_legacy_manifest_and_preserves_foreign_originals() {
    let folder = tempdir().unwrap();
    let original = synthetic_ogg(1);
    fs::create_dir_all(folder.path().join("originals")).unwrap();
    fs::write(
        folder.path().join(format!("originals/{FIRST}.bin")),
        &original,
    )
    .unwrap();
    let index = serde_json::json!({
        "version": 1,
        "layout": "day",
        "recordings": {
            FIRST.to_string(): {
                "sessionId": FIRST,
                "size": original.len(),
                "sha256": sha256(&original),
                "title": "Legacy",
                "audio": null,
                "state": "stored"
            }
        }
    });
    fs::write(folder.path().join("library.json"), index.to_string()).unwrap();
    let library = RecordingLibrary::open(folder.path()).unwrap();
    assert_eq!(
        library.get(FIRST).unwrap().unwrap().title.as_deref(),
        Some("Legacy")
    );
    assert!(!library
        .needs_download(FIRST, original.len() as u32, &[])
        .unwrap());
    assert!(library
        .finish(FIRST, original.len() as u32, &[])
        .unwrap()
        .audio_error
        .is_none());
    fs::remove_file(folder.path().join("library.json")).unwrap();

    let mut damaged = original.clone();
    *damaged.last_mut().unwrap() ^= 1;
    library
        .append_chunk(FIRST, damaged.len() as u32, 0, &damaged)
        .unwrap();
    assert!(matches!(
        library.finish(FIRST, damaged.len() as u32, &[]),
        Err(LibraryError::UnplayableReplacement(_))
    ));
    assert_eq!(
        fs::read(library.original_path(FIRST).unwrap()).unwrap(),
        original
    );
}

#[test]
fn two_handles_publish_changes_without_losing_a_recording() {
    let folder = tempdir().unwrap();
    let first = RecordingLibrary::open(folder.path()).unwrap();
    let second = RecordingLibrary::open(folder.path()).unwrap();
    let start = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            start.wait();
            finish(&first, FIRST, &synthetic_ogg(1));
        });
        scope.spawn(|| {
            start.wait();
            finish(&second, SECOND, &synthetic_ogg(2));
        });
    });
    assert_eq!(
        first
            .list()
            .unwrap()
            .into_iter()
            .map(|entry| entry.session_id)
            .collect::<Vec<_>>(),
        vec![FIRST, SECOND]
    );
}

#[cfg(unix)]
#[test]
fn organizing_reports_a_bad_path_and_keeps_going() {
    use std::os::unix::fs::symlink;

    let folder = tempdir().unwrap();
    let library = RecordingLibrary::open(folder.path()).unwrap();
    finish(&library, FIRST, &synthetic_ogg(1));
    finish(&library, SECOND, &synthetic_ogg(2));
    let first = library.playback_path(FIRST).unwrap().unwrap();
    let foreign = folder.path().join("foreign");
    fs::write(&foreign, b"foreign").unwrap();
    fs::remove_file(&first).unwrap();
    symlink(&foreign, &first).unwrap();

    let organized = library.organize(Layout::Flat, &[]).unwrap();
    assert_eq!(organized.files[0].result, FileDisposition::Failed);
    assert_eq!(organized.files[1].result, FileDisposition::Done);
    assert_eq!(fs::read(foreign).unwrap(), b"foreign");
    assert!(fs::symlink_metadata(first).unwrap().is_symlink());
}

#[test]
fn failed_staging_of_a_grown_recording_keeps_the_previous_audio_and_index() {
    let folder = tempdir().unwrap();
    let library = RecordingLibrary::open(folder.path()).unwrap();
    let grown = synthetic_ogg(2);
    let initial = &grown[..grown.len() - (27 + 50 * 31)];
    let previous = finish(&library, FIRST, initial).recording;
    let path = library.playback_path(FIRST).unwrap().unwrap();
    let audio = fs::read(&path).unwrap();
    let size = grown.len() as u32;
    library.append_chunk(FIRST, size, 0, &grown).unwrap();
    let stage = folder.path().join(".library-stage.ogg");
    fs::create_dir(&stage).unwrap();
    assert!(library.finish(FIRST, size, &[]).is_err());
    drop(library);

    assert_eq!(fs::read(&path).unwrap(), audio);
    fs::remove_dir(stage).unwrap();
    let reopened = RecordingLibrary::open(folder.path()).unwrap();
    assert_eq!(reopened.get(FIRST).unwrap(), Some(previous));
    let saved = reopened.finish(FIRST, size, &[]).unwrap();
    assert_eq!(saved.recording.seconds, Some(2.0));
    assert_eq!(fs::read(path).unwrap(), grown);
}

#[test]
fn only_absent_or_shorter_stored_recordings_need_downloading() {
    let folder = tempdir().unwrap();
    let library = RecordingLibrary::open(folder.path()).unwrap();
    let full = synthetic_ogg(2);
    let shorter = synthetic_ogg(1);
    let size = full.len() as u32;
    assert!(shorter.len() < full.len());
    let sessions = [FIRST, SECOND, SECOND + 1, SECOND + 2, SECOND + 3];
    finish(&library, sessions[1], &full);
    for &id in &sessions[2..] {
        finish(&library, id, &shorter);
    }
    library.trash(sessions[3]).unwrap();
    library.trash(sessions[4]).unwrap();
    library.purge(sessions[4]).unwrap();
    let missing = |remote: &[u32]| {
        remote
            .iter()
            .copied()
            .filter(|&id| library.needs_download(id, size, &[]).unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(missing(&sessions), [sessions[0], sessions[2]]);
    assert!(missing(&[]).is_empty());
}

#[test]
fn renames_publish_in_change_order_across_open_handles() {
    let folder = tempdir().unwrap();
    let first = RecordingLibrary::open(folder.path()).unwrap();
    let second = RecordingLibrary::open(folder.path()).unwrap();
    let audio = synthetic_ogg(1);
    finish(&first, FIRST, &audio);
    for (writer, reader, title) in [
        (&first, &second, "one"),
        (&second, &first, "two"),
        (&first, &second, "three"),
    ] {
        assert_eq!(
            writer.rename(FIRST, title, &[]).unwrap().result,
            FileDisposition::Done
        );
        assert_eq!(
            reader.get(FIRST).unwrap().unwrap().title.as_deref(),
            Some(title)
        );
    }
    let reopened = RecordingLibrary::open(folder.path()).unwrap();
    assert_eq!(
        reopened.get(FIRST).unwrap().unwrap().title.as_deref(),
        Some("three")
    );
    let path = reopened.playback_path(FIRST).unwrap().unwrap();
    assert_eq!(
        path.file_name().unwrap(),
        audio_name(FIRST, Some("three")).as_str()
    );
    assert_eq!(fs::read(path).unwrap(), audio);
}

fn check_case_only_rename(root: &Path) {
    let library = RecordingLibrary::open(root).unwrap();
    let audio = synthetic_ogg(1);
    finish(&library, FIRST, &audio);
    for title in ["meeting", "Meeting"] {
        assert_eq!(
            library.rename(FIRST, title, &[]).unwrap().result,
            FileDisposition::Done
        );
    }
    let reopened = RecordingLibrary::open(root).unwrap();
    let path = reopened.playback_path(FIRST).unwrap().unwrap();
    let names: Vec<_> = fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(
        names,
        [std::ffi::OsString::from(audio_name(FIRST, Some("Meeting")))]
    );
    assert_eq!(fs::read(path).unwrap(), audio);
}

#[test]
fn case_only_rename_preserves_bytes_and_directory_spelling() {
    let folder = tempdir().unwrap();
    check_case_only_rename(folder.path());
}

#[cfg(target_os = "macos")]
mod disk_images {
    use super::*;
    use std::io::{ErrorKind, Write};
    use std::process::Command;

    fn with_volume(format: &str, run: impl FnOnce(&Path)) {
        let folder = tempdir().unwrap();
        let image = folder.path().join("library.dmg");
        let mount = folder.path().join("volume");
        assert!(Command::new("hdiutil")
            .args(["create", "-quiet", "-size", "16m", "-fs", format])
            .arg(&image)
            .status()
            .unwrap()
            .success());
        assert!(Command::new("hdiutil")
            .args(["attach", "-quiet", "-nobrowse", "-mountpoint"])
            .arg(&mount)
            .arg(image)
            .status()
            .unwrap()
            .success());
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&mount)));
        assert!(Command::new("hdiutil")
            .args(["detach", "-quiet"])
            .arg(mount)
            .status()
            .unwrap()
            .success());
        if let Err(error) = result {
            std::panic::resume_unwind(error);
        }
    }

    #[test]
    #[ignore = "mounts temporary macOS disk images"]
    fn case_only_rename_on_both_volume_types() {
        for (format, ignores_case) in [("Case-sensitive HFS+", false), ("HFS+", true)] {
            with_volume(format, |root| {
                fs::create_dir(root.join("library")).unwrap();
                assert_eq!(root.join("Library").exists(), ignores_case);
                check_case_only_rename(&root.join("library"));
            });
        }
    }

    #[test]
    #[ignore = "mounts a temporary macOS disk image"]
    fn full_volume_preserves_previous_recording_until_retry() {
        with_volume("HFS+", |root| {
            let library = RecordingLibrary::open(root).unwrap();
            let grown = synthetic_ogg(200);
            let initial = &grown[..grown.len() - (27 + 50 * 31)];
            let previous = finish(&library, FIRST, initial).recording;
            let path = library.playback_path(FIRST).unwrap().unwrap();
            let audio = fs::read(&path).unwrap();
            let size = grown.len() as u32;
            library.append_chunk(FIRST, size, 0, &grown).unwrap();

            // Bound the filler even if the image was mounted incorrectly.
            let filler = root.join("filler");
            let mut file = fs::File::create(&filler).unwrap();
            let block = [0u8; 65536];
            let error = (0..=256)
                .try_for_each(|_| file.write_all(&block))
                .unwrap_err();
            assert_eq!(error.kind(), ErrorKind::StorageFull);
            assert!(matches!(library.finish(FIRST, size, &[]),
                Err(LibraryError::Io(error)) if error.kind() == ErrorKind::StorageFull));
            assert_eq!(fs::read(&path).unwrap(), audio);
            assert_eq!(
                fs::read(library.original_path(FIRST).unwrap()).unwrap(),
                initial
            );
            // Truncate before unlinking so HFS+ releases the blocks even if
            // another process still has the temporary file open.
            file.set_len(0).unwrap();
            file.sync_all().unwrap();
            drop(file);
            fs::remove_file(filler).unwrap();
            let reopened = RecordingLibrary::open(root).unwrap();
            assert_eq!(reopened.get(FIRST).unwrap(), Some(previous));
            assert_eq!(reopened.finish(FIRST, size, &[]).unwrap().audio_error, None);
            assert_eq!(fs::read(path).unwrap(), grown);
        });
    }
}
