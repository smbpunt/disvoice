//! A file read while another thread writes it, with a budget on what one
//! demuxer call may read: a hostile element cannot make it load the file.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use symphonia_core::io::MediaSource;

#[derive(Default)]
struct Progress {
    written: u64,
    done: bool,
}

#[derive(Clone, Default)]
pub struct Shared(Arc<(Mutex<Progress>, Condvar)>);

impl Shared {
    fn update(&self, change: impl FnOnce(&mut Progress)) {
        change(&mut self.0.0.lock().unwrap());
        self.0.1.notify_all();
    }
    pub fn finish(&self) {
        self.update(|p| p.done = true);
    }
    pub fn written(&self) -> u64 {
        self.0.0.lock().unwrap().written
    }
}

pub struct Writer {
    file: File,
    shared: Shared,
}

impl Writer {
    pub fn create(path: &Path) -> io::Result<Self> {
        Ok(Self {
            file: File::create(path)?,
            shared: Shared::default(),
        })
    }
    pub fn shared(&self) -> Shared {
        self.shared.clone()
    }
    pub fn push(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.file.write_all(bytes)?;
        self.shared.update(|p| p.written += bytes.len() as u64);
        Ok(())
    }
}

/// Bytes the demuxer may still read before the caller refills it.
#[derive(Clone, Default)]
pub struct Budget(Arc<std::sync::atomic::AtomicU64>);

impl Budget {
    pub fn set(&self, bytes: u64) {
        self.0.store(bytes, std::sync::atomic::Ordering::Relaxed);
    }
    fn take(&self, bytes: u64) -> bool {
        let left = self.0.load(std::sync::atomic::Ordering::Relaxed);
        self.set(left.saturating_sub(bytes));
        left >= bytes
    }
}

pub struct Source<R> {
    inner: R,
    pos: u64,
    shared: Option<Shared>,
    budget: Budget,
    wait: Duration,
}

impl<R: Read + Seek> Source<R> {
    /// `shared` absent: everything is already there.
    pub fn new(inner: R, shared: Option<Shared>, budget: Budget) -> Self {
        Self {
            inner,
            pos: 0,
            shared,
            budget,
            wait: Duration::from_secs(30),
        }
    }

    /// Waits until there is something to read at the position; 0 at the end.
    fn available(&self, wanted: usize) -> io::Result<usize> {
        let Some(shared) = &self.shared else {
            return Ok(wanted);
        };
        let deadline = Instant::now() + self.wait;
        let mut state = shared.0.0.lock().unwrap();
        loop {
            if state.written > self.pos {
                return Ok(wanted.min((state.written - self.pos) as usize));
            }
            if state.done {
                return Ok(0);
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            state = shared.0.1.wait_timeout(state, left).unwrap().0;
        }
    }
}

impl<R: Read + Seek> Read for Source<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let len = self.available(buf.len())?;
        let read = self.inner.read(&mut buf[..len])?;
        self.pos += read as u64;
        if !self.budget.take(read as u64) {
            return Err(io::Error::other("read budget exceeded"));
        }
        Ok(read)
    }
}

impl<R: Read + Seek> Seek for Source<R> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.pos = self.inner.seek(to)?;
        Ok(self.pos)
    }
}

impl<R: Read + Seek + Send + Sync> MediaSource for Source<R> {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        None
    }
}
