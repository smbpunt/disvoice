//! Where the DeepFilterNet 3 model comes from: the binary itself
//! (`embedded-model` feature), or the resources of `Disvoice.app`, whose
//! binary, built for two architectures, would otherwise carry it twice. Same
//! file in both cases. Read on the thread of the reducer (see `hosted`).

use df::tract::DfParams;

use crate::audio::AudioError;

#[cfg(all(not(feature = "embedded-model"), not(target_os = "macos")))]
compile_error!("only `Disvoice.app` ships the model apart: enable `embedded-model`");

/// The model embedded in the binary.
#[cfg(feature = "embedded-model")]
pub(super) fn load() -> Result<DfParams, AudioError> {
    Ok(DfParams::default())
}

/// The model of the running `Disvoice.app`, found from where it was started:
/// moved since, it is not found until the next start.
#[cfg(not(feature = "embedded-model"))]
pub(super) fn load() -> Result<DfParams, AudioError> {
    // The real binary, not a link to it.
    let binary = std::env::current_exe()
        .and_then(std::fs::canonicalize)
        .map_err(AudioError::denoise)?;
    bundle::read(&bundle::model_of(&binary))
}

#[cfg(any(test, not(feature = "embedded-model")))]
pub(super) mod bundle {
    use std::path::{Path, PathBuf};

    use super::{AudioError, DfParams};

    /// Name of the model, in libDF and in `Contents/Resources`, where
    /// `scripts/bundle-macos.sh` copies it.
    const MODEL_FILE: &str = "DeepFilterNet3_onnx.tar.gz";

    /// Model shipped with `binary`, `<app>/Contents/MacOS/<name>`.
    pub(in crate::audio::denoise) fn model_of(binary: &Path) -> PathBuf {
        let contents = binary.parent().and_then(Path::parent);
        contents
            .unwrap_or(Path::new(""))
            .join("Resources")
            .join(MODEL_FILE)
    }

    /// Reads a model file. A damaged one is an error here, or a panic of
    /// libDF further on, which the thread of the reducer contains.
    pub(in crate::audio::denoise) fn read(file: &Path) -> Result<DfParams, AudioError> {
        DfParams::new(file.to_path_buf())
            .map_err(|error| AudioError::denoise(format!("{}: {error:#}", file.display())))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn the_model_is_in_the_resources_of_the_application() {
        assert_eq!(
            bundle::model_of(Path::new(
                "/Applications/Disvoice.app/Contents/MacOS/disvoice"
            )),
            Path::new("/Applications/Disvoice.app/Contents/Resources/DeepFilterNet3_onnx.tar.gz")
        );
    }

    /// The file `Disvoice.app` ships gives the same sound as the embedded
    /// model, bit for bit. On macOS only, the one place where it ships.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_shipped_file_sounds_exactly_like_the_embedded_model() {
        use crate::audio::BLOCK_SAMPLES;
        use crate::audio::denoise::DeepFilter;
        use crate::audio::test_signals::white_noise;

        let script = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/deepfilter-model.sh"
        );
        let found = std::process::Command::new(script).output().unwrap();
        assert!(found.status.success(), "{found:?}");
        let file = String::from_utf8(found.stdout).unwrap();

        let shipped = bundle::read(Path::new(file.trim_end())).unwrap();
        let mut shipped = DeepFilter::with_model(shipped).unwrap();
        let mut embedded = DeepFilter::with_model(load().unwrap()).unwrap();
        // Loud then faint, so that the model takes several of its paths.
        let mut noise = white_noise(0.2, 2 * 48_000, 11);
        noise.extend(white_noise(1e-3, 48_000, 12));
        for chunk in noise.as_chunks::<BLOCK_SAMPLES>().0 {
            let (mut one, mut other) = (*chunk, *chunk);
            shipped.process(&mut one);
            embedded.process(&mut other);
            assert_eq!(one.map(f32::to_bits), other.map(f32::to_bits));
        }
    }
}
