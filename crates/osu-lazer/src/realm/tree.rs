//! Ordered cluster traversal and object keys. A link targets an object's
//! persistent key, not the row's ordinal after renames, splits or deletion.

use super::{Error, Kind, MAX_DEPTH, MAX_FANOUT, Node, Reader, to_usize};

pub(super) struct Leaf {
    pub(super) node: Node,
    pub(super) keys: Vec<u64>,
}

impl Leaf {
    pub(super) fn len(&self) -> usize {
        self.keys.len()
    }
}

struct Scan {
    limit: usize,
    seen: usize,
    last: Option<u64>,
}

impl<F: FnMut() -> bool> Reader<F> {
    pub(super) fn scan(
        &mut self,
        root: u64,
        limit: usize,
        mut visit: impl FnMut(&mut Self, &Leaf) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let mut scan = Scan {
            limit,
            seen: 0,
            last: None,
        };
        self.walk(root, 0, None, &mut scan, &mut visit)
    }

    fn walk(
        &mut self,
        offset: u64,
        base: u64,
        expected_depth: Option<usize>,
        scan: &mut Scan,
        visit: &mut impl FnMut(&mut Self, &Leaf) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let node = self.at(offset)?;
        if node.kind != Kind::Branch {
            if expected_depth.is_some_and(|d| d != 0) {
                return Err(Error::Invalid);
            }
            let node = node.require(Kind::Refs)?;
            let explicit = if node.get(0)? & 1 == 0 {
                Some(self.child(&node, 0, Kind::Int)?)
            } else {
                None
            };
            let count = match &explicit {
                Some(keys) => keys.len,
                None => to_usize(node.tagged(0)?)?,
            };
            if count > MAX_FANOUT || count > scan.limit - scan.seen {
                return Err(Error::Limit);
            }
            let mut keys = Vec::with_capacity(count);
            for i in 0..count {
                let key = base
                    .checked_add(relative_key(explicit.as_ref(), i, 0)?)
                    .ok_or(Error::Invalid)?;
                if key > i64::MAX as u64 || scan.last.is_some_and(|last| last >= key) {
                    return Err(Error::Invalid);
                }
                scan.last = Some(key);
                keys.push(key);
            }
            scan.seen += count;
            return visit(self, &Leaf { node, keys });
        }
        let depth = to_usize(node.tagged(1)?)?;
        let total = to_usize(node.tagged(2)?)?;
        if depth > MAX_DEPTH || total > scan.limit - scan.seen {
            return Err(Error::Limit);
        }
        if depth == 0
            || expected_depth.is_some_and(|d| d != depth)
            || !(4..=MAX_FANOUT + 3).contains(&node.len)
        {
            return Err(Error::Invalid);
        }
        let offsets = if node.get(0)? != 0 {
            let offsets = self.child(&node, 0, Kind::Int)?;
            if offsets.len != node.len - 3 {
                return Err(Error::Invalid);
            }
            Some(offsets)
        } else {
            None
        };
        let start = scan.seen;
        for i in 3..node.len {
            let relative = relative_key(offsets.as_ref(), i - 3, depth)?;
            let child_base = base.checked_add(relative).ok_or(Error::Invalid)?;
            self.walk(node.get(i)?, child_base, Some(depth - 1), scan, visit)?;
        }
        if scan.seen - start != total {
            return Err(Error::Invalid);
        }
        Ok(())
    }
}

fn relative_key(offsets: Option<&Node>, index: usize, depth: usize) -> Result<u64, Error> {
    if let Some(offsets) = offsets {
        offsets.get(index)
    } else {
        // Standard Realm Core cluster nodes advance by eight bits per level.
        let scale = 1_u64.checked_shl((depth * 8) as u32).ok_or(Error::Limit)?;
        scale.checked_mul(index as u64).ok_or(Error::Invalid)
    }
}
