//! Read-only Realm format 24 subset adapted from Ohdmire/realm-db-reader
//! 21b7d2daee9b51059be604a3fe03a689e16ba9cf (MIT, see ../realm-db-reader.LICENSE).
//! Resolve the schema once. Visit only the selected table and decode leaf
//! values directly into the validated rows. Unknown layouts return schema errors.
//! Malformed data, cancellation and budget failures never trigger a retry.

mod columns;
pub(crate) mod game;
mod gameplay_budget;
pub(crate) mod mapsets;
mod node;
mod schema;
mod score;
pub(crate) mod skins;
mod strings;
mod tree;
use strings::Strings;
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

pub(crate) fn revision(file: File) -> Result<Vec<u8>, Error> {
    // Include the group itself in case a subsequent commit reuses a top ref.
    let (_, group, header) = Reader::open_with_header(file, || false)?;
    let mut bytes = Vec::with_capacity(header.len() + group.data.len() + 24);
    bytes.extend(header);
    bytes.extend(group.data);
    Ok(bytes)
}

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
        if schema::table_name(&names, &tables, index)? == Some("class_BeatmapCollection")
            && found.replace(index).is_some()
        {
            return Err(Error::Invalid);
        }
    }
    let table = reader.child(&tables, found.ok_or(Error::Schema)?, Kind::Refs)?;
    let slots = reader.slots(&table)?;
    let mut rows = Rows::default();
    reader.scan(table.get(2)?, MAX_COLLECTIONS, |reader, leaf| {
        reader.leaf(leaf, &slots, &mut rows)
    })?;
    rows.finish()
}

struct Slots {
    id: usize,
    name: usize,
    nullable_name: bool,
    hashes: usize,
    nullable_hashes: bool,
    modified: usize,
}

impl<F: FnMut() -> bool> Reader<F> {
    fn slots(&mut self, table: &Node) -> Result<Slots, Error> {
        use schema::{Type, fields, require};
        let fields = fields(self, table)?;
        let id = require(&fields, "ID", Type::Uuid)?;
        let name = require(&fields, "Name", Type::Text)?;
        let hashes = require(&fields, "BeatmapMD5Hashes", Type::TextList)?;
        let modified = require(&fields, "LastModified", Type::Date)?;
        if id.nullable || modified.nullable || table.tagged(11)? != id.key {
            return Err(Error::Schema);
        }
        Ok(Slots {
            id: id.slot,
            name: name.slot,
            nullable_name: name.nullable,
            hashes: hashes.slot,
            nullable_hashes: hashes.nullable,
            modified: modified.slot,
        })
    }

    fn leaf(&mut self, leaf: &tree::Leaf, slots: &Slots, rows: &mut Rows) -> Result<(), Error> {
        let count = leaf.len();
        let leaf = &leaf.node;
        let ids = self.child(leaf, slots.id, Kind::Inline)?;
        let name_node = self.at(leaf.get(slots.name)?)?;
        let names = self.strings(name_node, slots.nullable_name)?;
        let lists = self.child(leaf, slots.hashes, Kind::Refs)?;
        let time = self.child(leaf, slots.modified, Kind::Refs)?;
        let dates = columns::Dates::read(self, time, count)?;
        columns::validate_ids(&ids, count)?;
        if names.len() != count || lists.len != count {
            return Err(Error::Invalid);
        }
        for i in 0..count {
            let modified = dates.millis(i)?;
            let list = self.list(
                lists.get(i)?,
                ListType::Hashes {
                    nullable: slots.nullable_hashes,
                },
            )?;
            rows.begin(uuid(&ids.data, i)?, names.get(i)?, modified, list.len()?)?;
            self.append(list, &mut Sink::Hashes(rows), 0)?;
        }
        Ok(())
    }

    fn list(&mut self, offset: u64, ty: ListType) -> Result<List, Error> {
        if offset == 0 {
            return Ok(List::Empty);
        }
        let node = self.at(offset)?;
        if node.kind != Kind::Branch {
            return match ty {
                ListType::Links => node.require(Kind::Int).map(List::Links),
                ListType::Hashes { nullable } => self.strings(node, nullable).map(List::Leaf),
            };
        }
        if !(3..=MAX_FANOUT + 2).contains(&node.len) {
            return Err(Error::Invalid);
        }
        Ok(List::Branch(node, ty))
    }

    // A list B+tree uses child slots 1..len-1, unlike a table cluster.
    // Check every child's cumulative count as well as the final tagged total.
    fn append(&mut self, list: List, sink: &mut Sink<'_>, depth: usize) -> Result<usize, Error> {
        if depth > MAX_DEPTH {
            return Err(Error::Limit);
        }
        let count = list.len()?;
        match list {
            List::Empty => {}
            List::Links(keys) => {
                let Sink::Links(output) = sink else {
                    return Err(Error::Invalid);
                };
                if count > MAX_FANOUT {
                    return Err(Error::Limit);
                }
                for i in 0..count {
                    output.push(u64::try_from(keys.signed(i)?).map_err(|_| Error::Invalid)?);
                }
            }
            List::Leaf(values) => {
                let Sink::Hashes(rows) = sink else {
                    return Err(Error::Invalid);
                };
                if count > MAX_FANOUT {
                    return Err(Error::Limit);
                }
                for i in 0..count {
                    match values.optional(i)? {
                        Some(value) => rows.member(value)?,
                        None => rows.empty_slot()?,
                    }
                }
            }
            List::Branch(node, ty) => {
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
                    let child = self.list(node.get(i)?, ty)?;
                    if child.len()? == 0 || child.len()? > count - used {
                        return Err(Error::Invalid);
                    }
                    used += self.append(child, sink, depth + 1)?;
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

enum Sink<'a> {
    Hashes(&'a mut Rows),
    Links(&'a mut Vec<u64>),
}

#[derive(Clone, Copy)]
enum ListType {
    Links,
    Hashes { nullable: bool },
}

enum List {
    Links(Node),
    Empty,
    Leaf(Strings),
    Branch(Node, ListType),
}

impl List {
    fn len(&self) -> Result<usize, Error> {
        match self {
            Self::Empty => Ok(0),
            Self::Links(keys) => Ok(keys.len),
            Self::Leaf(values) => Ok(values.len()),
            Self::Branch(node, _) => to_usize(node.tagged(node.len - 1)?),
        }
    }
}

fn to_usize(n: u64) -> Result<usize, Error> {
    usize::try_from(n).map_err(|_| Error::Limit)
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
