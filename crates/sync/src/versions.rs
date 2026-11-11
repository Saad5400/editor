//! Saved versions of a document: a name, a time and the whole state, kept beside the log.

use std::sync::Arc;

use ed_model::{DecodeError, Document};

use crate::store::{Store, StoreError};
use crate::{OpenError, Sequencer};

/// One saved version. The state itself is in the store under `seq`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Version {
    /// The commit the version was cut after.
    pub seq: u64,
    /// `None` for an automatic save, which may be pruned; a named version is kept until removed by name.
    pub name: Option<Arc<str>>,
    /// Supplied by the caller; the sequencer does not read a clock.
    pub time: u64,
    /// What a reader saw. Two versions with the same hash read the same.
    pub visible_hash: u128,
}

const FORMAT: u8 = 1;

fn encode(version: &Version, state: &Document) -> Vec<u8> {
    let name = version.name.as_deref().unwrap_or("");
    let mut bytes = vec![FORMAT, u8::from(version.name.is_some())];
    bytes.extend_from_slice(&version.seq.to_le_bytes());
    bytes.extend_from_slice(&version.time.to_le_bytes());
    bytes.extend_from_slice(&version.visible_hash.to_le_bytes());
    bytes.extend_from_slice(&u64::try_from(name.len()).unwrap_or(u64::MAX).to_le_bytes());
    bytes.extend_from_slice(name.as_bytes());
    bytes.extend(state.snapshot());
    bytes
}

/// The version record at the start of `bytes` and the snapshot after it.
fn decode(bytes: &[u8]) -> Option<(Version, &[u8])> {
    let (head, rest) = bytes.split_at_checked(2)?;
    let [format, named] = head else {
        return None;
    };
    if *format != FORMAT {
        return None;
    }
    let (seq, rest) = rest.split_at_checked(8)?;
    let (time, rest) = rest.split_at_checked(8)?;
    let (hash, rest) = rest.split_at_checked(16)?;
    let (len, rest) = rest.split_at_checked(8)?;
    let len = usize::try_from(u64::from_le_bytes(len.try_into().ok()?)).ok()?;
    let (name, snapshot) = rest.split_at_checked(len)?;
    let name = core::str::from_utf8(name).ok()?;
    let version = Version {
        seq: u64::from_le_bytes(seq.try_into().ok()?),
        name: (*named == 1).then(|| Arc::from(name)),
        time: u64::from_le_bytes(time.try_into().ok()?),
        visible_hash: u128::from_le_bytes(hash.try_into().ok()?),
    };
    Some((version, snapshot))
}

pub(crate) fn load(store: &mut dyn Store) -> Result<Vec<Version>, OpenError> {
    let mut versions = Vec::new();
    for key in store.keys().map_err(OpenError::Store)? {
        let Some(bytes) = store.get(key).map_err(OpenError::Store)? else {
            continue;
        };
        let (version, _) = decode(&bytes).ok_or(OpenError::Decode(DecodeError::Malformed))?;
        versions.push(version);
    }
    versions.sort_by_key(|version| version.seq);
    Ok(versions)
}

impl Sequencer {
    /// Saved versions, oldest first.
    pub fn versions(&self) -> &[Version] {
        &self.versions
    }

    /// Save the current state as a version. An automatic save (`name` is `None`) is skipped when the
    /// document reads the same as the latest version; a named one is always kept. A second version at the
    /// same commit replaces the first.
    pub fn save_version(&mut self, name: Option<&str>, time: u64) -> Result<Option<Version>, StoreError> {
        let visible_hash = self.state().visible_hash();
        if name.is_none() && self.versions.last().is_some_and(|last| last.visible_hash == visible_hash) {
            return Ok(None);
        }
        let version = Version { seq: self.seq(), name: name.map(Arc::from), time, visible_hash };
        let bytes = encode(&version, self.state());
        if let Some(store) = &mut self.store {
            store.put(version.seq, &bytes)?;
        } else {
            self.unstored.insert(version.seq, bytes);
        }
        self.versions.retain(|other| other.seq != version.seq);
        self.versions.push(version.clone());
        Ok(Some(version))
    }

    /// The document as it was at a saved version.
    pub fn version(&mut self, seq: u64) -> Result<Option<Document>, OpenError> {
        let bytes = match &mut self.store {
            Some(store) => store.get(seq).map_err(OpenError::Store)?,
            None => self.unstored.get(&seq).cloned(),
        };
        let Some(bytes) = bytes else {
            return Ok(None);
        };
        let (_, snapshot) = decode(&bytes).ok_or(OpenError::Decode(DecodeError::Malformed))?;
        Document::from_snapshot(snapshot).map(Some).map_err(OpenError::Decode)
    }

    /// Remove automatic saves, oldest first, until at most `keep` of them are left. Named versions stay.
    pub fn prune_versions(&mut self, keep: usize) -> Result<(), StoreError> {
        let automatic: Vec<u64> = self
            .versions
            .iter()
            .filter(|version| version.name.is_none())
            .map(|version| version.seq)
            .collect();
        let surplus = automatic.len().saturating_sub(keep);
        for seq in automatic.into_iter().take(surplus) {
            if let Some(store) = &mut self.store {
                store.remove(seq)?;
            }
            self.unstored.remove(&seq);
            self.versions.retain(|version| version.seq != seq);
        }
        Ok(())
    }
}
