//! Where the releases of `yt-dlp` come from: one page of GitHub, over HTTPS,
//! and the hosts of its files. No other address is ever called, whatever the
//! answers say.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use reqwest::header::LOCATION;
use reqwest::redirect::{Action, Attempt, Policy};
use reqwest::{Client, Response, StatusCode, Url};
use rustls::RootCertStore;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use super::version::ReleaseVersion;

/// Nightly releases: the ones the project advises, YouTube breaking the
/// others for weeks.
const PAGE: &str = "https://github.com/yt-dlp/yt-dlp-nightly-builds/releases";

/// Hosts GitHub sends its files from.
const FILE_HOSTS: [&str; 2] = [
    "release-assets.githubusercontent.com",
    "objects.githubusercontent.com",
];

/// Says nothing of who asks.
const USER_AGENT: &str = "Mozilla/5.0 (compatible)";

/// Longest wait for a connection.
const CONNECTION: Duration = Duration::from_secs(15);

/// Longest silence in the middle of an answer.
const SILENCE: Duration = Duration::from_secs(30);

/// Redirections followed: GitHub makes one.
const REDIRECTIONS: usize = 2;

/// Why something was not received. Neither an address nor a link in it: those
/// of GitHub are signed.
#[derive(Debug, thiserror::Error)]
pub enum SiteError {
    /// The client could not be made.
    #[error("no HTTPS client")]
    Client,
    /// Not reached: network, name or certificate.
    #[error("no secure connection to the site")]
    Unreachable,
    /// Too slow.
    #[error("the site is too slow")]
    TooSlow,
    /// Cut in the middle.
    #[error("answer cut short")]
    Interrupted,
    /// Not the answer expected; a redirection elsewhere among them.
    #[error("unexpected answer of the site: {0}")]
    Refused(StatusCode),
    /// It does not say which release is the last one.
    #[error("the last release has no name")]
    NoName,
    /// Larger than allowed.
    #[error("file too large")]
    TooLarge,
    /// Not written.
    #[error("file not written: {0}")]
    Disk(#[from] std::io::Error),
}

impl From<reqwest::Error> for SiteError {
    fn from(error: reqwest::Error) -> Self {
        if error.is_timeout() {
            SiteError::TooSlow
        } else if error.is_connect() || error.is_request() {
            SiteError::Unreachable
        } else {
            SiteError::Interrupted
        }
    }
}

/// Bounds of one file.
#[derive(Debug, Clone, Copy)]
pub(super) struct FileLimits {
    /// Size, in bytes.
    pub(super) bytes: u64,
    /// Time, from the request to the last byte.
    pub(super) duration: Duration,
}

/// The site of the releases.
pub struct ReleaseSite {
    client: Client,
    page: String,
}

impl ReleaseSite {
    /// The real one.
    pub fn github() -> Result<Self, SiteError> {
        let mut roots = RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let hosts = FILE_HOSTS.map(|host| format!("https://{host}"));
        Self::new(PAGE, hosts.into(), roots)
    }

    /// The site at `page`, whose files can come from these other origins, and
    /// whose certificates are signed by one of these roots.
    pub fn new(
        page: &str,
        file_origins: Vec<String>,
        roots: RootCertStore,
    ) -> Result<Self, SiteError> {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let tls = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|_| SiteError::Client)?
            .with_root_certificates(roots)
            .with_no_client_auth();
        let client = Client::builder()
            .tls_backend_preconfigured(tls)
            .https_only(true)
            .http1_only()
            .no_proxy()
            .referer(false)
            .user_agent(USER_AGENT)
            .connect_timeout(CONNECTION)
            .read_timeout(SILENCE)
            .redirect(Policy::custom(move |to| follow(to, &file_origins)))
            .build()
            .map_err(|_| SiteError::Client)?;
        Ok(Self {
            client,
            page: page.to_owned(),
        })
    }

    /// Name of the last release: the page of the last one leads to it, without
    /// the hourly quota of the interface for programs.
    pub(super) async fn latest(&self) -> Result<ReleaseVersion, SiteError> {
        let answer = self.get("latest", SILENCE).await?;
        if !answer.status().is_redirection() {
            return Err(SiteError::Refused(answer.status()));
        }
        let to = answer.headers().get(LOCATION);
        to.and_then(|to| to.to_str().ok())
            .and_then(|to| to.strip_prefix(&self.page))
            .and_then(|to| to.strip_prefix("/tag/"))
            .and_then(|name| name.parse().ok())
            .ok_or(SiteError::NoName)
    }

    /// A small file of a release.
    pub(super) async fn read(
        &self,
        version: &ReleaseVersion,
        name: &str,
        limits: FileLimits,
    ) -> Result<Vec<u8>, SiteError> {
        let mut answer = self.file(version, name, limits).await?;
        let mut left = limits.bytes;
        let mut read = Vec::new();
        while let Some(bytes) = answer.chunk().await? {
            left = after(left, &bytes)?;
            read.extend_from_slice(&bytes);
        }
        Ok(read)
    }

    /// Writes a file of a release at `path`; its SHA-256 sum.
    pub(super) async fn save(
        &self,
        version: &ReleaseVersion,
        name: &str,
        limits: FileLimits,
        path: &Path,
    ) -> Result<[u8; 32], SiteError> {
        let mut answer = self.file(version, name, limits).await?;
        let mut file = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .await?;
        let mut left = limits.bytes;
        let mut sum = Sha256::new();
        while let Some(bytes) = answer.chunk().await? {
            left = after(left, &bytes)?;
            sum.update(&bytes);
            file.write_all(&bytes).await?;
        }
        file.flush().await?;
        Ok(sum.finalize().into())
    }

    async fn file(
        &self,
        version: &ReleaseVersion,
        name: &str,
        limits: FileLimits,
    ) -> Result<Response, SiteError> {
        let path = format!("download/{version}/{name}");
        let answer = self.get(&path, limits.duration).await?;
        if answer.status() != StatusCode::OK {
            return Err(SiteError::Refused(answer.status()));
        }
        Ok(answer)
    }

    async fn get(&self, path: &str, duration: Duration) -> Result<Response, SiteError> {
        let request = self.client.get(format!("{}/{path}", self.page));
        Ok(request.timeout(duration).send().await?)
    }
}

/// What is left of `left` after these bytes.
fn after(left: u64, bytes: &[u8]) -> Result<u64, SiteError> {
    left.checked_sub(bytes.len() as u64)
        .ok_or(SiteError::TooLarge)
}

/// A redirection is only followed towards the files, a few times. Any other
/// one is given as the answer.
fn follow(to: Attempt<'_>, file_origins: &[String]) -> Action {
    if to.previous().len() <= REDIRECTIONS && is_among(to.url(), file_origins) {
        to.follow()
    } else {
        to.stop()
    }
}

/// Same scheme, host and port as one of `origins`.
fn is_among(url: &Url, origins: &[String]) -> bool {
    let origin = url.origin().ascii_serialization();
    origins.contains(&origin)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F550: a redirection only leads to the files of GitHub.
    #[test]
    fn only_the_hosts_of_the_files_are_followed() {
        let hosts = FILE_HOSTS.map(|host| format!("https://{host}"));
        let followed = |url: &str| is_among(&url.parse().unwrap(), &hosts);
        for host in FILE_HOSTS {
            assert!(followed(&format!("https://{host}/a/b?sig=1")));
            assert!(followed(&format!("https://{host}:443/")));
            for refused in [
                format!("http://{host}/a"),
                format!("https://{host}:8443/a"),
                format!("https://{host}.example.org/a"),
                format!("https://example.org/{host}"),
                format!("https://{host}@example.org/a"),
                format!("https://a.{host}/"),
            ] {
                assert!(!followed(&refused), "{refused}");
            }
        }
        assert!(!followed("https://github.com/login"));
    }
}
