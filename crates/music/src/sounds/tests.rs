//! Real files, on a disk that can be full, with an extractor that gives what
//! the test wants.

use std::fs::{self, File};
use std::sync::atomic::{AtomicU64, Ordering};

use disvoice_protocol::companion::{
    BlockLength, CompanionFailure, CompanionHealth, FoundVideos, MusicFrameIndex,
};
use disvoice_protocol::{PlaybackCount, PlaybackDuration, PlaybackSearch, PlaylistId};
use tempfile::TempDir;
use tokio::sync::{Semaphore, mpsc};
use tokio::time::timeout;

use super::*;
use crate::extractor::{Description, Listing, SoundPart};
use crate::made::{self, frame, number};

const PATIENCE: Duration = Duration::from_secs(30);

/// Gives the same files for every video, one after the other, the next one
/// each time the previous one stops short.
struct Files {
    tries: Vec<Vec<u8>>,
    /// Parts it may give.
    allowed: Semaphore,
}

impl Files {
    fn new(tries: Vec<Vec<u8>>) -> Arc<Self> {
        let allowed = Semaphore::new(Semaphore::MAX_PERMITS);
        Arc::new(Self { tries, allowed })
    }
}

impl Extractor for Files {
    async fn describe(&self, _: &VideoId) -> Result<Description, CompanionFailure> {
        Err(CompanionFailure::Internal)
    }

    async fn search(&self, _: &PlaybackSearch) -> Result<FoundVideos, CompanionFailure> {
        Err(CompanionFailure::Internal)
    }

    async fn list(&self, _: &PlaylistId, _: PlaybackCount) -> Result<Listing, CompanionFailure> {
        Err(CompanionFailure::Internal)
    }

    async fn sound(
        &self,
        _: &VideoId,
        parts: mpsc::Sender<SoundPart>,
    ) -> Result<(), CompanionFailure> {
        for file in &self.tries {
            let start = SoundPart::Start(PlaybackDuration::new(1_000).unwrap());
            let bytes = file.chunks(1_000).map(|b| SoundPart::Bytes(b.to_vec()));
            for part in std::iter::once(start).chain(bytes) {
                self.allowed.acquire().await.unwrap().forget();
                let sent = parts.send(part).await;
                sent.map_err(|_| CompanionFailure::Internal)?;
            }
        }
        Ok(())
    }

    fn health(&self) -> watch::Receiver<CompanionHealth> {
        watch::channel(CompanionHealth::Degraded {
            yt_dlp: None,
            reason: disvoice_protocol::companion::CompanionFault::ExtractorMissing,
        })
        .1
    }
}

/// Disk of a few bytes: those of the files of its folder count.
struct SmallDisk {
    folder: PathBuf,
    bytes: AtomicU64,
}

impl SmallDisk {
    fn used(&self) -> u64 {
        let files = fs::read_dir(&self.folder).unwrap();
        files.map(|f| f.unwrap().metadata().unwrap().len()).sum()
    }
}

impl Disk for SmallDisk {
    fn create(&self, path: &Path) -> io::Result<File> {
        SystemDisk.create(path)
    }

    fn write(&self, file: &File, bytes: &[u8], at: u64) -> io::Result<()> {
        if self.used() + bytes.len() as u64 > self.bytes.load(Ordering::SeqCst) {
            return Err(io::ErrorKind::StorageFull.into());
        }
        SystemDisk.write(file, bytes, at)
    }
}

fn video(name: char) -> VideoId {
    VideoId::new(name.to_string().repeat(11)).unwrap()
}

async fn numbers(reading: &Reading<Files>, from: u64) -> (Vec<u32>, Next) {
    let from = MusicFrameIndex::new(from).unwrap();
    let read = reading.read(from, BlockLength::new(50).unwrap());
    let (frames, next) = timeout(PATIENCE, read).await.unwrap().unwrap();
    let numbers = frames.iter().map(|f| number(f.as_bytes())).collect();
    (numbers, next)
}

/// Waits for the end of the download.
async fn ended(reading: &Reading<Files>) -> Next {
    numbers(reading, 1_000_000).await.1
}

fn end(frames: u64) -> Next {
    Next::End(MusicFrameIndex::new(frames).unwrap())
}

/// A link refused in the middle: the new one starts the file again, and the
/// listeners hear nothing of it.
#[tokio::test]
async fn a_file_that_starts_again_goes_on_where_it_was() {
    let folder = TempDir::new().unwrap();
    let whole = made::file(120);
    let cut = |length: usize| whole[..length].to_vec();
    let tries = vec![cut(whole.len() / 2), cut(900), whole.clone()];
    let files = Files::new(tries);
    let sounds = Sounds::new(files, folder.path(), SoundLimits::default()).unwrap();
    let reading = Arc::new(sounds).open(&video('a'));
    assert_eq!(numbers(&reading, 0).await, ((0..50).collect(), Next::More));
    assert_eq!(numbers(&reading, 90).await, ((90..120).collect(), end(120)));
    let written: u64 = (0..120).map(|n| frame(n).len() as u64 + 2).sum();
    let file = fs::read_dir(folder.path()).unwrap().next().unwrap();
    assert_eq!(file.unwrap().metadata().unwrap().len(), written);
}

/// The last link gives less than the previous one: it is not a whole piece.
#[tokio::test]
async fn a_shorter_file_is_not_the_same_piece() {
    let folder = TempDir::new().unwrap();
    let files = Files::new(vec![made::file(50), made::file(20)]);
    let sounds = Sounds::new(files, folder.path(), SoundLimits::default()).unwrap();
    let reading = Arc::new(sounds).open(&video('a'));
    let broken = Next::Broken(CompanionFailure::YoutubeUnavailable);
    assert_eq!(ended(&reading).await, broken);
}

/// F551: the disk is full before the bound of the cache, when the sound
/// starts or in its middle. What nobody uses goes, what is read stays, and
/// the admin knows.
#[tokio::test]
async fn a_full_disk_costs_what_nobody_uses_only() {
    const FRAMES: u32 = 7_000;
    let all = u64::from(FRAMES);
    let size: u64 = (0..FRAMES).map(|n| frame(n).len() as u64 + 2).sum();
    let least = file::LEAST_ROOM as u64;
    assert!(size > least + 1_000);
    for left in [least - 1, least] {
        let folder = TempDir::new().unwrap();
        let path = folder.path().join("sounds");
        let disk = Arc::new(SmallDisk {
            folder: path.clone(),
            bytes: AtomicU64::new(2 * size + left),
        });
        let files = Files::new(vec![made::file(FRAMES)]);
        let shared = Arc::clone(&disk) as Arc<dyn Disk>;
        let sounds = Sounds::on(shared, files, &path, SoundLimits::default()).unwrap();
        let sounds = Arc::new(sounds);
        let full = sounds.full.subscribe();

        let read = sounds.open(&video('a'));
        assert_eq!(ended(&read).await, end(all));
        let idle = sounds.open(&video('b'));
        assert_eq!(ended(&idle).await, end(all));
        idle.close();
        let third = sounds.open(&video('c'));
        assert_eq!(ended(&third).await, end(all));
        assert!(!*full.borrow());

        let fourth = sounds.open(&video('d'));
        let broken = Next::Broken(CompanionFailure::Internal);
        assert_eq!(ended(&fourth).await, broken);
        assert!(*full.borrow());
        let last = (all - 20, (FRAMES - 20..FRAMES).collect::<Vec<_>>());
        for reading in [&read, &third] {
            assert_eq!(numbers(reading, last.0).await, (last.1.clone(), end(all)));
        }

        disk.bytes.store(5 * size, Ordering::SeqCst);
        assert_eq!(ended(&sounds.open(&video('d'))).await, end(all));
        assert!(!*full.borrow());
    }
}

/// F551: whatever a previous run left, whole or not, is not a sound.
#[tokio::test]
async fn nothing_survives_a_restart() {
    let folder = TempDir::new().unwrap();
    let path = folder.path().join("sounds");
    fs::create_dir_all(path.join("deeper")).unwrap();
    fs::write(path.join("aaaaaaaaaaa.0"), "left by a power cut").unwrap();
    let files = Files::new(vec![made::file(10)]);
    let sounds = Sounds::new(files, &path, SoundLimits::default()).unwrap();
    assert_eq!(fs::read_dir(&path).unwrap().count(), 0);
    let reading = Arc::new(sounds).open(&video('a'));
    assert_eq!(numbers(&reading, 0).await, ((0..10).collect(), end(10)));
}

/// The file goes with its last user, even stopped anywhere.
#[tokio::test]
async fn a_stopped_download_leaves_no_file() {
    let folder = TempDir::new().unwrap();
    for allowed in [0, 1, 2, 5] {
        let files = Files::new(vec![made::file(60)]);
        files.allowed.forget_permits(Semaphore::MAX_PERMITS);
        files.allowed.add_permits(allowed);
        let limits = SoundLimits::default();
        let sounds = Arc::new(Sounds::new(files, folder.path(), limits).unwrap());
        let reading = sounds.open(&video('a'));
        tokio::task::yield_now().await;
        reading.close();
        let empty = async {
            while fs::read_dir(folder.path()).unwrap().count() > 0 || Arc::strong_count(&sounds) > 1
            {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::select! {
            never = sounds.tidy() => match never {},
            emptied = timeout(PATIENCE, empty) => emptied.unwrap(),
        }
    }
}
