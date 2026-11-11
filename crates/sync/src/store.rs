//! Where the log lives between runs: commits appended one by one, and a checkpoint that replaces them.

use core::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

use ed_base::Digest;

#[derive(Debug)]
pub enum StoreError {
    Io(std::io::Error),
    /// The checkpoint does not pass its own checksum.
    Corrupt,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "storage failed: {error}"),
            Self::Corrupt => f.write_str("the stored checkpoint is damaged"),
        }
    }
}

impl core::error::Error for StoreError {}

impl From<std::io::Error> for StoreError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// What was stored: the latest checkpoint, if any, and the records appended after it, oldest first.
pub type Loaded = (Option<Vec<u8>>, Vec<Vec<u8>>);

/// Durable storage for one document. `append` must not return before the record would survive a crash.
pub trait Store: Send + fmt::Debug {
    fn append(&mut self, record: &[u8]) -> Result<(), StoreError>;

    /// Replace the checkpoint and drop every record appended so far, as one step.
    fn checkpoint(&mut self, bytes: &[u8]) -> Result<(), StoreError>;

    /// A record cut short by a crash, and anything after it, is left out.
    fn load(&mut self) -> Result<Loaded, StoreError>;

    /// Keep `bytes` under `key`, beside the log; a checkpoint does not touch it. For saved versions.
    fn put(&mut self, key: u64, bytes: &[u8]) -> Result<(), StoreError>;

    /// What was kept under `key`; `None` if nothing was, or it was removed.
    fn get(&mut self, key: u64) -> Result<Option<Vec<u8>>, StoreError>;

    fn remove(&mut self, key: u64) -> Result<(), StoreError>;

    /// Every key something is kept under, in order.
    fn keys(&mut self) -> Result<Vec<u64>, StoreError>;
}

fn checksum(bytes: &[u8]) -> [u8; 8] {
    let hash = Digest::new(0x30).bytes(bytes).finish();
    let mut out = [0u8; 8];
    for (to, from) in out.iter_mut().zip(hash.to_le_bytes()) {
        *to = from;
    }
    out
}

/// One record as stored: length, checksum, bytes.
pub fn frame(record: &[u8]) -> Vec<u8> {
    let len = u32::try_from(record.len()).unwrap_or(u32::MAX);
    let mut out = Vec::with_capacity(record.len().saturating_add(12));
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&checksum(record));
    out.extend_from_slice(record);
    out
}

/// The whole records at the start of `bytes`; stops at the first that is cut short or fails its checksum.
pub fn unframe(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut records = Vec::new();
    let mut rest = bytes;
    while let Some((head, tail)) = rest.split_at_checked(12) {
        let (len, sum) = head.split_at(4);
        let len = len.try_into().map_or(usize::MAX, |raw| u32::from_le_bytes(raw) as usize);
        let Some((record, after)) = tail.split_at_checked(len) else {
            break;
        };
        if checksum(record) != *sum {
            break;
        }
        records.push(record.to_vec());
        rest = after;
    }
    records
}

/// Keeps everything in memory, as the bytes a file store would hold. For tests and for documents that need
/// no durability.
#[derive(Clone, Debug, Default)]
pub struct MemoryStore {
    pub checkpoint: Option<Vec<u8>>,
    pub log: Vec<u8>,
    pub kept: std::collections::BTreeMap<u64, Vec<u8>>,
}

impl Store for MemoryStore {
    fn append(&mut self, record: &[u8]) -> Result<(), StoreError> {
        self.log.extend(frame(record));
        Ok(())
    }

    fn checkpoint(&mut self, bytes: &[u8]) -> Result<(), StoreError> {
        self.checkpoint = Some(frame(bytes));
        self.log.clear();
        Ok(())
    }

    fn load(&mut self) -> Result<Loaded, StoreError> {
        let checkpoint = match &self.checkpoint {
            None => None,
            Some(framed) => Some(unframe(framed).pop().ok_or(StoreError::Corrupt)?),
        };
        let records = unframe(&self.log);
        // Cut a torn tail off, so the next record is not appended after garbage.
        self.log.truncate(records.iter().map(|record| record.len().saturating_add(12)).sum());
        Ok((checkpoint, records))
    }

    fn put(&mut self, key: u64, bytes: &[u8]) -> Result<(), StoreError> {
        self.kept.insert(key, frame(bytes));
        Ok(())
    }

    fn get(&mut self, key: u64) -> Result<Option<Vec<u8>>, StoreError> {
        match self.kept.get(&key) {
            None => Ok(None),
            Some(framed) => Ok(Some(unframe(framed).pop().ok_or(StoreError::Corrupt)?)),
        }
    }

    fn remove(&mut self, key: u64) -> Result<(), StoreError> {
        self.kept.remove(&key);
        Ok(())
    }

    fn keys(&mut self) -> Result<Vec<u64>, StoreError> {
        Ok(self.kept.keys().copied().collect())
    }
}

/// One directory per document: `checkpoint` and `log.<n>`, where `n` is the generation the checkpoint
/// names. A checkpoint is written beside the old one and renamed into place, so a crash leaves either the
/// old pair or the new one.
#[derive(Debug)]
pub struct FileStore {
    dir: PathBuf,
    generation: u64,
    log: Option<File>,
}

impl FileStore {
    pub fn open(dir: &Path) -> Result<Self, StoreError> {
        fs::create_dir_all(dir)?;
        Ok(Self { dir: dir.to_path_buf(), generation: 0, log: None })
    }

    fn log_path(&self, generation: u64) -> PathBuf {
        self.dir.join(format!("log.{generation}"))
    }

    fn log(&mut self) -> Result<&mut File, StoreError> {
        if self.log.is_none() {
            let path = self.log_path(self.generation);
            self.log = Some(OpenOptions::new().create(true).append(true).open(path)?);
        }
        self.log.as_mut().ok_or(StoreError::Corrupt)
    }
}

fn read(path: &Path) -> Result<Option<Vec<u8>>, StoreError> {
    match File::open(path) {
        Ok(mut file) => {
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)?;
            Ok(Some(bytes))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

impl Store for FileStore {
    fn append(&mut self, record: &[u8]) -> Result<(), StoreError> {
        let framed = frame(record);
        let log = self.log()?;
        log.write_all(&framed)?;
        log.sync_data()?;
        Ok(())
    }

    fn checkpoint(&mut self, bytes: &[u8]) -> Result<(), StoreError> {
        let next = self.generation.saturating_add(1);
        let mut content = next.to_le_bytes().to_vec();
        content.extend_from_slice(bytes);
        let (temp, place) = (self.dir.join("checkpoint.new"), self.dir.join("checkpoint"));
        let mut file = File::create(&temp)?;
        file.write_all(&frame(&content))?;
        file.sync_all()?;
        fs::rename(&temp, &place)?;
        File::open(&self.dir)?.sync_all()?;
        let old = self.log_path(self.generation);
        self.generation = next;
        self.log = None;
        // The old log is no longer named by anything; failing to remove it costs disk only.
        let _ = fs::remove_file(old);
        Ok(())
    }

    fn load(&mut self) -> Result<Loaded, StoreError> {
        let checkpoint = match read(&self.dir.join("checkpoint"))? {
            None => None,
            Some(framed) => {
                let content = unframe(&framed).pop().ok_or(StoreError::Corrupt)?;
                let (generation, bytes) = content.split_at_checked(8).ok_or(StoreError::Corrupt)?;
                self.generation =
                    generation.try_into().map(u64::from_le_bytes).map_err(|_| StoreError::Corrupt)?;
                Some(bytes.to_vec())
            }
        };
        self.log = None;
        let path = self.log_path(self.generation);
        let stored = read(&path)?.unwrap_or_default();
        let records = unframe(&stored);
        // Cut a torn tail off, so the next record is not appended after garbage.
        let whole: usize = records.iter().map(|record| record.len().saturating_add(12)).sum();
        if whole < stored.len() {
            OpenOptions::new().write(true).open(&path)?.set_len(u64::try_from(whole).unwrap_or(u64::MAX))?;
        }
        Ok((checkpoint, records))
    }

    fn put(&mut self, key: u64, bytes: &[u8]) -> Result<(), StoreError> {
        let (temp, place) = (self.dir.join("kept.new"), self.dir.join(format!("kept.{key}")));
        let mut file = File::create(&temp)?;
        file.write_all(&frame(bytes))?;
        file.sync_all()?;
        fs::rename(&temp, &place)?;
        File::open(&self.dir)?.sync_all()?;
        Ok(())
    }

    fn get(&mut self, key: u64) -> Result<Option<Vec<u8>>, StoreError> {
        match read(&self.dir.join(format!("kept.{key}")))? {
            None => Ok(None),
            Some(framed) => Ok(Some(unframe(&framed).pop().ok_or(StoreError::Corrupt)?)),
        }
    }

    fn remove(&mut self, key: u64) -> Result<(), StoreError> {
        match fs::remove_file(self.dir.join(format!("kept.{key}"))) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }

    fn keys(&mut self) -> Result<Vec<u64>, StoreError> {
        let mut keys = Vec::new();
        for entry in fs::read_dir(&self.dir)? {
            let name = entry?.file_name();
            let key = name
                .to_str()
                .and_then(|name| name.strip_prefix("kept."))
                .and_then(|key| key.parse::<u64>().ok());
            keys.extend(key);
        }
        keys.sort_unstable();
        Ok(keys)
    }
}
