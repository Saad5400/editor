//! The byte form of operations, transactions, commits and whole documents.
//!
//! Integers are LEB128, signed ones zigzag first; strings and lists carry their length; every enum is one tag
//! byte. Order keys are never written: a document read back gets new ones.

use core::fmt;
use std::collections::BTreeMap;
use std::sync::Arc;

use ed_base::{ActorId, ElemId, IdRange, IdRangeSet, OrderKey};

use crate::doc::{Document, LineLoc, NodeLoc, Range, RunLoc, Slot};
use crate::grid::{GridBody, Line, Region};
use crate::hash::Cached;
use crate::history::Did;
use crate::node::{Body, Child, MergeRecord, Node};
use crate::op::{Op, PropEdit};
use crate::pmap::PMap;
use crate::seq::Seq;
use crate::suggest::{Proposed, Status, Suggestion};
use crate::text::{DelSet, TextRun, UNSEQUENCED};
use crate::txn::{Commit, CommitBody, Txn};
use crate::types::{
    Anchor, AttrKey, AttrValue, Axis, Fail, KindId, NodePos, PropChange, PropKey, Props, RangeKind, Shape,
    Side, TextProps,
};

/// First byte of everything written here; changes when the format does.
const VERSION: u8 = 1;

/// Why bytes could not be read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DecodeError {
    /// The bytes end too early.
    Truncated,
    /// A tag, length or id is not one this version writes.
    Malformed,
    /// Written by a different version of the format.
    Version,
    /// The document read back breaks a structural rule.
    Inconsistent,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Truncated => "the bytes end too early",
            Self::Malformed => "the bytes are not in this format",
            Self::Version => "written by another version of the format",
            Self::Inconsistent => "the document breaks a structural rule",
        })
    }
}

impl core::error::Error for DecodeError {}

type Read<T> = Result<T, DecodeError>;

// ---- writing ----

struct Writer(Vec<u8>);

impl Writer {
    fn new() -> Self {
        Self(vec![VERSION])
    }

    fn byte(&mut self, value: u8) {
        self.0.push(value);
    }

    fn u64(&mut self, mut value: u64) {
        loop {
            let low = u8::try_from(value & 0x7f).unwrap_or(0);
            value >>= 7;
            if value == 0 {
                self.0.push(low);
                return;
            }
            self.0.push(low | 0x80);
        }
    }

    fn count(&mut self, value: usize) {
        self.u64(u64::try_from(value).unwrap_or(u64::MAX));
    }

    fn flag(&mut self, value: bool) {
        self.byte(u8::from(value));
    }

    fn text(&mut self, value: &str) {
        self.count(value.len());
        self.0.extend_from_slice(value.as_bytes());
    }

    fn id(&mut self, id: ElemId) {
        self.u64(id.actor().get());
        self.u64(id.counter());
    }

    fn maybe_id(&mut self, id: Option<ElemId>) {
        self.flag(id.is_some());
        if let Some(id) = id {
            self.id(id);
        }
    }

    fn value(&mut self, value: &AttrValue) {
        match value {
            AttrValue::Null => self.byte(0),
            AttrValue::Bool(flag) => {
                self.byte(1);
                self.flag(*flag);
            }
            AttrValue::Int(number) => {
                self.byte(2);
                // Zigzag: small magnitudes of either sign stay short.
                self.u64((number.cast_unsigned() << 1) ^ (number >> 63).cast_unsigned());
            }
            AttrValue::Str(text) => {
                self.byte(3);
                self.text(text);
            }
        }
    }

    fn maybe_value(&mut self, value: Option<&AttrValue>) {
        self.flag(value.is_some());
        if let Some(value) = value {
            self.value(value);
        }
    }

    fn props(&mut self, props: &Props) {
        self.count(props.iter().count());
        for (key, value) in props.iter() {
            self.u64(u64::from(key.raw()));
            self.value(value);
        }
    }

    fn changes(&mut self, changes: &[PropChange]) {
        self.count(changes.len());
        for (key, value) in changes {
            self.u64(u64::from(key.raw()));
            self.maybe_value(value.as_ref());
        }
    }

    fn anchor(&mut self, anchor: &Anchor) {
        match anchor {
            Anchor::Elem(id, Side::Before) => {
                self.byte(0);
                self.id(*id);
            }
            Anchor::Elem(id, Side::After) => {
                self.byte(1);
                self.id(*id);
            }
            Anchor::Start(node) => {
                self.byte(2);
                self.id(*node);
            }
        }
    }

    fn pos(&mut self, pos: NodePos) {
        match pos {
            NodePos::After(sibling) => {
                self.byte(0);
                self.id(sibling);
            }
            NodePos::FirstIn(parent) => {
                self.byte(1);
                self.id(parent);
            }
        }
    }

    fn shape(&mut self, shape: Shape) {
        match shape {
            Shape::Leaf => self.byte(0),
            Shape::Blocks => self.byte(1),
            Shape::Inline => self.byte(2),
            Shape::Grid { cell, child } => {
                self.byte(3);
                self.u64(u64::from(cell.0));
                self.u64(u64::from(child.0));
            }
        }
    }

    fn id_set(&mut self, elems: &IdRangeSet) {
        self.count(elems.iter().count());
        for range in elems.iter() {
            self.u64(range.actor.get());
            self.u64(range.start);
            self.u64(range.end);
        }
    }

    fn deletions(&mut self, del: &DelSet) {
        self.count(del.stamps().count());
        for (op, seq) in del.stamps() {
            self.id(op);
            self.u64(seq);
        }
    }

    fn slot(&mut self, slot: &Slot) {
        self.id(slot.parent);
        self.maybe_id(slot.prev);
        self.maybe_id(slot.prev_live);
    }

    fn proposed(&mut self, proposed: &Proposed) {
        match proposed {
            Proposed::Delete(elems) => {
                self.byte(0);
                self.id_set(elems);
            }
            Proposed::Join(right) => {
                self.byte(1);
                self.id(*right);
            }
        }
    }

    fn did(&mut self, did: &Did) {
        match did {
            Did::Props { writes } => {
                self.byte(0);
                self.count(writes.len());
                for (changes, edits) in writes {
                    self.changes(changes);
                    self.count(edits.len());
                    for edit in edits {
                        self.u64(edit.range.actor.get());
                        self.u64(edit.range.start);
                        self.u64(edit.range.end);
                        self.props(&edit.old);
                    }
                }
            }
            Did::Visibility { op, elems, deleted } => {
                self.byte(1);
                self.maybe_id(*op);
                self.id_set(elems);
                self.flag(*deleted);
            }
            Did::Split { new_id, from } => {
                self.byte(2);
                self.id(*new_id);
                self.id(*from);
            }
            Did::Merge { right } => {
                self.byte(3);
                self.id(*right);
            }
            Did::Move { node, from, placed } => {
                self.byte(4);
                self.id(*node);
                self.slot(from);
                self.slot(placed);
            }
            Did::Attr { op, node, key, old, old_writer } => {
                self.byte(5);
                self.id(*op);
                self.id(*node);
                self.u64(u64::from(key.0));
                self.maybe_value(old.as_ref());
                self.maybe_id(*old_writer);
            }
            Did::RangeData { op, id, old, old_writer } => {
                self.byte(6);
                self.id(*op);
                self.id(*id);
                self.maybe_value(old.as_ref());
                self.id(*old_writer);
            }
            Did::Kind { op, node, old, old_writer } => {
                self.byte(7);
                self.id(*op);
                self.id(*node);
                self.u64(u64::from(old.0));
                self.maybe_id(*old_writer);
            }
        }
    }

    #[allow(clippy::too_many_lines, reason = "one arm per operation")]
    fn op(&mut self, op: &Op) {
        match op {
            Op::InsertText { id0, at, text, props } => {
                self.byte(0);
                self.id(*id0);
                self.anchor(at);
                self.text(text);
                match props {
                    TextProps::Inherit => self.byte(0),
                    TextProps::Set(props) => {
                        self.byte(1);
                        self.props(props);
                    }
                }
            }
            Op::InsertNode { id, kind, shape, pos } => {
                self.byte(1);
                self.id(*id);
                self.u64(u64::from(kind.0));
                self.shape(*shape);
                self.pos(*pos);
            }
            Op::Delete { op, elems } => {
                self.byte(2);
                self.id(*op);
                self.id_set(elems);
            }
            Op::Restore { op, elems } => {
                self.byte(3);
                self.id(*op);
                self.id_set(elems);
            }
            Op::Split { at, new_id } => {
                self.byte(4);
                self.anchor(at);
                self.id(*new_id);
            }
            Op::Merge { op, right } => {
                self.byte(5);
                self.id(*op);
                self.id(*right);
            }
            Op::Move { node, pos } => {
                self.byte(6);
                self.id(*node);
                self.pos(*pos);
            }
            Op::SetProps { spans, changes } => {
                self.byte(7);
                self.count(spans.len());
                for (from, to) in spans {
                    self.anchor(from);
                    self.anchor(to);
                }
                self.changes(changes);
            }
            Op::SetPropsOn { elems, changes } => {
                self.byte(8);
                self.id_set(elems);
                self.changes(changes);
            }
            Op::PutRange { id, kind, start, end, data } => {
                self.byte(9);
                self.id(*id);
                self.u64(u64::from(kind.0));
                self.anchor(start);
                self.anchor(end);
                self.maybe_value(data.as_ref());
            }
            Op::SetRangeData { op, id, data } => {
                self.byte(10);
                self.id(*op);
                self.id(*id);
                self.maybe_value(data.as_ref());
            }
            Op::InsertLine { axis, id, grid, after } => {
                self.byte(11);
                self.flag(*axis == Axis::Col);
                self.id(*id);
                self.id(*grid);
                self.maybe_id(*after);
            }
            Op::SetRegion { id, grid, r1, c1, r2, c2 } => {
                self.byte(12);
                for part in [id, grid, r1, c1, r2, c2] {
                    self.id(*part);
                }
            }
            Op::Materialise { grid, row, col } => {
                self.byte(13);
                for part in [grid, row, col] {
                    self.id(*part);
                }
            }
            Op::SetAttr { op, node, key, value } => {
                self.byte(14);
                self.id(*op);
                self.id(*node);
                self.u64(u64::from(key.0));
                self.maybe_value(value.as_ref());
            }
            Op::OpenSuggestion { id, data } => {
                self.byte(15);
                self.id(*id);
                self.maybe_value(data.as_ref());
            }
            Op::Suggest { id, op } => {
                self.byte(16);
                self.id(*id);
                // One level only: a suggestion inside a suggestion is never valid, so it is written as an
                // operation no reader accepts rather than followed down.
                if matches!(**op, Op::Suggest { .. }) {
                    self.byte(16);
                } else {
                    self.op(op);
                }
            }
            Op::Resolve { op, id, accept } => {
                self.byte(17);
                self.id(*op);
                self.id(*id);
                self.flag(*accept);
            }
            Op::Reopen { op, id } => {
                self.byte(18);
                self.id(*op);
                self.id(*id);
            }
            Op::Retract { id, what } => {
                self.byte(19);
                self.id(*id);
                self.proposed(what);
            }
            Op::SetKind { op, node, kind } => {
                self.byte(20);
                self.id(*op);
                self.id(*node);
                self.u64(u64::from(kind.0));
            }
        }
    }
}

// ---- reading ----

struct Reader<'a> {
    rest: &'a [u8],
    ids: Option<&'a mut dyn FnMut(ActorId, u64)>,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Read<Self> {
        let mut reader = Self { rest: bytes, ids: None };
        if reader.byte()? != VERSION {
            return Err(DecodeError::Version);
        }
        Ok(reader)
    }

    fn done(&self) -> Read<()> {
        if self.rest.is_empty() { Ok(()) } else { Err(DecodeError::Malformed) }
    }

    fn byte(&mut self) -> Read<u8> {
        let (first, rest) = self.rest.split_first().ok_or(DecodeError::Truncated)?;
        self.rest = rest;
        Ok(*first)
    }

    fn u64(&mut self) -> Read<u64> {
        let mut value = 0u64;
        for shift in (0..64u32).step_by(7) {
            let byte = self.byte()?;
            let bits = u64::from(byte & 0x7f);
            if shift == 63 && bits > 1 {
                return Err(DecodeError::Malformed);
            }
            value |= bits << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(DecodeError::Malformed)
    }

    fn u32(&mut self) -> Read<u32> {
        u32::try_from(self.u64()?).map_err(|_| DecodeError::Malformed)
    }

    /// A list length. Every item takes at least one byte, so a length past the end is refused before
    /// anything is allocated for it.
    fn count(&mut self) -> Read<usize> {
        let count = usize::try_from(self.u64()?).map_err(|_| DecodeError::Malformed)?;
        if count > self.rest.len() {
            return Err(DecodeError::Truncated);
        }
        Ok(count)
    }

    fn flag(&mut self) -> Read<bool> {
        match self.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(DecodeError::Malformed),
        }
    }

    fn text(&mut self) -> Read<Arc<str>> {
        let len = self.count()?;
        let (bytes, rest) = self.rest.split_at_checked(len).ok_or(DecodeError::Truncated)?;
        self.rest = rest;
        core::str::from_utf8(bytes).map(Arc::from).map_err(|_| DecodeError::Malformed)
    }

    fn id(&mut self) -> Read<ElemId> {
        let actor = ActorId::new(self.u64()?);
        let id = ElemId::new(actor, self.u64()?).map_err(|_| DecodeError::Malformed)?;
        self.used(actor, id.counter().saturating_add(1));
        Ok(id)
    }

    fn used(&mut self, actor: ActorId, next: u64) {
        if let Some(observe) = &mut self.ids {
            observe(actor, next);
        }
    }

    fn maybe_id(&mut self) -> Read<Option<ElemId>> {
        Ok(if self.flag()? { Some(self.id()?) } else { None })
    }

    fn value(&mut self) -> Read<AttrValue> {
        Ok(match self.byte()? {
            0 => AttrValue::Null,
            1 => AttrValue::Bool(self.flag()?),
            2 => {
                let coded = self.u64()?;
                AttrValue::Int((coded >> 1).cast_signed() ^ (coded & 1).cast_signed().wrapping_neg())
            }
            3 => AttrValue::Str(self.text()?),
            _ => return Err(DecodeError::Malformed),
        })
    }

    fn maybe_value(&mut self) -> Read<Option<AttrValue>> {
        Ok(if self.flag()? { Some(self.value()?) } else { None })
    }

    fn props(&mut self) -> Read<Props> {
        let count = self.count()?;
        let mut changes = Vec::with_capacity(count);
        for _ in 0..count {
            changes.push((PropKey::from_raw(self.u32()?), Some(self.value()?)));
        }
        Ok(Props::default().with(&changes))
    }

    fn changes(&mut self) -> Read<Vec<PropChange>> {
        let count = self.count()?;
        let mut changes = Vec::with_capacity(count);
        for _ in 0..count {
            changes.push((PropKey::from_raw(self.u32()?), self.maybe_value()?));
        }
        Ok(changes)
    }

    fn anchor(&mut self) -> Read<Anchor> {
        Ok(match self.byte()? {
            0 => Anchor::Elem(self.id()?, Side::Before),
            1 => Anchor::Elem(self.id()?, Side::After),
            2 => Anchor::Start(self.id()?),
            _ => return Err(DecodeError::Malformed),
        })
    }

    fn pos(&mut self) -> Read<NodePos> {
        Ok(match self.byte()? {
            0 => NodePos::After(self.id()?),
            1 => NodePos::FirstIn(self.id()?),
            _ => return Err(DecodeError::Malformed),
        })
    }

    fn shape(&mut self) -> Read<Shape> {
        Ok(match self.byte()? {
            0 => Shape::Leaf,
            1 => Shape::Blocks,
            2 => Shape::Inline,
            3 => Shape::Grid { cell: KindId(self.u32()?), child: KindId(self.u32()?) },
            _ => return Err(DecodeError::Malformed),
        })
    }

    fn id_range(&mut self) -> Read<IdRange> {
        let range = IdRange { actor: ActorId::new(self.u64()?), start: self.u64()?, end: self.u64()? };
        if range.start >= range.end {
            return Err(DecodeError::Malformed);
        }
        self.used(range.actor, range.end);
        Ok(range)
    }

    fn id_set(&mut self) -> Read<IdRangeSet> {
        let count = self.count()?;
        let mut elems = IdRangeSet::new();
        for _ in 0..count {
            elems.insert(self.id_range()?);
        }
        Ok(elems)
    }

    fn deletions(&mut self) -> Read<DelSet> {
        let count = self.count()?;
        let mut del = DelSet::default();
        for _ in 0..count {
            let op = self.id()?;
            del = del.with(op, self.u64()?);
        }
        Ok(del)
    }

    fn slot(&mut self) -> Read<Slot> {
        Ok(Slot { parent: self.id()?, prev: self.maybe_id()?, prev_live: self.maybe_id()? })
    }

    fn proposed(&mut self) -> Read<Proposed> {
        Ok(match self.byte()? {
            0 => Proposed::Delete(self.id_set()?),
            1 => Proposed::Join(self.id()?),
            _ => return Err(DecodeError::Malformed),
        })
    }

    fn did(&mut self) -> Read<Did> {
        Ok(match self.byte()? {
            0 => {
                let count = self.count()?;
                let mut writes = Vec::with_capacity(count);
                for _ in 0..count {
                    let changes = self.changes()?;
                    let edit_count = self.count()?;
                    let mut edits = Vec::with_capacity(edit_count);
                    for _ in 0..edit_count {
                        edits.push(PropEdit { range: self.id_range()?, old: self.props()? });
                    }
                    writes.push((changes, edits));
                }
                Did::Props { writes }
            }
            1 => Did::Visibility { op: self.maybe_id()?, elems: self.id_set()?, deleted: self.flag()? },
            2 => Did::Split { new_id: self.id()?, from: self.id()? },
            3 => Did::Merge { right: self.id()? },
            4 => Did::Move { node: self.id()?, from: self.slot()?, placed: self.slot()? },
            5 => Did::Attr {
                op: self.id()?,
                node: self.id()?,
                key: AttrKey(self.u32()?),
                old: self.maybe_value()?,
                old_writer: self.maybe_id()?,
            },
            6 => Did::RangeData {
                op: self.id()?,
                id: self.id()?,
                old: self.maybe_value()?,
                old_writer: self.id()?,
            },
            7 => Did::Kind {
                op: self.id()?,
                node: self.id()?,
                old: KindId(self.u32()?),
                old_writer: self.maybe_id()?,
            },
            _ => return Err(DecodeError::Malformed),
        })
    }

    #[allow(clippy::too_many_lines, reason = "one arm per operation")]
    fn op(&mut self, nested: bool) -> Read<Op> {
        Ok(match self.byte()? {
            0 => Op::InsertText {
                id0: self.id()?,
                at: self.anchor()?,
                text: self.text()?,
                props: match self.byte()? {
                    0 => TextProps::Inherit,
                    1 => TextProps::Set(self.props()?),
                    _ => return Err(DecodeError::Malformed),
                },
            },
            1 => Op::InsertNode {
                id: self.id()?,
                kind: KindId(self.u32()?),
                shape: self.shape()?,
                pos: self.pos()?,
            },
            2 => Op::Delete { op: self.id()?, elems: self.id_set()? },
            3 => Op::Restore { op: self.id()?, elems: self.id_set()? },
            4 => Op::Split { at: self.anchor()?, new_id: self.id()? },
            5 => Op::Merge { op: self.id()?, right: self.id()? },
            6 => Op::Move { node: self.id()?, pos: self.pos()? },
            7 => {
                let count = self.count()?;
                let mut spans = Vec::with_capacity(count);
                for _ in 0..count {
                    spans.push((self.anchor()?, self.anchor()?));
                }
                Op::SetProps { spans, changes: self.changes()? }
            }
            8 => Op::SetPropsOn { elems: self.id_set()?, changes: self.changes()? },
            9 => Op::PutRange {
                id: self.id()?,
                kind: RangeKind(self.u32()?),
                start: self.anchor()?,
                end: self.anchor()?,
                data: self.maybe_value()?,
            },
            10 => Op::SetRangeData { op: self.id()?, id: self.id()?, data: self.maybe_value()? },
            11 => Op::InsertLine {
                axis: if self.flag()? { Axis::Col } else { Axis::Row },
                id: self.id()?,
                grid: self.id()?,
                after: self.maybe_id()?,
            },
            12 => Op::SetRegion {
                id: self.id()?,
                grid: self.id()?,
                r1: self.id()?,
                c1: self.id()?,
                r2: self.id()?,
                c2: self.id()?,
            },
            13 => Op::Materialise { grid: self.id()?, row: self.id()?, col: self.id()? },
            14 => Op::SetAttr {
                op: self.id()?,
                node: self.id()?,
                key: AttrKey(self.u32()?),
                value: self.maybe_value()?,
            },
            15 => Op::OpenSuggestion { id: self.id()?, data: self.maybe_value()? },
            16 if !nested => Op::Suggest { id: self.id()?, op: Box::new(self.op(true)?) },
            17 => Op::Resolve { op: self.id()?, id: self.id()?, accept: self.flag()? },
            18 => Op::Reopen { op: self.id()?, id: self.id()? },
            19 => Op::Retract { id: self.id()?, what: self.proposed()? },
            20 => Op::SetKind { op: self.id()?, node: self.id()?, kind: KindId(self.u32()?) },
            _ => return Err(DecodeError::Malformed),
        })
    }

    fn ops(&mut self) -> Read<Arc<[Op]>> {
        let count = self.count()?;
        let mut ops = Vec::with_capacity(count);
        for _ in 0..count {
            ops.push(self.op(false)?);
        }
        Ok(ops.into())
    }
}

impl Op {
    pub fn encode(&self) -> Vec<u8> {
        let mut writer = Writer::new();
        writer.op(self);
        writer.0
    }

    pub fn decode(bytes: &[u8]) -> Read<Self> {
        let mut reader = Reader::new(bytes)?;
        let op = reader.op(false)?;
        reader.done()?;
        Ok(op)
    }
}

impl Txn {
    pub fn encode(&self) -> Vec<u8> {
        let mut writer = Writer::new();
        writer.u64(self.actor.get());
        writer.u64(self.id);
        writer.u64(self.base_seq);
        writer.count(self.ops.len());
        for op in self.ops.iter() {
            writer.op(op);
        }
        writer.0
    }

    pub fn decode(bytes: &[u8]) -> Read<Self> {
        let mut reader = Reader::new(bytes)?;
        let txn = Self {
            actor: ActorId::new(reader.u64()?),
            id: reader.u64()?,
            base_seq: reader.u64()?,
            ops: reader.ops()?,
        };
        reader.done()?;
        Ok(txn)
    }
}

impl Commit {
    pub fn encode(&self) -> Vec<u8> {
        let mut writer = Writer::new();
        writer.u64(self.seq);
        writer.u64(self.actor.get());
        writer.u64(self.txn);
        match &self.body {
            CommitBody::Ops(ops) => {
                writer.byte(0);
                writer.count(ops.len());
                for op in ops.iter() {
                    writer.op(op);
                }
            }
            CommitBody::Refused { reason, op_index } => {
                writer.byte(1);
                writer.byte(match reason {
                    Fail::Dependency => 0,
                    Fail::Invalid => 1,
                    Fail::Denied => 2,
                });
                writer.count(*op_index);
            }
            CommitBody::Purge { horizon } => {
                writer.byte(2);
                writer.u64(*horizon);
            }
        }
        writer.flag(self.state_hash.is_some());
        if let Some(hash) = self.state_hash {
            writer.0.extend_from_slice(&hash.to_le_bytes());
        }
        writer.0
    }

    pub fn decode(bytes: &[u8]) -> Read<Self> {
        let mut reader = Reader::new(bytes)?;
        let (seq, actor, txn) = (reader.u64()?, ActorId::new(reader.u64()?), reader.u64()?);
        let body = match reader.byte()? {
            0 => CommitBody::Ops(reader.ops()?),
            1 => {
                let reason = match reader.byte()? {
                    0 => Fail::Dependency,
                    1 => Fail::Invalid,
                    2 => Fail::Denied,
                    _ => return Err(DecodeError::Malformed),
                };
                let op_index = usize::try_from(reader.u64()?).map_err(|_| DecodeError::Malformed)?;
                CommitBody::Refused { reason, op_index }
            }
            2 => CommitBody::Purge { horizon: reader.u64()? },
            _ => return Err(DecodeError::Malformed),
        };
        let state_hash = if reader.flag()? {
            let (bytes, rest) = reader.rest.split_first_chunk::<16>().ok_or(DecodeError::Truncated)?;
            reader.rest = rest;
            Some(u128::from_le_bytes(*bytes))
        } else {
            None
        };
        reader.done()?;
        Ok(Self { seq, actor, txn, body, state_hash })
    }
}

// ---- whole documents ----

/// A node to index, with its parent and, for a cell, its lines.
type Visit = (Arc<Node>, Option<ElemId>, Option<(ElemId, ElemId)>);

/// What follows a node's own fields.
const LEAF: u8 = 0;
const BLOCKS: u8 = 1;
const INLINE: u8 = 2;
const GRID: u8 = 3;

/// A node being read whose children are not all read yet.
struct Open {
    node: Node,
    /// Children still to read.
    wanted: usize,
    /// For a grid: the lines each child sits at, in the order the children are read.
    cells: Vec<(ElemId, ElemId)>,
    children: Vec<Arc<Node>>,
}

fn next_key(last: &mut Option<OrderKey>) -> OrderKey {
    let key = OrderKey::between(last.as_ref(), None);
    *last = Some(key.clone());
    key
}

/// Put the children that were read into their parent.
fn close(open: Open) -> Read<Node> {
    let Open { mut node, cells, children, .. } = open;
    match &mut node.body {
        Body::Blocks(seq) => {
            let mut last = None;
            *seq = children
                .into_iter()
                .map(|child| Child(Arc::new(Node { key: next_key(&mut last), ..(*child).clone() })))
                .collect();
        }
        Body::Grid(grid) => {
            if cells.len() != children.len() {
                return Err(DecodeError::Malformed);
            }
            let mut filled = PMap::new();
            for (at, child) in cells.into_iter().zip(children) {
                filled = filled.insert(at, Child(child));
            }
            grid.cells = filled;
            *grid = grid.clone().sealed();
        }
        Body::Leaf | Body::Inline(_) => return Err(DecodeError::Malformed),
    }
    Ok(node)
}

impl Writer {
    fn node(&mut self, node: &Node) {
        self.id(node.id);
        self.u64(u64::from(node.kind.0));
        self.maybe_id(node.kind_writer);
        self.count(node.attrs.len());
        for (key, (value, writer)) in node.attrs.iter() {
            self.u64(u64::from(key.0));
            self.maybe_value(value.as_ref());
            self.id(*writer);
        }
        self.deletions(&node.del);
        self.flag(node.merged.is_some());
        if let Some(merge) = &node.merged {
            self.id(merge.op);
            self.id(merge.into);
            self.anchor(&merge.boundary);
            self.u64(merge.seq);
        }
        match &node.body {
            Body::Leaf => self.byte(LEAF),
            Body::Blocks(children) => {
                self.byte(BLOCKS);
                self.count(children.len());
            }
            Body::Inline(runs) => {
                self.byte(INLINE);
                self.count(runs.len());
                for run in runs {
                    self.u64(run.actor.get());
                    self.u64(run.start);
                    self.text(&run.text);
                    self.deletions(&run.del);
                    self.props(&run.props);
                }
            }
            Body::Grid(grid) => {
                self.byte(GRID);
                self.u64(u64::from(grid.cell_kind.0));
                self.u64(u64::from(grid.child_kind.0));
                for lines in [&grid.rows, &grid.cols] {
                    self.count(lines.len());
                    for line in lines {
                        self.id(line.id);
                        self.deletions(&line.del);
                    }
                }
                self.count(grid.regions.len());
                for (id, region) in grid.regions() {
                    for part in [id, region.r1, region.c1, region.r2, region.c2] {
                        self.id(part);
                    }
                    self.deletions(&region.del);
                }
                self.count(grid.cells.len());
                for ((row, col), _) in grid.cells.iter() {
                    self.id(*row);
                    self.id(*col);
                }
            }
        }
    }
}

impl Reader<'_> {
    /// One node without its children, and how many children follow.
    fn node(&mut self) -> Read<Open> {
        let id = self.id()?;
        let kind = KindId(self.u32()?);
        let kind_writer = self.maybe_id()?;
        let mut attrs = BTreeMap::new();
        for _ in 0..self.count()? {
            let key = AttrKey(self.u32()?);
            attrs.insert(key, (self.maybe_value()?, self.id()?));
        }
        let del = self.deletions()?;
        let merged = if self.flag()? {
            Some(MergeRecord { op: self.id()?, into: self.id()?, boundary: self.anchor()?, seq: self.u64()? })
        } else {
            None
        };
        let mut wanted = 0;
        let mut cells = Vec::new();
        let body = match self.byte()? {
            LEAF => Body::Leaf,
            BLOCKS => {
                wanted = self.count()?;
                Body::Blocks(Seq::new())
            }
            INLINE => {
                let mut last = None;
                let mut runs = Vec::new();
                for _ in 0..self.count()? {
                    let (actor, start) = (ActorId::new(self.u64()?), self.u64()?);
                    let text = self.text()?;
                    let (del, props) = (self.deletions()?, self.props()?);
                    if text.is_empty() {
                        return Err(DecodeError::Malformed);
                    }
                    let run = TextRun::new(next_key(&mut last), actor, start, text, del, props);
                    self.used(actor, start.saturating_add(run.len()));
                    runs.push(run);
                }
                Body::Inline(runs.into_iter().collect())
            }
            GRID => {
                let mut grid = GridBody::empty(KindId(self.u32()?), KindId(self.u32()?));
                for axis in [Axis::Row, Axis::Col] {
                    let mut last = None;
                    let mut lines = Vec::new();
                    for _ in 0..self.count()? {
                        lines.push(Line { id: self.id()?, key: next_key(&mut last), del: self.deletions()? });
                    }
                    let lines: Seq<Line> = lines.into_iter().collect();
                    match axis {
                        Axis::Row => grid.rows = lines,
                        Axis::Col => grid.cols = lines,
                    }
                }
                for _ in 0..self.count()? {
                    let id = self.id()?;
                    let region = Region {
                        r1: self.id()?,
                        c1: self.id()?,
                        r2: self.id()?,
                        c2: self.id()?,
                        del: self.deletions()?,
                    };
                    grid.regions = grid.regions.insert(id, region);
                }
                wanted = self.count()?;
                for _ in 0..wanted {
                    cells.push((self.id()?, self.id()?));
                }
                Body::Grid(grid)
            }
            _ => return Err(DecodeError::Malformed),
        };
        let node = Node {
            id,
            key: OrderKey::default(),
            kind,
            kind_writer,
            attrs: Arc::new(attrs),
            del,
            merged,
            body,
            hash: Cached::default(),
        };
        Ok(Open { node, wanted, cells, children: Vec::new() })
    }

    /// A whole tree, written parent first.
    fn tree(&mut self) -> Read<Arc<Node>> {
        let mut stack: Vec<Open> = Vec::new();
        let mut finished = Some(self.node()?);
        loop {
            // Open nodes that still want children go on the stack; complete ones go into their parent.
            let Some(open) = finished.take() else {
                finished = Some(self.node()?);
                continue;
            };
            if open.wanted > open.children.len() {
                stack.push(open);
                continue;
            }
            let node = if matches!(open.node.body, Body::Blocks(_) | Body::Grid(_)) {
                close(open)?
            } else {
                open.node
            };
            let Some(mut parent) = stack.pop() else {
                return Ok(Arc::new(Node { key: OrderKey::between(None, None), ..node }));
            };
            parent.children.push(Arc::new(node));
            finished = Some(parent);
        }
    }
}

impl Document {
    /// Everything in this document, as bytes that [`Document::from_snapshot`] reads back.
    pub fn snapshot(&self) -> Vec<u8> {
        let mut writer = Writer::new();
        let mut stack = vec![Arc::clone(&self.root)];
        while let Some(node) = stack.pop() {
            writer.node(&node);
            let mut children: Vec<Arc<Node>> = match &node.body {
                Body::Leaf | Body::Inline(_) => Vec::new(),
                Body::Blocks(children) => children.iter().map(|child| Arc::clone(&child.0)).collect(),
                Body::Grid(grid) => grid.cells.iter().map(|(_, child)| Arc::clone(&child.0)).collect(),
            };
            children.reverse();
            stack.extend(children);
        }
        writer.count(self.ranges.len());
        for (id, range) in self.ranges.iter() {
            writer.id(*id);
            writer.u64(u64::from(range.kind.0));
            writer.anchor(&range.start);
            writer.anchor(&range.end);
            writer.maybe_value(range.data.as_ref());
            writer.id(range.data_writer);
            writer.flag(range.detached);
            writer.deletions(&range.del);
        }
        writer.count(self.suggestions.len());
        for (id, found) in self.suggestions.iter() {
            writer.id(*id);
            match found.status {
                Status::Open => writer.byte(0),
                Status::Accepted { op, seq } => {
                    writer.byte(1);
                    writer.id(op);
                    writer.u64(seq);
                }
                Status::Rejected { op, seq } => {
                    writer.byte(2);
                    writer.id(op);
                    writer.u64(seq);
                }
            }
            writer.maybe_value(found.data.as_ref());
            for list in [&found.done, &found.resolved] {
                writer.count(list.len());
                for did in list {
                    writer.did(did);
                }
            }
            writer.count(found.proposed.len());
            for proposed in &found.proposed {
                writer.proposed(proposed);
            }
        }
        writer.0
    }

    /// Read a document written by [`Document::snapshot`]. It has the same content and the same state hash;
    /// its internal ordering keys are new.
    pub fn from_snapshot(bytes: &[u8]) -> Read<Self> {
        Self::decode_snapshot(Reader::new(bytes)?)
    }

    /// Read a snapshot and report the exclusive end of each id or span.
    /// A store can reserve the ids of earlier writers while decoding. Only
    /// use the observations when the whole snapshot decoded successfully.
    pub fn from_snapshot_observing(bytes: &[u8], mut observe: impl FnMut(ActorId, u64)) -> Read<Self> {
        let mut reader = Reader::new(bytes)?;
        reader.ids = Some(&mut observe);
        Self::decode_snapshot(reader)
    }

    fn decode_snapshot(mut reader: Reader<'_>) -> Read<Self> {
        let root = reader.tree()?;
        let mut doc = Self {
            root,
            nodes: PMap::new(),
            runs: PMap::new(),
            ranges: PMap::new(),
            kinds: PMap::new(),
            lines: PMap::new(),
            regions: PMap::new(),
            suggestions: PMap::new(),
            now: UNSEQUENCED,
        };
        doc.index();
        for _ in 0..reader.count()? {
            let id = reader.id()?;
            let range = Range {
                kind: RangeKind(reader.u32()?),
                start: reader.anchor()?,
                end: reader.anchor()?,
                data: reader.maybe_value()?,
                data_writer: reader.id()?,
                detached: reader.flag()?,
                del: reader.deletions()?,
            };
            doc.kinds = doc.kinds.insert((range.kind, id), ());
            doc.ranges = doc.ranges.insert(id, range);
        }
        for _ in 0..reader.count()? {
            let id = reader.id()?;
            let status = match reader.byte()? {
                0 => Status::Open,
                1 => Status::Accepted { op: reader.id()?, seq: reader.u64()? },
                2 => Status::Rejected { op: reader.id()?, seq: reader.u64()? },
                _ => return Err(DecodeError::Malformed),
            };
            let data = reader.maybe_value()?;
            let mut lists = [Vec::new(), Vec::new()];
            for list in &mut lists {
                for _ in 0..reader.count()? {
                    list.push(reader.did()?);
                }
            }
            let [done, resolved] = lists;
            let mut proposed = Vec::new();
            for _ in 0..reader.count()? {
                proposed.push(reader.proposed()?);
            }
            doc.suggestions =
                doc.suggestions.insert(id, Suggestion { status, data, done, proposed, resolved });
        }
        reader.done()?;
        doc.check().map_err(|_| DecodeError::Inconsistent)?;
        Ok(doc)
    }

    /// Rebuild every index from the tree.
    fn index(&mut self) {
        let mut stack: Vec<Visit> = vec![(Arc::clone(&self.root), None, None)];
        while let Some((node, parent, cell)) = stack.pop() {
            self.nodes = self.nodes.insert(node.id, NodeLoc { parent, key: node.key.clone(), cell });
            match &node.body {
                Body::Leaf => {}
                Body::Blocks(children) => {
                    stack.extend(children.iter().map(|child| (Arc::clone(&child.0), Some(node.id), None)));
                }
                Body::Inline(runs) => {
                    for run in runs {
                        let loc = RunLoc { container: node.id, key: run.key.clone(), len: run.len() };
                        self.runs = self.runs.insert((run.actor, run.start), loc);
                    }
                }
                Body::Grid(grid) => {
                    for (axis, lines) in [(Axis::Row, &grid.rows), (Axis::Col, &grid.cols)] {
                        for line in lines {
                            let loc = LineLoc { grid: node.id, axis, key: line.key.clone() };
                            self.lines = self.lines.insert(line.id, loc);
                        }
                    }
                    for (id, _) in grid.regions() {
                        self.regions = self.regions.insert(id, node.id);
                    }
                    for (at, child) in grid.cells.iter() {
                        stack.push((Arc::clone(&child.0), Some(node.id), Some(*at)));
                    }
                }
            }
        }
    }
}
