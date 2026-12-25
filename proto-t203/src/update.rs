//! Measure 4: `yt-dlp` updated by us. The nightly archive is accepted only
//! with a good signature of the pinned key on the sums, a good sum, and a new
//! version that really runs. Anything else leaves the current one in place.

use std::fs;
use std::io::{Cursor, Read};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail, ensure};
use pgp::composed::{Deserializable, DetachedSignature, SignedPublicKey};
use pgp::types::KeyDetails;
use sha2::{Digest, Sha256};

const REPOSITORY: &str = "https://github.com/yt-dlp/yt-dlp-nightly-builds/releases";
const KEY: &str = include_str!("yt-dlp-signing-key.asc");
/// Checked by hand against <https://github.com/yt-dlp/yt-dlp/blob/master/public.key>.
const FINGERPRINT: &str = "ac0cbbe6848d6a873464af4e57cf65933b5a7581";
const SUMS: &str = "SHA2-256SUMS";
const SIGNATURE: &str = "SHA2-256SUMS.sig";
const ARCHIVE_LIMIT: u64 = 120 << 20;
const UNPACKED_LIMIT: u64 = 400 << 20;

pub const ARCHIVE: &str = if cfg!(target_os = "macos") {
    "yt-dlp_macos.zip"
} else if cfg!(target_arch = "aarch64") {
    "yt-dlp_musllinux_aarch64.zip"
} else {
    "yt-dlp_musllinux.zip"
};

pub trait Releases {
    fn latest(&self) -> Result<String>;
    fn file(&self, version: &str, name: &str, limit: u64) -> Result<Vec<u8>>;
}

pub struct GitHub(ureq::Agent);

impl GitHub {
    pub fn new() -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(600)))
            .https_only(true)
            .max_redirects_will_error(false)
            .build();
        // An error means that one is installed already.
        let _ = rustls::crypto::ring::default_provider().install_default();
        Self(config.into())
    }
}

impl Releases for GitHub {
    /// By the redirection of the page: the API is limited to 60 requests per hour.
    fn latest(&self) -> Result<String> {
        let answer = self
            .0
            .get(format!("{REPOSITORY}/latest"))
            .config()
            .max_redirects(0)
            .build()
            .call()?;
        let to = answer
            .headers()
            .get("location")
            .context("no redirection")?
            .to_str()?;
        Ok(to.rsplit('/').next().unwrap_or_default().into())
    }
    fn file(&self, version: &str, name: &str, limit: u64) -> Result<Vec<u8>> {
        let mut answer = self
            .0
            .get(format!("{REPOSITORY}/download/{version}/{name}"))
            .call()?;
        Ok(answer.body_mut().with_config().limit(limit).read_to_vec()?)
    }
}

/// `2026.12.22.232701`: digits and points only, so also safe in a path.
fn numbers(version: &str) -> Result<Vec<u64>> {
    ensure!((8..=24).contains(&version.len()), "version refused");
    version
        .split('.')
        .map(|part| part.parse().context("version refused"))
        .collect()
}

pub fn check_signature(sums: &[u8], signature: &[u8]) -> Result<()> {
    let (key, _) = SignedPublicKey::from_string(KEY)?;
    ensure!(
        key.fingerprint()
            .to_string()
            .eq_ignore_ascii_case(FINGERPRINT),
        "wrong pinned key"
    );
    let signature =
        DetachedSignature::from_bytes(Cursor::new(signature)).context("signature unreadable")?;
    signature.verify(&key, sums).context("signature refused")
}

fn check_sum(sums: &[u8], archive: &[u8]) -> Result<()> {
    let sums = std::str::from_utf8(sums)?;
    let expected = sums
        .lines()
        .filter_map(|l| l.split_once("  "))
        .find(|(_, name)| *name == ARCHIVE)
        .context("no sum for this archive")?
        .0;
    let found: String = Sha256::digest(archive)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    ensure!(expected == found, "wrong sum");
    Ok(())
}

fn unpack(archive: &[u8], to: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(Cursor::new(archive))?;
    ensure!(zip.len() < 2000, "too many files");
    let mut left = UNPACKED_LIMIT;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        let path = to.join(entry.enclosed_name().context("path refused")?);
        if entry.is_dir() {
            fs::create_dir_all(&path)?;
            continue;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        if entry.is_symlink() {
            // The macOS archive has some, inside `_internal`.
            let mut target = String::new();
            entry.by_ref().take(300).read_to_string(&mut target)?;
            ensure!(
                !target.starts_with('/') && !target.contains(".."),
                "link refused"
            );
            symlink(target, &path)?;
            continue;
        }
        let mode = entry.unix_mode().unwrap_or(0o644) & 0o755;
        let mut file = fs::File::create(&path)?;
        let written = std::io::copy(&mut entry.by_ref().take(left + 1), &mut file)?;
        left = left
            .checked_sub(written)
            .context("too large once unpacked")?;
        fs::set_permissions(&path, fs::Permissions::from_mode(mode))?;
    }
    Ok(())
}

pub fn executable(version: &Path) -> PathBuf {
    version.join(ARCHIVE.trim_end_matches(".zip"))
}

pub fn current(dir: &Path) -> Option<String> {
    fs::read_to_string(dir.join("current")).ok()
}

#[derive(Debug)]
pub enum Update {
    AlreadyLatest(String),
    Installed { from: Option<String>, to: String },
}

/// `witness` tries the new version on a real video; the caller gives it.
pub fn update(
    releases: &dyn Releases,
    dir: &Path,
    witness: impl FnOnce(&Path) -> Result<()>,
) -> Result<Update> {
    let version = releases.latest()?;
    let from = current(dir);
    let new = numbers(&version)?;
    if let Some(old) = &from {
        if *old == version {
            return Ok(Update::AlreadyLatest(version));
        }
        ensure!(new > numbers(old)?, "older than the current version");
    }
    let sums = releases.file(&version, SUMS, 64 << 10)?;
    let signature = releases
        .file(&version, SIGNATURE, 16 << 10)
        .context("no signature")?;
    check_signature(&sums, &signature)?;
    let archive = releases.file(&version, ARCHIVE, ARCHIVE_LIMIT)?;
    check_sum(&sums, &archive)?;
    let place = dir.join(&version);
    let _ = fs::remove_dir_all(&place);
    let installed = unpack(&archive, &place)
        .and_then(|()| check_runs(&place, &version))
        .and_then(|()| witness(&executable(&place)).context("witness video"));
    if let Err(error) = installed {
        let _ = fs::remove_dir_all(&place);
        return Err(error);
    }
    // One rename: a power cut leaves the old name or the new one.
    fs::write(dir.join("current.new"), &version)?;
    fs::rename(dir.join("current.new"), dir.join("current"))?;
    remove_old(dir, &[Some(&version), from.as_ref()])?;
    Ok(Update::Installed { from, to: version })
}

/// The signed file does not say its version: an old signed release offered
/// under a new name is seen here.
fn check_runs(place: &Path, version: &str) -> Result<()> {
    let out = Command::new(executable(place))
        .args(["--ignore-config", "--version"])
        .env_clear()
        .env("HOME", place)
        .output()?;
    let said = String::from_utf8_lossy(&out.stdout);
    if said.trim() != version {
        bail!("says it is version {:?}", said.trim());
    }
    Ok(())
}

fn remove_old(dir: &Path, keep: &[Option<&String>]) -> Result<()> {
    for entry in fs::read_dir(dir)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.path().is_dir() && !keep.contains(&Some(&name)) {
            fs::remove_dir_all(entry.path())?;
        }
    }
    Ok(())
}

pub fn from_github(dir: &Path) -> Result<Update> {
    fs::create_dir_all(dir)?;
    update(&GitHub::new(), dir, |_| Ok(()))
}

/// Real files of a release, each time with one thing wrong.
struct Spoiled<'a> {
    real: &'a Path,
    version: String,
    change: fn(&str, Vec<u8>) -> Option<Vec<u8>>,
}

impl Releases for Spoiled<'_> {
    fn latest(&self) -> Result<String> {
        Ok(self.version.clone())
    }
    fn file(&self, _: &str, name: &str, _: u64) -> Result<Vec<u8>> {
        (self.change)(name, fs::read(self.real.join(name))?).context("HTTP 404")
    }
}

type Change = fn(&str, Vec<u8>) -> Option<Vec<u8>>;

fn flip(mut data: Vec<u8>, at: usize) -> Option<Vec<u8>> {
    data[at] ^= 1;
    Some(data)
}

/// The sum of an altered archive, put in place of the right one.
fn matching_sum(data: Vec<u8>, archive: &[u8]) -> Option<Vec<u8>> {
    let sum: String = Sha256::digest(archive)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let text = String::from_utf8(data).ok()?;
    let lines = text.lines().map(|l| {
        if l.ends_with(ARCHIVE) {
            format!("{sum}  {ARCHIVE}")
        } else {
            l.into()
        }
    });
    Some((lines.collect::<Vec<_>>().join("\n") + "\n").into_bytes())
}

pub fn trials(real: &Path, dir: &Path) -> Result<()> {
    let version = fs::read_to_string(real.join("version"))?.trim().to_owned();
    let same: Change = |_, d| Some(d);
    let cases: &[(&str, &str, Change)] = &[
        ("archive altered", "", |n, d| {
            if n == ARCHIVE {
                let at = d.len() / 2;
                flip(d, at)
            } else {
                Some(d)
            }
        }),
        ("archive truncated", "", |n, mut d| {
            if n == ARCHIVE {
                d.truncate(1 << 20)
            }
            Some(d)
        }),
        ("sum altered", "", |n, d| {
            if n == SUMS { flip(d, 3) } else { Some(d) }
        }),
        ("archive and its sum replaced", "", |n, d| match n {
            SUMS => matching_sum(d, b"evil"),
            ARCHIVE => Some(b"evil".into()),
            _ => Some(d),
        }),
        ("signature altered", "", |n, d| {
            if n == SIGNATURE {
                let at = d.len() - 9;
                flip(d, at)
            } else {
                Some(d)
            }
        }),
        ("signature empty", "", |n, d| {
            Some(if n == SIGNATURE { vec![] } else { d })
        }),
        ("signature absent", "", |n, d| (n != SIGNATURE).then_some(d)),
        ("sums absent", "", |n, d| (n != SUMS).then_some(d)),
        ("archive absent", "", |n, d| (n != ARCHIVE).then_some(d)),
        (
            "old release offered as a new one",
            "2099.01.01.000000",
            same,
        ),
        ("older version offered", "2020.01.01.000000", same),
        ("version with a path", "../../2026", same),
    ];
    fs::create_dir_all(dir)?;
    let old = "2026.01.01.000000";
    let reset = || -> Result<()> {
        fs::create_dir_all(dir.join(old))?;
        Ok(fs::write(dir.join("current"), old)?)
    };
    let intact =
        || current(dir).as_deref() == Some(old) && fs::read_dir(dir).is_ok_and(|d| d.count() == 2);
    for (name, offered, change) in cases {
        reset()?;
        let offered = if offered.is_empty() {
            version.clone()
        } else {
            offered.to_string()
        };
        let source = Spoiled {
            real,
            version: offered,
            change: *change,
        };
        let result = update(&source, dir, |_| Ok(()));
        println!(
            "{name}: {} | old version kept: {}",
            result.map_or_else(|e| format!("refused, {e:#}"), |u| format!("ACCEPTED {u:?}")),
            intact()
        );
    }
    let good = Spoiled {
        real,
        version: version.clone(),
        change: same,
    };
    reset()?;
    let result = update(&good, dir, |_| bail!("no sound"));
    println!(
        "witness fails: {:?} | old version kept: {}",
        result.map_err(|e| format!("{e:#}")),
        intact()
    );
    println!("good release: {:?}", update(&good, dir, |_| Ok(())));
    println!("again: {:?}", update(&good, dir, |_| Ok(())));
    Ok(())
}
