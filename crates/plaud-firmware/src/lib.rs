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

// OTA fingerprints identify updates only. See docs/firmware.md for provenance.
const OBSERVED_181: (u64, &str) = (
    7_641_888,
    "3edbafceb83f395bd202a13530b3ebbac2f41da7b03b58db1ac6377a01a6569c",
);
const REPORTED_170: (u64, &str) = (
    7_632_016,
    "493afef5c7efe30fefd26c686e4537493ec652001eb8174e8082cf3aceb23a2e",
);

impl ImageFingerprint {
    fn rejection_reason(&self) -> &'static str {
        let fingerprint = (self.bytes, self.sha256.as_str());
        if fingerprint == OBSERVED_181 {
            "The file matches the observed Note Pro V1.8.1 OTA package (V67585). \
             Boot stopped before loading. There is no verified board or boot profile for this update."
        } else if fingerprint == REPORTED_170 {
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
    fn ota_identification_requires_both_fields_and_grants_no_execution_profile() {
        for (fingerprint, label) in [(REPORTED_170, "V1.7.0"), (OBSERVED_181, "V67585")] {
            let (bytes, sha256) = fingerprint;
            let mut input = ImageFingerprint {
                bytes,
                sha256: sha256.into(),
            };
            assert!(input.rejection_reason().contains(label));
            assert!(!PROFILES
                .iter()
                .any(|profile| (profile.bytes, profile.sha256) == fingerprint));
            input.bytes -= 1;
            assert!(!input.rejection_reason().contains(label));
            input.bytes = bytes;
            input.sha256.replace_range(..1, "0");
            assert!(!input.rejection_reason().contains(label));
        }
    }
}
