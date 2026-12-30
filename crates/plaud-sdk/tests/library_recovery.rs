use plaud_library::{synthetic_ogg, LibraryError, RecordingLibrary, SourceRecording};

#[test]
fn corrupt_resumed_copy_is_never_deletable_until_replaced() {
    let folder = tempfile::tempdir().unwrap();
    let file = synthetic_ogg(2);
    let size = file.len() as u32;
    let id = 1_798_264_800;
    let source = [SourceRecording {
        session_id: id,
        size,
    }];
    let lib = RecordingLibrary::open(folder.path()).unwrap();
    let split = file.len() / 2;
    let mut first = file[..split].to_vec();
    first[split - 1] ^= 1;
    lib.append_chunk(id, size, 0, &first).unwrap();
    assert!(matches!(
        lib.check_delete(&source, &[id], &[], false),
        Err(LibraryError::NoVerifiedCopy(_))
    ));
    drop(lib);

    let lib = RecordingLibrary::open(folder.path()).unwrap();
    assert_eq!(lib.download_offset(id, size).unwrap(), split as u32);
    lib.append_chunk(id, size, split as u32, &file[split..])
        .unwrap();
    let result = lib.finish(id, size, &[]);
    assert!(result.is_err() || result.unwrap().audio_error.is_some());
    assert!(matches!(
        lib.check_delete(&source, &[id], &[], false),
        Err(LibraryError::NoVerifiedCopy(_))
    ));
    assert!(lib.needs_download(id, size, &[]).unwrap());
    lib.append_chunk(id, size, 0, &file).unwrap();
    assert!(lib.finish(id, size, &[]).unwrap().audio_error.is_none());
    assert!(lib.check_delete(&source, &[id], &[], false).is_ok());
}
