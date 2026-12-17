//! Checked node and slot access for the subset of Realm format 24 used here.
//! Based on realm-db-reader's Header, NodeHeader and ArrayStringShort. See
//! the parent module for the pinned revision and license.

use crate::{Error, checkpoint};
use std::{
    collections::HashSet,
    fs::File,
    io::{BufReader, Read},
};

const HEADER: u64 = 24;
const MAX_NODES: usize = 300_000;
const MAX_NODE_BYTES: usize = 256 * 1024;
const READ_BUDGET: usize = 192 * 1024 * 1024;

pub(super) struct Reader<F> {
    input: BufReader<File>,
    position: u64,
    length: u64,
    visited: HashSet<u64>,
    max_nodes: usize,
    budget: usize,
    cancel: F,
}

impl<F: FnMut() -> bool> Reader<F> {
    pub(super) fn open(file: File, cancel: F) -> Result<(Self, Node), Error> {
        let (reader, group, _) = Self::open_with_header(file, cancel)?;
        Ok((reader, group))
    }

    pub(super) fn open_with_header(file: File, cancel: F) -> Result<(Self, Node, [u8; 24]), Error> {
        let length = file.metadata().map_err(|_| Error::Workspace)?.len();
        let mut input = BufReader::new(file);
        let mut header = [0; 24];
        input.read_exact(&mut header).map_err(|_| Error::Invalid)?;
        if &header[16..20] != b"T-DB" || header[23] & !1 != 0 || !length.is_multiple_of(8) {
            return Err(Error::Invalid);
        }
        let active = usize::from(header[23] & 1);
        let top = u64::from_le_bytes(
            header[8 * active..8 * active + 8]
                .try_into()
                .map_err(|_| Error::Invalid)?,
        );
        if top < HEADER || !top.is_multiple_of(8) || top >= length {
            return Err(Error::Invalid);
        }
        match header[20 + active] {
            24 => {}
            20..=23 | 25 => return Err(Error::Schema),
            _ => return Err(Error::Invalid),
        }
        let mut reader = Self {
            input,
            position: HEADER,
            length,
            visited: HashSet::new(),
            max_nodes: MAX_NODES,
            budget: READ_BUDGET,
            cancel,
        };
        let group = reader.at(top)?.require(Kind::Refs)?;
        let logical = group.tagged(2)?;
        if logical < reader.position || logical > length || !logical.is_multiple_of(8) {
            return Err(Error::Invalid);
        }
        reader.length = logical;
        Ok((reader, group, header))
    }

    // Game tables include a separate blob node for almost every SHA-256,
    // plus one link-list tree per set or replay. Keep collection-only limits.
    pub(super) fn game_tables(&mut self) {
        self.max_nodes = 4_000_000;
        self.budget = 1024 * 1024 * 1024;
    }

    pub(super) fn poll(&mut self) -> Result<(), Error> {
        checkpoint(&mut self.cancel)
    }

    pub(super) fn child(&mut self, parent: &Node, slot: usize, kind: Kind) -> Result<Node, Error> {
        self.at(parent.get(slot)?)?.require(kind)
    }

    pub(super) fn at(&mut self, offset: u64) -> Result<Node, Error> {
        if self.visited.len().is_multiple_of(64) {
            checkpoint(&mut self.cancel)?;
        }
        if self.visited.len() >= self.max_nodes {
            return Err(Error::Limit);
        }
        // A tree cannot reuse a child. This also catches cycles before descent.
        if offset < HEADER
            || offset >= self.length
            || !offset.is_multiple_of(8)
            || !self.visited.insert(offset)
        {
            return Err(Error::Invalid);
        }
        let delta = i64::try_from(i128::from(offset) - i128::from(self.position))
            .map_err(|_| Error::Invalid)?;
        self.input
            .seek_relative(delta)
            .map_err(|_| Error::Workspace)?;
        let mut header = [0; 8];
        self.input
            .read_exact(&mut header)
            .map_err(|_| Error::Invalid)?;
        let (kind, len, width, bytes) = layout(header)?;
        self.budget = self.budget.checked_sub(bytes + 8).ok_or(Error::Limit)?;
        self.position = offset
            .checked_add((8 + bytes) as u64)
            .ok_or(Error::Invalid)?;
        if self.position > self.length {
            return Err(Error::Invalid);
        }
        let mut data = vec![0; bytes];
        self.input
            .read_exact(&mut data)
            .map_err(|_| Error::Invalid)?;
        Ok(Node {
            kind,
            len,
            width,
            data,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Int,
    Refs,
    Branch,
    Inline,
    Blob,
    BigStrings,
    NullBlob,
}

fn layout(header: [u8; 8]) -> Result<(Kind, usize, usize, usize), Error> {
    if &header[..4] != b"AAAA" {
        return Err(Error::Invalid);
    }
    let flags = header[4];
    // The node count is big-endian. The integer payload is little-endian.
    let len = u32::from_be_bytes([0, header[5], header[6], header[7]]) as usize;
    let width = (1_usize << (flags & 7)) >> 1;
    let kind = match flags & !7 {
        0x00 => Kind::Int,
        0x40 => Kind::Refs,
        0xc0 => Kind::Branch,
        0x08 => Kind::Inline,
        0x10 if width == 1 => Kind::Blob,
        0x60 => Kind::BigStrings,
        0x30 if width == 1 => Kind::NullBlob,
        _ => return Err(Error::Invalid),
    };
    // At most 24 bits of count times 64 bits/bytes per item.
    let bytes = match kind {
        Kind::Inline | Kind::Blob | Kind::NullBlob => len * width,
        _ => (len * width).div_ceil(8),
    };
    if bytes > MAX_NODE_BYTES || (kind != Kind::Blob && len > 65_536) {
        return Err(Error::Limit);
    }
    Ok((kind, len, width, bytes))
}

pub(super) struct Node {
    pub(super) kind: Kind,
    pub(super) len: usize,
    pub(super) width: usize,
    pub(super) data: Vec<u8>,
}

impl Node {
    pub(super) fn require(self, kind: Kind) -> Result<Self, Error> {
        if self.kind != kind {
            return Err(Error::Invalid);
        }
        Ok(self)
    }

    pub(super) fn get(&self, index: usize) -> Result<u64, Error> {
        if index >= self.len
            || !matches!(
                self.kind,
                Kind::Int | Kind::Refs | Kind::Branch | Kind::BigStrings
            )
        {
            return Err(Error::Invalid);
        }
        let bit = index * self.width;
        let start = bit / 8;
        match self.width {
            0 => Ok(0),
            1 | 2 | 4 => {
                let byte = self.data.get(start).ok_or(Error::Invalid)?;
                Ok(u64::from((byte >> (bit % 8)) & ((1 << self.width) - 1)))
            }
            width => {
                let mut value = [0; 8];
                let size = width / 8;
                let bytes = self.data.get(start..start + size).ok_or(Error::Invalid)?;
                value[..size].copy_from_slice(bytes);
                Ok(u64::from_le_bytes(value))
            }
        }
    }

    pub(super) fn signed(&self, index: usize) -> Result<i64, Error> {
        let bits = self.get(index)?;
        // Widths up through four are unsigned. Wider integers are signed.
        let shift = if self.width < 8 { 0 } else { 64 - self.width };
        Ok(i64::from_le_bytes((bits << shift).to_le_bytes()) >> shift)
    }

    pub(super) fn tagged(&self, index: usize) -> Result<u64, Error> {
        let value = self.get(index)?;
        if value & 1 == 0 {
            return Err(Error::Invalid);
        }
        Ok(value >> 1)
    }

    pub(super) fn short(&self, index: usize) -> Result<&str, Error> {
        self.short_value(index, false)?.ok_or(Error::Invalid)
    }

    pub(super) fn short_value(&self, index: usize, nullable: bool) -> Result<Option<&str>, Error> {
        if index >= self.len || self.kind != Kind::Inline {
            return Err(Error::Invalid);
        }
        if self.width == 0 {
            return Ok((!nullable).then_some(""));
        }
        let start = index * self.width;
        let item = self
            .data
            .get(start..start + self.width)
            .ok_or(Error::Invalid)?;
        let (&padding, body) = item.split_last().ok_or(Error::Invalid)?;
        if nullable && usize::from(padding) == self.width {
            return Ok(None);
        }
        let length = body
            .len()
            .checked_sub(usize::from(padding))
            .ok_or(Error::Invalid)?;
        str::from_utf8(&body[..length])
            .map(Some)
            .map_err(|_| Error::Invalid)
    }
}
