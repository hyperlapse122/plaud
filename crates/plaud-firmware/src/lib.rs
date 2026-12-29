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

// An owner report can help identify an update, but cannot authorize its execution.
// The source and the limits of this observation are in docs/firmware.md.
const REPORTED_170: (u64, &str) = (
    7_632_016,
    "493afef5c7efe30fefd26c686e4537493ec652001eb8174e8082cf3aceb23a2e",
);

impl ImageFingerprint {
    fn rejection_reason(&self) -> &'static str {
        if (self.bytes, self.sha256.as_str()) == REPORTED_170 {
            "The file matches a third-party report for the Note Pro V1.7.0 OTA package (67328). \
             No manufacturer digest or boot profile has been verified for this package."
        } else {
            "No verified Plaud Note Pro release or supported runtime is available."
        }
    }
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
                "Unverified Plaud firmware file {path:?} ({} bytes, SHA-256 {}). {}",
                image.bytes,
                image.sha256,
                image.rejection_reason()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reported_package_requires_both_fields_and_grants_no_execution_profile() {
        let (bytes, sha256) = REPORTED_170;
        let mut input = ImageFingerprint {
            bytes,
            sha256: sha256.into(),
        };
        assert!(input.rejection_reason().contains("V1.7.0"));
        assert!(!PROFILES
            .iter()
            .any(|profile| (profile.bytes, profile.sha256) == REPORTED_170));
        input.bytes -= 1;
        assert!(!input.rejection_reason().contains("V1.7.0"));
        input.bytes = bytes;
        input.sha256.replace_range(..1, "0");
        assert!(!input.rejection_reason().contains("V1.7.0"));
    }
}
