//! Where a node stopped on one page, so that the next page can carry on from there.

use std::sync::Arc;

use ed_base::Digest;
use ed_model::NodeId;

/// How far one of several things laid side by side has got.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Part {
    /// Wholly placed.
    Done,
    /// Nothing placed yet.
    Fresh,
    At(Arc<Token>),
}

/// A node's place to carry on from. Never changed once made; it names nodes by id, so it means the same
/// thing after an edit elsewhere in the document.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Token {
    pub node: NodeId,
    /// For a node that lays its children one after another: the last child wholly placed.
    pub after: Option<NodeId>,
    /// The node's own count: a line, a row.
    pub cursor: u64,
    /// The children still in progress.
    pub parts: Vec<Part>,
    hash: u64,
}

impl Token {
    pub fn new(node: NodeId, after: Option<NodeId>, cursor: u64, parts: Vec<Part>) -> Arc<Self> {
        let mut digest = Digest::new(0x30);
        digest.id(node);
        match after {
            None => digest.u64(0),
            Some(after) => digest.u64(1).id(after),
        };
        digest.u64(cursor).count(parts.len());
        for part in &parts {
            match part {
                Part::Done => digest.u64(0),
                Part::Fresh => digest.u64(1),
                Part::At(token) => digest.u64(2).u64(token.hash),
            };
        }
        let [low, _] = words(digest.finish());
        Arc::new(Self { node, after, cursor, parts, hash: low })
    }

    /// A short digest of the whole token, for finding an equal one quickly.
    pub fn hash(&self) -> u64 {
        self.hash
    }
}

fn words(value: u128) -> [u64; 2] {
    let low = u64::try_from(value & u128::from(u64::MAX)).unwrap_or(0);
    let high = u64::try_from(value >> 64).unwrap_or(0);
    [low, high]
}
