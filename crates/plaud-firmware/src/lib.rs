use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::io::{self, Read};
use std::path::Path;

mod renode;

struct ImageFingerprint {
    bytes: u64,
    sha256: String,
}

// The V67585 fingerprint gates a bounded application startup experiment. See docs/firmware.md for provenance.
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
        if fingerprint == REPORTED_170 {
            "The file matches a third-party report for the Note Pro V1.7.0 OTA package (67328). \
             No manufacturer digest or boot profile has been verified for this package."
        } else {
            "No verified Plaud Note Pro release or supported runtime is available."
        }
    }
}

/// Runs an identified Note Pro image locally. An incomplete boot returns an error.
pub fn run(path: &Path) -> Result<(), String> {
    let reason = match fingerprint(path) {
        Ok(image) if (image.bytes, image.sha256.as_str()) == OBSERVED_181 => {
            return renode::note_pro::run(path).map_err(|e| format!("{e} See docs/firmware.md."));
        }
        Ok(image) => {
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
    fn a_reported_update_does_not_enable_execution() {
        let (bytes, digest) = REPORTED_170;
        let mut input = ImageFingerprint {
            bytes,
            sha256: digest.into(),
        };
        assert!(input.rejection_reason().contains("V1.7.0"));
        input.bytes -= 1;
        assert!(!input.rejection_reason().contains("V1.7.0"));
        input.bytes = bytes;
        input.sha256.replace_range(..1, "0");
        assert!(!input.rejection_reason().contains("V1.7.0"));
    }
}
