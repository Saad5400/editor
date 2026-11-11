//! Persistent sequence: a B-tree of `Arc` nodes with a summary per subtree.

use core::fmt;
use core::ops::Range;
use std::sync::{Arc, OnceLock};

/// Most entries a node may hold. Small in tests so that splits and merges are exercised.
pub const MAX_ENTRIES: usize = if cfg!(any(test, feature = "small-nodes")) { 4 } else { 16 };
const MIN_ENTRIES: usize = MAX_ENTRIES / 2;

/// A monoid over items: `Default` is the identity and `add` appends on the right.
pub trait Summary: Clone + Default {
    fn add(&mut self, other: &Self);
}

pub trait Item: Clone {
    type Summary: Summary;
    fn summary(&self) -> Self::Summary;
}

/// One measurable axis of a summary, for seeking.
pub trait Dimension<S>: Clone + Ord + Default {
    fn of(summary: &S) -> Self;
    #[must_use]
    fn plus(self, other: Self) -> Self;
}

/// Which item owns a position that falls exactly on a boundary.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bias {
    /// The item ending at the position.
    Left,
    /// The item starting at the position; zero-sized items are skipped.
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Found<D> {
    /// Index of the item, or the length of the sequence when nothing matched.
    pub index: usize,
    /// Measure of everything before that item.
    pub start: D,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SeqError {
    OutOfBounds { index: usize, len: usize },
}

impl fmt::Display for SeqError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfBounds { index, len } => write!(f, "index {index} is outside a sequence of {len}"),
        }
    }
}

impl core::error::Error for SeqError {}

/// An order-sensitive digest of a sequence of 128-bit values, built so that the digest of two sequences
/// joined is a function of their two digests. That lets each subtree remember its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Fold {
    count: u64,
    hash: [u64; 2],
    power: [u64; 2],
}

/// Arithmetic is modulo this prime, 2^61 - 1, twice over with different bases.
const MODULUS: u64 = (1 << 61) - 1;
const BASES: [u64; 2] = [0x0f3a_91c7_5e2d_4b69, 0x1b7e_44d3_09a6_c8f5];

fn times(a: u64, b: u64) -> u64 {
    let product = u128::from(a).wrapping_mul(u128::from(b));
    let reduced = product.checked_rem(u128::from(MODULUS)).unwrap_or(0);
    u64::try_from(reduced).unwrap_or(0)
}

fn plus(a: u64, b: u64) -> u64 {
    // Both are below 2^61, so the sum cannot overflow.
    let sum = a.wrapping_add(b);
    if sum >= MODULUS { sum.wrapping_sub(MODULUS) } else { sum }
}

impl Fold {
    pub const EMPTY: Self = Self { count: 0, hash: [0, 0], power: [1, 1] };

    pub fn one(value: u128) -> Self {
        let half = |bits: u128| u64::try_from(bits & u128::from(u64::MAX)).unwrap_or(0).checked_rem(MODULUS);
        let hash = [half(value).unwrap_or(0), half(value >> 64).unwrap_or(0)];
        Self { count: 1, hash, power: BASES }
    }

    /// The digest of this sequence followed by `next`.
    #[must_use]
    pub fn then(self, next: Self) -> Self {
        let pair = |index: usize| {
            let get = |words: [u64; 2]| words.get(index).copied().unwrap_or(0);
            let shift = get(next.power);
            (plus(times(get(self.hash), shift), get(next.hash)), times(get(self.power), shift))
        };
        let (first, second) = (pair(0), pair(1));
        Self {
            count: self.count.saturating_add(next.count),
            hash: [first.0, second.0],
            power: [first.1, second.1],
        }
    }

    pub fn of(values: impl IntoIterator<Item = u128>) -> Self {
        values.into_iter().fold(Self::EMPTY, |all, value| all.then(Self::one(value)))
    }

    /// How many values went in.
    pub fn count(&self) -> u64 {
        self.count
    }

    pub fn words(&self) -> [u64; 2] {
        self.hash
    }
}

/// What a subtree remembers of its folds, one per slot. A new node remembers nothing.
type Memo = [OnceLock<Fold>; 2];

enum Node<T: Item> {
    Leaf { items: Vec<T>, summary: T::Summary, memo: Memo },
    Inner { children: Vec<Arc<Node<T>>>, summary: T::Summary, count: usize, height: usize, memo: Memo },
}

type Joined<T> = (Arc<Node<T>>, Option<Arc<Node<T>>>);

impl<T: Item> Node<T> {
    fn leaf(items: Vec<T>) -> Arc<Self> {
        let mut summary = T::Summary::default();
        for item in &items {
            summary.add(&item.summary());
        }
        Arc::new(Self::Leaf { items, summary, memo: Memo::default() })
    }

    fn inner(children: Vec<Arc<Self>>) -> Arc<Self> {
        let mut summary = T::Summary::default();
        let mut count = 0usize;
        let mut height = 0usize;
        for child in &children {
            summary.add(child.summary());
            count = count.saturating_add(child.count());
            height = height.max(child.height());
        }
        Arc::new(Self::Inner {
            children,
            summary,
            count,
            height: height.saturating_add(1),
            memo: Memo::default(),
        })
    }

    fn summary(&self) -> &T::Summary {
        match self {
            Self::Leaf { summary, .. } | Self::Inner { summary, .. } => summary,
        }
    }

    fn count(&self) -> usize {
        match self {
            Self::Leaf { items, .. } => items.len(),
            Self::Inner { count, .. } => *count,
        }
    }

    fn remembered(&self, slot: usize) -> Option<&OnceLock<Fold>> {
        match self {
            Self::Leaf { memo, .. } | Self::Inner { memo, .. } => memo.get(slot),
        }
    }

    fn fold(&self, slot: usize, value: &dyn Fn(&T) -> Option<u128>) -> Fold {
        let memo = self.remembered(slot);
        if let Some(known) = memo.and_then(OnceLock::get) {
            return *known;
        }
        let fold = match self {
            Self::Leaf { items, .. } => Fold::of(items.iter().filter_map(value)),
            Self::Inner { children, .. } => {
                children.iter().fold(Fold::EMPTY, |all, child| all.then(child.fold(slot, value)))
            }
        };
        if let Some(memo) = memo {
            let _ = memo.set(fold);
        }
        fold
    }

    fn pending<'a>(&'a self, slot: usize, out: &mut Vec<&'a T>) {
        if self.remembered(slot).is_some_and(|memo| memo.get().is_some()) {
            return;
        }
        match self {
            Self::Leaf { items, .. } => out.extend(items),
            Self::Inner { children, .. } => children.iter().for_each(|child| child.pending(slot, out)),
        }
    }

    fn height(&self) -> usize {
        match self {
            Self::Leaf { .. } => 0,
            Self::Inner { height, .. } => *height,
        }
    }

    fn entries(&self) -> usize {
        match self {
            Self::Leaf { items, .. } => items.len(),
            Self::Inner { children, .. } => children.len(),
        }
    }
}

fn pack<T: Item, E>(mut all: Vec<E>, make: fn(Vec<E>) -> Arc<Node<T>>) -> Joined<T> {
    if all.len() <= MAX_ENTRIES {
        return (make(all), None);
    }
    let right = all.split_off(all.len() / 2);
    (make(all), Some(make(right)))
}

/// Two nodes of equal height become one or two nodes that both satisfy the minimum.
fn join_nodes<T: Item>(left: &Arc<Node<T>>, right: &Arc<Node<T>>) -> Joined<T> {
    if left.entries() >= MIN_ENTRIES && right.entries() >= MIN_ENTRIES {
        return (Arc::clone(left), Some(Arc::clone(right)));
    }
    match (&**left, &**right) {
        (Node::Leaf { items: a, .. }, Node::Leaf { items: b, .. }) => {
            let mut all = Vec::with_capacity(a.len().saturating_add(b.len()));
            all.extend_from_slice(a);
            all.extend_from_slice(b);
            pack(all, Node::leaf)
        }
        (Node::Inner { children: a, .. }, Node::Inner { children: b, .. }) => {
            let mut all = Vec::with_capacity(a.len().saturating_add(b.len()));
            all.extend_from_slice(a);
            all.extend_from_slice(b);
            pack(all, Node::inner)
        }
        _ => (Arc::clone(left), Some(Arc::clone(right))),
    }
}

/// `tall` followed by `short`, where `tall` is at least as high. Result is at `tall`'s height.
fn append<T: Item>(tall: &Arc<Node<T>>, short: &Arc<Node<T>>) -> Joined<T> {
    let Node::Inner { children, .. } = &**tall else {
        return join_nodes(tall, short);
    };
    if tall.height() <= short.height() {
        return join_nodes(tall, short);
    }
    let Some((last, rest)) = children.split_last() else {
        return (Arc::clone(short), None);
    };
    let (first, second) = append(last, short);
    let mut all = Vec::with_capacity(children.len().saturating_add(1));
    all.extend_from_slice(rest);
    all.push(first);
    all.extend(second);
    pack(all, Node::inner)
}

/// `short` followed by `tall`, where `tall` is at least as high. Result is at `tall`'s height.
fn prepend<T: Item>(short: &Arc<Node<T>>, tall: &Arc<Node<T>>) -> Joined<T> {
    let Node::Inner { children, .. } = &**tall else {
        return join_nodes(short, tall);
    };
    if tall.height() <= short.height() {
        return join_nodes(short, tall);
    }
    let Some((first_child, rest)) = children.split_first() else {
        return (Arc::clone(short), None);
    };
    let (first, second) = prepend(short, first_child);
    let mut all = Vec::with_capacity(children.len().saturating_add(1));
    all.push(first);
    all.extend(second);
    all.extend_from_slice(rest);
    pack(all, Node::inner)
}

fn split_node<T: Item>(node: &Arc<Node<T>>, index: usize) -> (Seq<T>, Seq<T>) {
    match &**node {
        Node::Leaf { items, .. } => {
            let (left, right) = items.split_at_checked(index).unwrap_or((items, &[]));
            (Seq::from_leaf_items(left), Seq::from_leaf_items(right))
        }
        Node::Inner { children, .. } => {
            let mut offset = 0usize;
            for (position, child) in children.iter().enumerate() {
                let end = offset.saturating_add(child.count());
                if index >= end {
                    offset = end;
                    continue;
                }
                let before = children.get(..position).unwrap_or(&[]);
                if index == offset {
                    return (
                        Seq::from_children(before),
                        Seq::from_children(children.get(position..).unwrap_or(&[])),
                    );
                }
                let after = children.get(position.saturating_add(1)..).unwrap_or(&[]);
                let (left, right) = split_node(child, index.saturating_sub(offset));
                return (Seq::from_children(before).concat(&left), right.concat(&Seq::from_children(after)));
            }
            (Seq { root: Some(Arc::clone(node)) }, Seq::new())
        }
    }
}

fn update_node<T: Item, F: FnOnce(&T) -> T>(node: &Arc<Node<T>>, index: usize, f: F) -> Arc<Node<T>> {
    match &**node {
        Node::Leaf { items, .. } => {
            let mut items = items.clone();
            if let Some(slot) = items.get_mut(index) {
                *slot = f(slot);
            }
            Node::leaf(items)
        }
        Node::Inner { children, .. } => {
            let mut offset = 0usize;
            for (position, child) in children.iter().enumerate() {
                let end = offset.saturating_add(child.count());
                if index < end {
                    let mut children = children.clone();
                    if let Some(slot) = children.get_mut(position) {
                        *slot = update_node(child, index.saturating_sub(offset), f);
                    }
                    return Node::inner(children);
                }
                offset = end;
            }
            Arc::clone(node)
        }
    }
}

/// One step of walking a sequence from an end: a whole subtree not yet opened, or one item.
enum Ahead<'a, T: Item> {
    Tree(&'a Arc<Node<T>>),
    One(&'a T),
}

/// Replace the subtree on top of `stack` by what it holds, the part nearest the walked end on top.
fn open<'a, T: Item>(stack: &mut Vec<Ahead<'a, T>>, node: &'a Arc<Node<T>>, from_front: bool) {
    stack.pop();
    match &**node {
        Node::Leaf { items, .. } if from_front => stack.extend(items.iter().rev().map(Ahead::One)),
        Node::Leaf { items, .. } => stack.extend(items.iter().map(Ahead::One)),
        Node::Inner { children, .. } if from_front => stack.extend(children.iter().rev().map(Ahead::Tree)),
        Node::Inner { children, .. } => stack.extend(children.iter().map(Ahead::Tree)),
    }
}

/// How many items two sequences share at one end. Subtrees both hold are counted without being opened, so
/// the cost follows the size of the difference, not of the sequences.
fn shared<T: Item>(
    a: &Arc<Node<T>>,
    b: &Arc<Node<T>>,
    same: &dyn Fn(&T, &T) -> bool,
    from_front: bool,
) -> usize {
    let (mut left, mut right) = (vec![Ahead::Tree(a)], vec![Ahead::Tree(b)]);
    let mut found = 0usize;
    loop {
        match (left.last(), right.last()) {
            (Some(Ahead::Tree(x)), Some(Ahead::Tree(y))) => {
                let (x, y) = (*x, *y);
                if Arc::ptr_eq(x, y) {
                    found = found.saturating_add(x.count());
                    left.pop();
                    right.pop();
                } else if x.height() >= y.height() {
                    open(&mut left, x, from_front);
                } else {
                    open(&mut right, y, from_front);
                }
            }
            (Some(Ahead::Tree(x)), Some(Ahead::One(_))) => {
                let x = *x;
                open(&mut left, x, from_front);
            }
            (Some(Ahead::One(_)), Some(Ahead::Tree(y))) => {
                let y = *y;
                open(&mut right, y, from_front);
            }
            (Some(Ahead::One(x)), Some(Ahead::One(y))) => {
                if !same(x, y) {
                    return found;
                }
                found = found.saturating_add(1);
                left.pop();
                right.pop();
            }
            _ => return found,
        }
    }
}

/// A persistent sequence. Cloning is a pointer copy; every edit returns a new sequence sharing structure.
pub struct Seq<T: Item> {
    root: Option<Arc<Node<T>>>,
}

impl<T: Item> Clone for Seq<T> {
    fn clone(&self) -> Self {
        Self { root: self.root.as_ref().map(Arc::clone) }
    }
}

impl<T: Item> Default for Seq<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Item> fmt::Debug for Seq<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Seq").field("len", &self.len()).finish()
    }
}

impl<T: Item> Seq<T> {
    pub const fn new() -> Self {
        Self { root: None }
    }

    pub fn single(item: T) -> Self {
        Self { root: Some(Node::leaf(vec![item])) }
    }

    fn from_leaf_items(items: &[T]) -> Self {
        if items.is_empty() { Self::new() } else { Self { root: Some(Node::leaf(items.to_vec())) } }
    }

    fn from_children(children: &[Arc<Node<T>>]) -> Self {
        match children {
            [] => Self::new(),
            [only] => Self { root: Some(Arc::clone(only)) },
            many => Self { root: Some(Node::inner(many.to_vec())) },
        }
    }

    fn from_joined((first, second): Joined<T>) -> Self {
        let mut root = match second {
            Some(second) => Node::inner(vec![first, second]),
            None => first,
        };
        while let Node::Inner { children, .. } = &*root
            && let [only] = children.as_slice()
        {
            root = Arc::clone(only);
        }
        if root.count() == 0 { Self::new() } else { Self { root: Some(root) } }
    }

    pub fn len(&self) -> usize {
        self.root.as_ref().map_or(0, |root| root.count())
    }

    /// The digest of `value(item)` over every item in order, skipping `None`. Each subtree remembers its
    /// part under `slot` (0 or 1), so after an edit only the path that was copied is folded again. `value`
    /// must give the same answer for the same item every time it is used with that slot.
    pub fn fold(&self, slot: usize, value: &dyn Fn(&T) -> Option<u128>) -> Fold {
        self.root.as_ref().map_or(Fold::EMPTY, |root| root.fold(slot, value))
    }

    /// The items whose values [`Seq::fold`] would ask for now: those under subtrees that remember nothing
    /// for `slot`.
    pub fn pending(&self, slot: usize) -> Vec<&T> {
        let mut out = Vec::new();
        if let Some(root) = &self.root {
            root.pending(slot, &mut out);
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.root.is_none()
    }

    /// Summary of the whole sequence.
    pub fn summary(&self) -> T::Summary {
        self.root.as_ref().map_or_else(T::Summary::default, |root| root.summary().clone())
    }

    /// True when both share the same root, so their content is identical without comparing it.
    pub fn ptr_eq(&self, other: &Self) -> bool {
        match (&self.root, &other.root) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }

    pub fn concat(&self, other: &Self) -> Self {
        let (Some(left), Some(right)) = (&self.root, &other.root) else {
            return if self.root.is_some() { self.clone() } else { other.clone() };
        };
        let joined = if left.height() >= right.height() { append(left, right) } else { prepend(left, right) };
        Self::from_joined(joined)
    }

    /// Items `[0, index)` and `[index, len)`.
    pub fn split_at(&self, index: usize) -> Result<(Self, Self), SeqError> {
        let len = self.len();
        if index > len {
            return Err(SeqError::OutOfBounds { index, len });
        }
        match &self.root {
            Some(root) if index > 0 && index < len => Ok(split_node(root, index)),
            _ if index == 0 => Ok((Self::new(), self.clone())),
            _ => Ok((self.clone(), Self::new())),
        }
    }

    pub fn get(&self, index: usize) -> Option<&T> {
        let mut node = self.root.as_deref()?;
        let mut index = index;
        loop {
            match node {
                Node::Leaf { items, .. } => return items.get(index),
                Node::Inner { children, .. } => {
                    let mut next = None;
                    for child in children {
                        let count = child.count();
                        if index < count {
                            next = Some(&**child);
                            break;
                        }
                        index = index.saturating_sub(count);
                    }
                    node = next?;
                }
            }
        }
    }

    pub fn first(&self) -> Option<&T> {
        self.get(0)
    }

    pub fn last(&self) -> Option<&T> {
        self.get(self.len().checked_sub(1)?)
    }

    pub fn push(&self, item: T) -> Self {
        self.concat(&Self::single(item))
    }

    pub fn insert(&self, index: usize, item: T) -> Result<Self, SeqError> {
        let (left, right) = self.split_at(index)?;
        Ok(left.push(item).concat(&right))
    }

    pub fn remove(&self, index: usize) -> Result<Self, SeqError> {
        self.splice(index..index.saturating_add(1), &Self::new())
    }

    /// Replace the items in `range` with `replacement`.
    pub fn splice(&self, range: Range<usize>, replacement: &Self) -> Result<Self, SeqError> {
        let len = self.len();
        if range.start > range.end {
            return Err(SeqError::OutOfBounds { index: range.start, len });
        }
        let (rest, right) = self.split_at(range.end)?;
        let (left, _) = rest.split_at(range.start)?;
        Ok(left.concat(replacement).concat(&right))
    }

    /// Replace one item by `f(item)`, copying only the path to it.
    pub fn update<F: FnOnce(&T) -> T>(&self, index: usize, f: F) -> Result<Self, SeqError> {
        let len = self.len();
        match &self.root {
            Some(root) if index < len => Ok(Self { root: Some(update_node(root, index, f)) }),
            _ => Err(SeqError::OutOfBounds { index, len }),
        }
    }

    /// How many items at the front are the same in both, as `same` sees them. Whole subtrees the two share
    /// are skipped without being read.
    pub fn common_prefix(&self, other: &Self, same: &dyn Fn(&T, &T) -> bool) -> usize {
        match (&self.root, &other.root) {
            (Some(a), Some(b)) => shared(a, b, same, true),
            _ => 0,
        }
    }

    /// How many items at the back are the same in both.
    pub fn common_suffix(&self, other: &Self, same: &dyn Fn(&T, &T) -> bool) -> usize {
        match (&self.root, &other.root) {
            (Some(a), Some(b)) => shared(a, b, same, false),
            _ => 0,
        }
    }

    /// Summary of the items before `index`.
    pub fn summary_before(&self, index: usize) -> T::Summary {
        let mut total = T::Summary::default();
        let Some(mut node) = self.root.as_deref() else {
            return total;
        };
        let mut index = index;
        loop {
            match node {
                Node::Leaf { items, .. } => {
                    for item in items.iter().take(index) {
                        total.add(&item.summary());
                    }
                    return total;
                }
                Node::Inner { children, .. } => {
                    let mut next = None;
                    for child in children {
                        let count = child.count();
                        if index < count {
                            next = Some(&**child);
                            break;
                        }
                        total.add(child.summary());
                        index = index.saturating_sub(count);
                    }
                    let Some(next) = next else {
                        return total;
                    };
                    node = next;
                }
            }
        }
    }

    /// The first item whose end is past `target` (`Bias::Right`) or at or past it (`Bias::Left`).
    pub fn seek<D: Dimension<T::Summary>>(&self, target: &D, bias: Bias) -> Found<D> {
        let hit = |end: &D| match bias {
            Bias::Left => end >= target,
            Bias::Right => end > target,
        };
        let mut index = 0usize;
        let mut start = D::default();
        let Some(mut node) = self.root.as_deref() else {
            return Found { index, start };
        };
        loop {
            match node {
                Node::Leaf { items, .. } => {
                    for item in items {
                        let end = start.clone().plus(D::of(&item.summary()));
                        if hit(&end) {
                            return Found { index, start };
                        }
                        start = end;
                        index = index.saturating_add(1);
                    }
                    return Found { index, start };
                }
                Node::Inner { children, .. } => {
                    let mut next = None;
                    for child in children {
                        let end = start.clone().plus(D::of(child.summary()));
                        if hit(&end) {
                            next = Some(&**child);
                            break;
                        }
                        start = end;
                        index = index.saturating_add(child.count());
                    }
                    let Some(next) = next else {
                        return Found { index, start };
                    };
                    node = next;
                }
            }
        }
    }

    pub fn iter(&self) -> Iter<'_, T> {
        self.iter_from(0)
    }

    /// Iterate from `index` to the end.
    pub fn iter_from(&self, index: usize) -> Iter<'_, T> {
        let mut stack = Vec::new();
        let mut node = self.root.as_deref();
        let mut index = index;
        while let Some(current) = node {
            match current {
                Node::Leaf { .. } => {
                    stack.push((current, index));
                    node = None;
                }
                Node::Inner { children, .. } => {
                    let mut position = 0usize;
                    let mut next = None;
                    for child in children {
                        let count = child.count();
                        position = position.saturating_add(1);
                        if index < count {
                            next = Some(&**child);
                            break;
                        }
                        index = index.saturating_sub(count);
                    }
                    stack.push((current, position));
                    node = next;
                }
            }
        }
        Iter { stack }
    }

    /// Structural invariants; `Err` names the first violation.
    #[doc(hidden)]
    pub fn check(&self) -> Result<(), String>
    where
        T::Summary: PartialEq + fmt::Debug,
    {
        fn walk<T: Item>(node: &Node<T>, is_root: bool) -> Result<(), String>
        where
            T::Summary: PartialEq + fmt::Debug,
        {
            let entries = node.entries();
            let min = if is_root { usize::from(node.height() > 0).saturating_add(1) } else { MIN_ENTRIES };
            if entries < min || entries > MAX_ENTRIES {
                return Err(format!("node at height {} has {entries} entries", node.height()));
            }
            let mut expected = T::Summary::default();
            match node {
                Node::Leaf { items, .. } => {
                    for item in items {
                        expected.add(&item.summary());
                    }
                }
                Node::Inner { children, count, height, .. } => {
                    let mut total = 0usize;
                    for child in children {
                        if child.height().saturating_add(1) != *height {
                            return Err(format!("child height {} under height {height}", child.height()));
                        }
                        walk(child, false)?;
                        expected.add(child.summary());
                        total = total.saturating_add(child.count());
                    }
                    if total != *count {
                        return Err(format!("count {count} but children hold {total}"));
                    }
                }
            }
            if &expected != node.summary() {
                return Err(format!("summary {:?} but content gives {expected:?}", node.summary()));
            }
            Ok(())
        }
        self.root.as_deref().map_or(Ok(()), |root| walk(root, true))
    }
}

impl<T: Item> FromIterator<T> for Seq<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let items: Vec<T> = iter.into_iter().collect();
        items.chunks(MAX_ENTRIES).fold(Self::new(), |seq, chunk| seq.concat(&Self::from_leaf_items(chunk)))
    }
}

impl<'a, T: Item> IntoIterator for &'a Seq<T> {
    type Item = &'a T;
    type IntoIter = Iter<'a, T>;

    fn into_iter(self) -> Iter<'a, T> {
        self.iter()
    }
}

pub struct Iter<'a, T: Item> {
    stack: Vec<(&'a Node<T>, usize)>,
}

impl<T: Item> fmt::Debug for Iter<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Iter").field("depth", &self.stack.len()).finish()
    }
}

impl<'a, T: Item> Iterator for Iter<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<&'a T> {
        loop {
            let (node, position) = self.stack.last_mut()?;
            let at = *position;
            *position = at.saturating_add(1);
            match *node {
                Node::Leaf { items, .. } => match items.get(at) {
                    Some(item) => return Some(item),
                    None => {
                        self.stack.pop();
                    }
                },
                Node::Inner { children, .. } => match children.get(at) {
                    Some(child) => self.stack.push((&**child, 0)),
                    None => {
                        self.stack.pop();
                    }
                },
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects, reason = "tests add small known values")]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    struct Piece {
        tag: u32,
        width: u64,
    }

    #[derive(Clone, PartialEq, Eq, Debug, Default)]
    struct Total {
        pieces: usize,
        width: u64,
    }

    impl Summary for Total {
        fn add(&mut self, other: &Self) {
            self.pieces += other.pieces;
            self.width += other.width;
        }
    }

    impl Item for Piece {
        type Summary = Total;
        fn summary(&self) -> Total {
            Total { pieces: 1, width: self.width }
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
    struct Width(u64);

    impl Dimension<Total> for Width {
        fn of(summary: &Total) -> Self {
            Self(summary.width)
        }
        fn plus(self, other: Self) -> Self {
            Self(self.0 + other.0)
        }
    }

    #[derive(Clone, Debug)]
    enum Op {
        Insert(prop::sample::Index, Piece),
        Remove(prop::sample::Index),
        Update(prop::sample::Index, u64),
        SplitSwap(prop::sample::Index),
        Splice(prop::sample::Index, prop::sample::Index, Vec<Piece>),
        Extend(Vec<Piece>),
    }

    fn piece() -> impl Strategy<Value = Piece> {
        (any::<u32>(), 0..4u64).prop_map(|(tag, width)| Piece { tag, width })
    }

    fn op() -> impl Strategy<Value = Op> {
        let index = any::<prop::sample::Index>;
        prop_oneof![
            4 => (index(), piece()).prop_map(|(i, p)| Op::Insert(i, p)),
            2 => index().prop_map(Op::Remove),
            2 => (index(), 0..4u64).prop_map(|(i, w)| Op::Update(i, w)),
            1 => index().prop_map(Op::SplitSwap),
            1 => (index(), index(), prop::collection::vec(piece(), 0..12)).prop_map(|(a, b, v)| Op::Splice(a, b, v)),
            1 => prop::collection::vec(piece(), 0..40).prop_map(Op::Extend),
        ]
    }

    fn same(seq: &Seq<Piece>, plain: &[Piece]) -> Result<(), TestCaseError> {
        seq.check().map_err(TestCaseError::fail)?;
        prop_assert_eq!(seq.len(), plain.len());
        prop_assert_eq!(seq.is_empty(), plain.is_empty());
        let listed: Vec<Piece> = seq.iter().copied().collect();
        prop_assert_eq!(&listed[..], plain);
        let total = Total { pieces: plain.len(), width: plain.iter().map(|p| p.width).sum() };
        prop_assert_eq!(seq.summary(), total);
        Ok(())
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(400))]

        #[test]
        fn behaves_like_a_vec(ops in prop::collection::vec(op(), 0..80)) {
            let mut seq: Seq<Piece> = Seq::new();
            let mut plain: Vec<Piece> = Vec::new();
            for op in ops {
                let before = seq.clone();
                let before_plain = plain.clone();
                match op {
                    Op::Insert(at, piece) => {
                        let at = at.index(plain.len() + 1);
                        seq = seq.insert(at, piece).unwrap();
                        plain.insert(at, piece);
                    }
                    Op::Remove(at) if !plain.is_empty() => {
                        let at = at.index(plain.len());
                        seq = seq.remove(at).unwrap();
                        plain.remove(at);
                    }
                    Op::Update(at, width) if !plain.is_empty() => {
                        let at = at.index(plain.len());
                        seq = seq.update(at, |p| Piece { width, ..*p }).unwrap();
                        plain[at].width = width;
                    }
                    Op::SplitSwap(at) => {
                        let at = at.index(plain.len() + 1);
                        let (left, right) = seq.split_at(at).unwrap();
                        same(&left, &plain[..at])?;
                        same(&right, &plain[at..])?;
                        seq = right.concat(&left);
                        plain.rotate_left(at);
                    }
                    Op::Splice(a, b, items) => {
                        let a = a.index(plain.len() + 1);
                        let b = b.index(plain.len() + 1);
                        let (start, end) = (a.min(b), a.max(b));
                        seq = seq.splice(start..end, &items.iter().copied().collect()).unwrap();
                        plain.splice(start..end, items);
                    }
                    Op::Extend(items) => {
                        seq = seq.concat(&items.iter().copied().collect());
                        plain.extend(items);
                    }
                    Op::Remove(_) | Op::Update(..) => {}
                }
                same(&seq, &plain)?;
                same(&before, &before_plain)?;
                // What two versions share at each end is exactly what a plain comparison finds.
                let equal = |a: &Piece, b: &Piece| a == b;
                let front = before_plain.iter().zip(&plain).take_while(|(a, b)| a == b).count();
                let back = before_plain.iter().rev().zip(plain.iter().rev()).take_while(|(a, b)| a == b).count();
                prop_assert_eq!(before.common_prefix(&seq, &equal), front);
                prop_assert_eq!(before.common_suffix(&seq, &equal), back);
            }
            for index in 0..=plain.len() {
                prop_assert_eq!(seq.get(index), plain.get(index));
                let width: u64 = plain[..index].iter().map(|p| p.width).sum();
                prop_assert_eq!(seq.summary_before(index), Total { pieces: index, width });
                let tail: Vec<Piece> = seq.iter_from(index).copied().collect();
                prop_assert_eq!(&tail[..], &plain[index..]);
            }
            let total: u64 = plain.iter().map(|p| p.width).sum();
            for target in 0..=total + 1 {
                let mut start = 0u64;
                let mut right = plain.len();
                let mut left = plain.len();
                let (mut right_start, mut left_start) = (total, total);
                for (index, piece) in plain.iter().enumerate() {
                    let end = start + piece.width;
                    if end >= target && left == plain.len() {
                        (left, left_start) = (index, start);
                    }
                    if end > target && right == plain.len() {
                        (right, right_start) = (index, start);
                    }
                    start = end;
                }
                prop_assert_eq!(seq.seek(&Width(target), Bias::Left), Found { index: left, start: Width(left_start) });
                prop_assert_eq!(seq.seek(&Width(target), Bias::Right), Found { index: right, start: Width(right_start) });
            }
        }
    }

    #[test]
    fn rejects_indices_past_the_end() {
        let seq: Seq<Piece> = (0..10).map(|tag| Piece { tag, width: 1 }).collect();
        assert_eq!(seq.split_at(11).unwrap_err(), SeqError::OutOfBounds { index: 11, len: 10 });
        assert!(seq.insert(11, Piece { tag: 0, width: 0 }).is_err());
        assert!(seq.remove(10).is_err());
        assert!(seq.update(10, |p| *p).is_err());
        assert!(seq.get(10).is_none());
    }

    #[test]
    fn untouched_subtrees_are_shared() {
        let seq: Seq<Piece> = (0..1000).map(|tag| Piece { tag, width: 1 }).collect();
        let edited = seq.update(999, |p| Piece { width: 9, ..*p }).unwrap();
        let (Some(Node::Inner { children: a, .. }), Some(Node::Inner { children: b, .. })) =
            (seq.root.as_deref(), edited.root.as_deref())
        else {
            panic!("expected inner roots");
        };
        assert!(Arc::ptr_eq(&a[0], &b[0]));
        assert!(!Arc::ptr_eq(a.last().unwrap(), b.last().unwrap()));
        assert!(seq.ptr_eq(&seq.clone()));
        assert!(!seq.ptr_eq(&edited));
    }

    #[test]
    fn height_stays_logarithmic() {
        let mut seq: Seq<Piece> = Seq::new();
        for tag in 0..5000 {
            seq = seq.insert(seq.len() / 2, Piece { tag, width: 1 }).unwrap();
        }
        seq.check().unwrap();
        let height = seq.root.as_ref().unwrap().height();
        assert!(height <= 12, "height {height}");
    }
}
