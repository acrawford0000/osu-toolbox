//! Read-only collection subset adapted from Ohdmire/realm-db-reader
//! 21b7d2daee9b51059be604a3fe03a689e16ba9cf (MIT, see ../realm-db-reader.LICENSE).
//! Resolve the schema once. Visit only the selected table and decode leaf
//! values directly into the validated rows. Unknown layouts use Realm JS.
//! Malformed data, cancellation and budget failures never trigger a retry.

mod node;
#[cfg(test)]
mod tests;

use crate::{
    Collection, Error,
    collection::{MAX_COLLECTIONS, Rows},
};
use node::{Kind, Node, Reader};
use std::fs::File;

const MAX_DEPTH: usize = 8;
const MAX_FANOUT: usize = 1024;

pub(crate) fn read(
    file: File,
    cancel: &mut impl FnMut() -> bool,
) -> Result<Vec<Collection>, Error> {
    let (mut reader, group) = Reader::open(file, cancel)?;
    let names = reader.child(&group, 0, Kind::Inline)?;
    let tables = reader.child(&group, 1, Kind::Refs)?;
    if names.len != tables.len {
        return Err(Error::Invalid);
    }
    let mut found = None;
    for index in 0..names.len {
        if names.short(index)? == "class_BeatmapCollection" && found.replace(index).is_some() {
            return Err(Error::Invalid);
        }
    }
    let table = reader.child(&tables, found.ok_or(Error::Schema)?, Kind::Refs)?;
    let slots = reader.slots(&table)?;
    let cluster = reader.at(table.get(2)?)?;
    let mut rows = Rows::default();
    reader.cluster(cluster, &slots, &mut rows, None)?;
    rows.finish()
}

struct Slots {
    id: usize,
    name: usize,
    nullable_name: bool,
    hashes: usize,
    modified: usize,
}

impl<F: FnMut() -> bool> Reader<F> {
    fn slots(&mut self, table: &Node) -> Result<Slots, Error> {
        let spec = self.child(table, 0, Kind::Refs)?;
        let types = self.child(&spec, 0, Kind::Int)?;
        let names = self.child(&spec, 1, Kind::Inline)?;
        let attrs = self.child(&spec, 2, Kind::Int)?;
        let keys = self.child(&spec, 5, Kind::Int)?;
        if types.len != names.len || names.len != attrs.len || names.len != keys.len {
            return Err(Error::Invalid);
        }
        let mut slots = [0; 4];
        let mut nullable_name = false;
        let fields = [
            ("ID", 17, 0),
            ("Name", 2, 0),
            ("BeatmapMD5Hashes", 2, 32),
            ("LastModified", 8, 0),
        ];
        if names.len != fields.len() {
            return Err(Error::Schema);
        }
        for index in 0..names.len {
            let name = names.short(index)?;
            let field = fields
                .iter()
                .position(|f| f.0 == name)
                .ok_or(Error::Schema)?;
            let (_, ty, attr) = fields[field];
            let key = keys.get(index)?;
            // Bits 0..16 select a cluster slot, followed by six type and
            // eight attribute bits. The first leaf slot holds object keys.
            let slot = (key & 0xffff) as usize + 1;
            if slots[field] != 0
                || slots.contains(&slot)
                || types.get(index)? != (key >> 16) & 63
                || attrs.get(index)? & 0xf0 != (key >> 22) & 0xf0
            {
                return Err(Error::Invalid);
            }
            // Realm .NET marks both strings and list elements nullable even
            // for non-null C# declarations. Reject actual nulls when reading.
            let nullable = attrs.get(index)? & 16 != 0;
            if field == 1 {
                nullable_name = nullable;
            }
            if types.get(index)? != ty
                || attrs.get(index)? & 0xe0 != attr
                || (nullable && ty != 2)
                || (field == 0 && table.tagged(11)? != key)
            {
                return Err(Error::Schema);
            }
            slots[field] = slot;
        }
        let [id, name, hashes, modified] = slots;
        Ok(Slots {
            id,
            name,
            nullable_name,
            hashes,
            modified,
        })
    }

    fn cluster(
        &mut self,
        node: Node,
        slots: &Slots,
        rows: &mut Rows,
        expected_depth: Option<usize>,
    ) -> Result<(), Error> {
        if node.kind != Kind::Branch {
            if expected_depth.is_some_and(|d| d != 0) {
                return Err(Error::Invalid);
            }
            return self.leaf(node.require(Kind::Refs)?, slots, rows);
        }
        let depth = to_usize(node.tagged(1)?)?;
        let total = to_usize(node.tagged(2)?)?;
        if depth > MAX_DEPTH || total > MAX_COLLECTIONS - rows.len() {
            return Err(Error::Limit);
        }
        if depth == 0
            || expected_depth.is_some_and(|d| d != depth)
            || !(4..=MAX_FANOUT + 3).contains(&node.len)
        {
            return Err(Error::Invalid);
        }
        if node.get(0)? != 0 {
            check_keys(&self.child(&node, 0, Kind::Int)?, node.len - 3)?;
        }
        let start = rows.len();
        for i in 3..node.len {
            let child = self.at(node.get(i)?)?;
            self.cluster(child, slots, rows, Some(depth - 1))?;
        }
        if rows.len() - start != total {
            return Err(Error::Invalid);
        }
        Ok(())
    }

    fn leaf(&mut self, leaf: Node, slots: &Slots, rows: &mut Rows) -> Result<(), Error> {
        let count = if leaf.get(0)? & 1 != 0 {
            to_usize(leaf.tagged(0)?)?
        } else {
            let keys = self.child(&leaf, 0, Kind::Int)?;
            check_keys(&keys, keys.len)?;
            keys.len
        };
        if count > MAX_FANOUT || count > MAX_COLLECTIONS - rows.len() {
            return Err(Error::Limit);
        }
        let ids = self.child(&leaf, slots.id, Kind::Inline)?;
        let name_node = self.at(leaf.get(slots.name)?)?;
        if slots.nullable_name
            && count > 0
            && name_node.kind == Kind::Inline
            && name_node.width == 0
        {
            return Err(Error::Invalid);
        }
        let names = self.strings(name_node)?;
        let lists = self.child(&leaf, slots.hashes, Kind::Refs)?;
        let time = self.child(&leaf, slots.modified, Kind::Refs)?;
        let seconds = self.child(&time, 0, Kind::Int)?;
        let nanos = self.child(&time, 1, Kind::Int)?;
        if ids.data.len() != 16 * count + count.div_ceil(8)
            || (count > 0 && ids.width != 1)
            || names.len() != count
            || lists.len != count
            || time.len != 2
            || seconds.len != count + 1
            || nanos.len != count
        {
            return Err(Error::Invalid);
        }
        for i in 0..count {
            let sec = seconds.signed(i + 1)?;
            let ns = nanos.signed(i)?;
            if sec == seconds.signed(0)?
                || ns.unsigned_abs() >= 1_000_000_000
                || (sec != 0 && ns != 0 && sec.signum() != ns.signum())
            {
                return Err(Error::Invalid);
            }
            let modified = sec
                .checked_mul(1000)
                .and_then(|ms| ms.checked_add(ns / 1_000_000))
                .ok_or(Error::Invalid)?;
            let list = self.list(lists.get(i)?)?;
            rows.begin(uuid(&ids.data, i)?, names.get(i)?, modified, list.len()?)?;
            self.append(list, rows, 0)?;
        }
        Ok(())
    }

    fn strings(&mut self, node: Node) -> Result<Strings, Error> {
        match node.kind {
            Kind::Inline => Ok(Strings::Inline(node)),
            // Individual large blobs use a different representation.
            Kind::BigStrings => Err(Error::Schema),
            Kind::Refs if (2..=3).contains(&node.len) => {
                let offsets = self.child(&node, 0, Kind::Int)?;
                let blob = self.child(&node, 1, Kind::Blob)?;
                if node.len == 3 {
                    let nulls = self.child(&node, 2, Kind::Int)?;
                    if nulls.len != offsets.len {
                        return Err(Error::Invalid);
                    }
                    for i in 0..nulls.len {
                        if nulls.get(i)? != 0 {
                            return Err(Error::Invalid);
                        }
                    }
                }
                if offsets.len == 0 && blob.len != 0
                    || offsets.len > 0 && to_usize(offsets.get(offsets.len - 1)?)? != blob.len
                {
                    return Err(Error::Invalid);
                }
                Ok(Strings::Blobs {
                    offsets,
                    bytes: blob.data,
                })
            }
            _ => Err(Error::Invalid),
        }
    }

    fn list(&mut self, offset: u64) -> Result<List, Error> {
        if offset == 0 {
            return Ok(List::Empty);
        }
        let node = self.at(offset)?;
        if node.kind != Kind::Branch {
            return self.strings(node).map(List::Leaf);
        }
        if !(3..=MAX_FANOUT + 2).contains(&node.len) {
            return Err(Error::Invalid);
        }
        Ok(List::Branch(node))
    }

    // A list B+tree uses child slots 1..len-1, unlike a table cluster.
    // Check every child's cumulative count as well as the final tagged total.
    fn append(&mut self, list: List, rows: &mut Rows, depth: usize) -> Result<usize, Error> {
        if depth > MAX_DEPTH {
            return Err(Error::Limit);
        }
        let count = list.len()?;
        match list {
            List::Empty => {}
            List::Leaf(values) => {
                if count > MAX_FANOUT {
                    return Err(Error::Limit);
                }
                for i in 0..count {
                    rows.member(values.get(i)?)?;
                }
            }
            List::Branch(node) => {
                let offsets = if node.get(0)? & 1 == 0 {
                    let offsets = self.child(&node, 0, Kind::Int)?;
                    if offsets.len != node.len - 3 {
                        return Err(Error::Invalid);
                    }
                    Some(offsets)
                } else {
                    None
                };
                let mut used = 0;
                for i in 1..node.len - 1 {
                    let child = self.list(node.get(i)?)?;
                    if child.len()? == 0 || child.len()? > count - used {
                        return Err(Error::Invalid);
                    }
                    used += self.append(child, rows, depth + 1)?;
                    let expected = if i == node.len - 2 {
                        count
                    } else if let Some(offsets) = &offsets {
                        to_usize(offsets.get(i - 1)?)?
                    } else {
                        to_usize(node.tagged(0)?)?
                            .checked_mul(i)
                            .ok_or(Error::Invalid)?
                    };
                    if used != expected {
                        return Err(Error::Invalid);
                    }
                }
            }
        }
        Ok(count)
    }
}

enum List {
    Empty,
    Leaf(Strings),
    Branch(Node),
}

impl List {
    fn len(&self) -> Result<usize, Error> {
        match self {
            Self::Empty => Ok(0),
            Self::Leaf(values) => Ok(values.len()),
            Self::Branch(node) => to_usize(node.tagged(node.len - 1)?),
        }
    }
}

enum Strings {
    Inline(Node),
    Blobs { offsets: Node, bytes: Vec<u8> },
}

impl Strings {
    fn len(&self) -> usize {
        match self {
            Self::Inline(node) => node.len,
            Self::Blobs { offsets, .. } => offsets.len,
        }
    }

    fn get(&self, i: usize) -> Result<&str, Error> {
        match self {
            Self::Inline(node) => node.short(i),
            Self::Blobs { offsets, bytes } => {
                let start = if i == 0 {
                    0
                } else {
                    to_usize(offsets.get(i - 1)?)?
                };
                let end = to_usize(offsets.get(i)?)?;
                let text = bytes
                    .get(start..end)
                    .and_then(|s| s.strip_suffix(&[0]))
                    .ok_or(Error::Invalid)?;
                str::from_utf8(text).map_err(|_| Error::Invalid)
            }
        }
    }
}

fn to_usize(n: u64) -> Result<usize, Error> {
    usize::try_from(n).map_err(|_| Error::Limit)
}

fn check_keys(keys: &Node, count: usize) -> Result<(), Error> {
    if count > MAX_FANOUT || keys.len != count {
        return Err(Error::Invalid);
    }
    for i in 1..count {
        if keys.get(i - 1)? >= keys.get(i)? {
            return Err(Error::Invalid);
        }
    }
    Ok(())
}

fn uuid(bytes: &[u8], row: usize) -> Result<String, Error> {
    // Each block starts with a bitmap of nulls, followed by up to eight UUIDs.
    let base = row / 8 * 129;
    if bytes.get(base).ok_or(Error::Invalid)? & (1 << (row % 8)) != 0 {
        return Err(Error::Invalid);
    }
    let start = base + 1 + row % 8 * 16;
    let raw = bytes.get(start..start + 16).ok_or(Error::Invalid)?;
    let mut text = format!(
        "{:032x}",
        u128::from_be_bytes(raw.try_into().map_err(|_| Error::Invalid)?)
    );
    for pos in [8, 13, 18, 23] {
        text.insert(pos, '-');
    }
    Ok(text)
}
