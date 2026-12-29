use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::io::{self, Read};
use std::path::Path;

mod renode;

// Populate only after the source, board and digest have been independently verified.
const PROFILES: &[renode::Profile] = &[];

struct ImageFingerprint {
    bytes: u64,
    sha256: String,
}

/// Checks a local firmware input before execution. No Plaud release is currently supported.
pub fn run(path: &Path) -> Result<(), String> {
    let reason = match fingerprint(path) {
        Ok(image) => {
            if let Some(profile) = PROFILES
                .iter()
                .find(|p| p.bytes == image.bytes && p.sha256 == image.sha256)
            {
                return renode::run_verified(path, profile)
                    .map_err(|e| format!("{e} See docs/firmware.md."));
            }
            format!(
                "Unverified Plaud firmware file {path:?} ({} bytes, SHA-256 {}). \
                 No verified Plaud Note Pro release or supported runtime is available.",
                image.bytes, image.sha256
            )
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            format!("Firmware file {path:?} does not exist.")
        }
        Err(error) => format!("Cannot use firmware file {path:?}. {error}."),
    };
    Err(format!("{reason} See docs/firmware.md."))
}

fn fingerprint(path: &Path) -> io::Result<ImageFingerprint> {
    check_file(&fs::metadata(path)?)?;

    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // The path could be replaced by a named pipe before open.
        options.custom_flags(libc::O_NONBLOCK);
    }

    let file = options.open(path)?;
    let initial = file.metadata()?;
    check_file(&initial)?;

    let mut hash = Sha256::new();
    let mut reader = file.take(initial.len());
    let bytes = io::copy(&mut reader, &mut hash)?;
    let final_metadata = reader.get_ref().metadata()?;
    if bytes != initial.len()
        || final_metadata.len() != initial.len()
        || final_metadata.modified().ok() != initial.modified().ok()
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "File changed while it was being read",
        ));
    }

    Ok(ImageFingerprint {
        bytes,
        sha256: format!("{:x}", hash.finalize()),
    })
}

fn check_file(metadata: &fs::Metadata) -> io::Result<()> {
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Pass a regular file",
        ));
    }
    if metadata.len() == 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "File is empty"));
    }
    Ok(())
}
