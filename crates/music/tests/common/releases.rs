//! Fake site of the releases of `yt-dlp`: a real HTTPS server on this machine,
//! real archives, signed by a key made for the test. What they hold is a
//! script. Nothing else is ever contacted.

use std::collections::HashMap;
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use disvoice_music::update::{
    ARCHIVE, ReleaseKey, ReleaseSite, UpdateDelays, UpdateSettings, Updates,
};
use disvoice_music::ytdlp::YtDlp;
use getrandom::SysRng;
use getrandom::rand_core::UnwrapErr;
use pgp::composed::{
    ArmorOptions, DetachedSignature, KeyType, SecretKeyParamsBuilder, SignedSecretKey,
};
use pgp::crypto::hash::HashAlgorithm;
use pgp::ser::Serialize;
use pgp::types::{KeyDetails, Password};
use rustls::RootCertStore;
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsAcceptor;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::webm;

pub const SUMS: &str = "SHA2-256SUMS";
pub const SIGNATURE: &str = "SHA2-256SUMS.sig";

/// Name of the archive for the machine of the tests.
pub fn archive() -> &'static str {
    ARCHIVE.expect("a machine yt-dlp is published for")
}

/// Never looks again by itself during a test.
pub fn once() -> UpdateDelays {
    let long = Duration::from_secs(3600);
    UpdateDelays {
        usual: long,
        broken: long,
        missing: long,
    }
}

/// Looks again at once when something is wrong.
pub fn often() -> UpdateDelays {
    UpdateDelays {
        broken: Duration::from_millis(50),
        missing: Duration::from_millis(50),
        ..once()
    }
}

/// Key of a project, made once for all the tests.
pub fn signer(who: &'static str) -> &'static SignedSecretKey {
    static KEYS: OnceLock<HashMap<&str, SignedSecretKey>> = OnceLock::new();
    let keys = KEYS.get_or_init(|| {
        let make = |name: &'static str| {
            let mut parameters = SecretKeyParamsBuilder::default();
            parameters
                .key_type(KeyType::Ed25519Legacy)
                .can_certify(true)
                .can_sign(true)
                .primary_user_id(name.into());
            let key = parameters.build().unwrap().generate(&mut UnwrapErr(SysRng));
            (name, key.unwrap())
        };
        ["project", "someone else"].map(make).into()
    });
    &keys[who]
}

pub fn sign(who: &'static str, content: &[u8]) -> Vec<u8> {
    let key = &signer(who).primary_key;
    let signature = DetachedSignature::sign_binary_data(
        &mut UnwrapErr(SysRng),
        key,
        &Password::empty(),
        HashAlgorithm::Sha512,
        content,
    );
    signature.unwrap().to_bytes().unwrap()
}

/// Key of the project, as the program holds it.
fn key() -> ReleaseKey {
    let public = signer("project").to_public_key();
    let armored = public.to_armored_string(ArmorOptions::default()).unwrap();
    ReleaseKey::read(&armored, &hex::encode(public.fingerprint().as_bytes())).unwrap()
}

/// Archive of a script that starts by writing in `ran` that it runs.
pub fn packed(version: &str, ran: &Path, behaviour: &str) -> Vec<u8> {
    pack(&format!(
        "#!/bin/sh\nhere=${{0%/*}}\nnotes='{}'\necho {version} >>\"$notes/ran\"\n\
         case \"$*\" in *--version*) echo {version}; exit 0;; esac\n{behaviour}",
        ran.display()
    ))
}

/// Archive of this script.
pub fn pack(script: &str) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    let name = archive().trim_end_matches(".zip");
    zip.start_file(name, options.unix_permissions(0o755))
        .unwrap();
    zip.write_all(script.as_bytes()).unwrap();
    zip.start_file("_internal/sound", options.unix_permissions(0o644))
        .unwrap();
    zip.write_all(&webm::file(75)).unwrap();
    zip.finish().unwrap().into_inner()
}

/// Files of a release, right in everything.
pub fn release(archive_bytes: Vec<u8>) -> HashMap<String, Vec<u8>> {
    let sums = format!(
        "{}  yt-dlp\n{}  {}\n",
        "00".repeat(32),
        hex::encode(Sha256::digest(&archive_bytes)),
        archive()
    );
    HashMap::from([
        (SIGNATURE.into(), sign("project", sums.as_bytes())),
        (SUMS.into(), sums.into_bytes()),
        (archive().into(), archive_bytes),
    ])
}

/// What the site shows.
#[derive(Default)]
struct Shown {
    latest: String,
    files: HashMap<String, Vec<u8>>,
    /// Where the files are sent from, if not from the same site.
    elsewhere: Option<String>,
    asked: Vec<String>,
}

/// The site. Its files come from another port than its page, like those of
/// GitHub come from another host.
pub struct FakeSite {
    shown: Arc<Mutex<Shown>>,
    page: String,
    files: String,
    roots: RootCertStore,
    folder: TempDir,
}

impl FakeSite {
    pub async fn start() -> Self {
        let made = rcgen::generate_simple_self_signed(["localhost".to_owned()]).unwrap();
        let mut roots = RootCertStore::empty();
        roots.add(made.cert.der().clone()).unwrap();
        let private = PrivatePkcs8KeyDer::from(made.signing_key.serialize_der());
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let tls = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![made.cert.der().clone()], PrivateKeyDer::from(private))
            .unwrap();
        let acceptor = TlsAcceptor::from(Arc::new(tls));
        let page = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let files = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = |listener: &TcpListener| {
            format!(
                "https://localhost:{}",
                listener.local_addr().unwrap().port()
            )
        };
        let site = Self {
            shown: Arc::default(),
            page: format!("{}/releases", origin(&page)),
            files: origin(&files),
            roots,
            folder: tempfile::tempdir().unwrap(),
        };
        for listener in [page, files] {
            let (acceptor, shown) = (acceptor.clone(), Arc::clone(&site.shown));
            let (page, files) = (site.page.clone(), site.files.clone());
            tokio::spawn(async move {
                while let Ok((stream, _)) = listener.accept().await {
                    let (page, files) = (page.clone(), files.clone());
                    let shown = Arc::clone(&shown);
                    let acceptor = acceptor.clone();
                    tokio::spawn(async move {
                        // Fails when the program refuses the certificate.
                        let _ = answer(acceptor, stream, &shown, &page, &files).await;
                    });
                }
            });
        }
        site
    }

    /// Publishes a release whose script does `behaviour`.
    pub fn publish(&self, version: &str, behaviour: &str) {
        self.show(version, release(packed(version, self.notes(), behaviour)));
    }

    /// Shows these files as the last release.
    pub fn show(&self, version: &str, files: HashMap<String, Vec<u8>>) {
        let mut shown = self.shown.lock().unwrap();
        shown.latest = version.into();
        shown.files = files;
    }

    /// Where its own files come from.
    pub fn origin(&self) -> &str {
        &self.files
    }

    /// Sends the files from this origin.
    pub fn send_from(&self, origin: &str) {
        self.shown.lock().unwrap().elsewhere = Some(origin.into());
    }

    /// Names asked so far, without what comes before.
    pub fn asked(&self) -> Vec<String> {
        self.shown.lock().unwrap().asked.clone()
    }

    /// Folder where the scripts write.
    pub fn notes(&self) -> &Path {
        self.folder.path()
    }

    pub fn noted(&self, name: &str) -> String {
        fs::read_to_string(self.notes().join(name)).unwrap_or_default()
    }

    /// Folder of the versions of the program.
    pub fn versions(&self) -> PathBuf {
        self.folder.path().join("yt-dlp")
    }

    /// Names in that folder.
    pub fn kept(&self) -> Vec<String> {
        let entries = fs::read_dir(self.versions()).unwrap();
        let mut names: Vec<_> = entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    pub fn updates(&self, yt_dlp: &Arc<YtDlp>, delays: UpdateDelays) -> Updates {
        self.updates_with(yt_dlp, delays, self.roots.clone())
    }

    /// The same, when only these roots are trusted.
    pub fn updates_with(
        &self,
        yt_dlp: &Arc<YtDlp>,
        delays: UpdateDelays,
        roots: RootCertStore,
    ) -> Updates {
        let settings = UpdateSettings {
            folder: self.versions(),
            archive: archive().into(),
            site: ReleaseSite::new(&self.page, vec![self.files.clone()], roots).unwrap(),
            key: key(),
            delays,
        };
        Updates::open(Arc::clone(yt_dlp), settings).unwrap()
    }
}

/// Answers one request, then closes.
async fn answer(
    acceptor: TlsAcceptor,
    stream: TcpStream,
    shown: &Mutex<Shown>,
    page: &str,
    files: &str,
) -> std::io::Result<()> {
    let mut stream = acceptor.accept(stream).await?;
    let mut request = Vec::new();
    while !request.ends_with(b"\r\n\r\n") {
        request.push(stream.read_u8().await?);
    }
    let request = String::from_utf8(request).unwrap();
    let path = request.split(' ').nth(1).unwrap();
    let (head, body) = respond(&mut shown.lock().unwrap(), path, page, files);
    let head = format!(
        "HTTP/1.1 {head}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(&body).await?;
    stream.shutdown().await
}

fn respond(shown: &mut Shown, path: &str, page: &str, files: &str) -> (String, Vec<u8>) {
    let name = path.rsplit('/').next().unwrap();
    let redirection = |to: String| (format!("302 Found\r\nlocation: {to}"), Vec::new());
    if path == "/releases/latest" {
        shown.asked.push(name.into());
        return redirection(format!("{page}/tag/{}", shown.latest));
    }
    if path.starts_with(&format!("/releases/download/{}/", shown.latest)) {
        let from = shown.elsewhere.as_deref().unwrap_or(files);
        return redirection(format!("{from}/file/{name}"));
    }
    shown.asked.push(name.into());
    match shown.files.get(name) {
        Some(file) if path == format!("/file/{name}") => ("200 OK".into(), file.clone()),
        _ => ("404 Not Found".into(), b"nothing".to_vec()),
    }
}
