use plaud_firmware::Recorder;
use std::fs;
use std::path::Path;

fn failure(path: &Path) -> String {
    let error = Recorder::boot(path, Default::default())
        .err()
        .expect("firmware must be rejected");
    assert!(error.contains("docs/firmware.md"), "{error}");
    error
}

#[test]
fn rejects_a_missing_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing.bin");

    let error = failure(&path);
    assert!(error.contains("missing.bin"), "{error}");
    assert!(error.contains("does not exist"), "{error}");
}

#[test]
fn rejects_a_directory() {
    let dir = tempfile::tempdir().unwrap();

    let error = failure(dir.path());
    assert!(error.contains("Pass a regular file"), "{error}");
}

#[test]
fn rejects_an_empty_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("empty.bin");
    fs::write(&path, []).unwrap();

    let error = failure(&path);
    assert!(error.contains("File is empty"), "{error}");
}

#[test]
fn fingerprints_unverified_bytes_without_running_them() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("PN0300-V67585.bin");
    fs::write(&path, b"abc").unwrap();

    let error = failure(&path);
    assert!(error.contains("Unverified Plaud firmware file"), "{error}");
    assert!(error.contains("3 bytes"), "{error}");
    assert!(
        error.contains("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"),
        "{error}"
    );
    assert!(error.contains("supported runtime"), "{error}");
    assert_eq!(fs::read(&path).unwrap(), b"abc");
}

#[cfg(unix)]
#[test]
fn rejects_a_socket() {
    use std::os::unix::net::UnixListener;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sock");
    let _listener = UnixListener::bind(&path).unwrap();

    let error = failure(&path);
    assert!(error.contains("Pass a regular file"), "{error}");
}
