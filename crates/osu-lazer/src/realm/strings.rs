//! Decode Realm short strings, shared blob slices and large per-value blobs.

use super::{Error, Kind, MAX_FANOUT, Node, Reader, to_usize};

pub(super) enum Strings {
    Inline {
        node: Node,
        nullable: bool,
    },
    Blobs {
        offsets: Node,
        bytes: Vec<u8>,
        nulls: Option<Node>,
    },
    Large(Vec<Option<Box<str>>>),
}

impl<F: FnMut() -> bool> Reader<F> {
    pub(super) fn strings(&mut self, node: Node, nullable: bool) -> Result<Strings, Error> {
        match node.kind {
            Kind::Inline => Ok(Strings::Inline { node, nullable }),
            Kind::BigStrings => {
                if node.len > MAX_FANOUT {
                    return Err(Error::Limit);
                }
                let mut values = Vec::with_capacity(node.len);
                let mut remaining = 16 * 1024 * 1024_usize;
                for i in 0..node.len {
                    let offset = node.get(i)?;
                    if offset == 0 && nullable {
                        values.push(None);
                        continue;
                    }
                    let mut value = self.at(offset)?;
                    if value.kind == Kind::NullBlob && nullable {
                        values.push(None);
                        continue;
                    }
                    if value.kind != Kind::Blob || value.data.pop() != Some(0) {
                        return Err(Error::Invalid);
                    }
                    remaining = remaining
                        .checked_sub(value.data.len())
                        .ok_or(Error::Limit)?;
                    let text = String::from_utf8(value.data).map_err(|_| Error::Invalid)?;
                    values.push(Some(text.into_boxed_str()));
                }
                Ok(Strings::Large(values))
            }
            Kind::Refs if (2..=3).contains(&node.len) => {
                let offsets = self.child(&node, 0, Kind::Int)?;
                let blob = self.child(&node, 1, Kind::Blob)?;
                let nulls = if node.len == 3 {
                    let nulls = self.child(&node, 2, Kind::Int)?;
                    if nulls.len != offsets.len {
                        return Err(Error::Invalid);
                    }
                    for i in 0..nulls.len {
                        if nulls.get(i)? > u64::from(nullable) {
                            return Err(Error::Invalid);
                        }
                    }
                    Some(nulls)
                } else {
                    None
                };
                if offsets.len == 0 && blob.len != 0
                    || offsets.len > 0 && to_usize(offsets.get(offsets.len - 1)?)? != blob.len
                {
                    return Err(Error::Invalid);
                }
                Ok(Strings::Blobs {
                    offsets,
                    bytes: blob.data,
                    nulls,
                })
            }
            _ => Err(Error::Invalid),
        }
    }
}

impl Strings {
    pub(super) fn len(&self) -> usize {
        match self {
            Self::Inline { node, .. } => node.len,
            Self::Blobs { offsets, .. } => offsets.len,
            Self::Large(values) => values.len(),
        }
    }

    pub(super) fn get(&self, i: usize) -> Result<&str, Error> {
        self.optional(i)?.ok_or(Error::Invalid)
    }

    pub(super) fn optional(&self, i: usize) -> Result<Option<&str>, Error> {
        match self {
            Self::Inline { node, nullable } => node.short_value(i, *nullable),
            Self::Large(values) => Ok(values.get(i).ok_or(Error::Invalid)?.as_deref()),
            Self::Blobs {
                offsets,
                bytes,
                nulls,
            } => {
                let start = if i == 0 {
                    0
                } else {
                    to_usize(offsets.get(i - 1)?)?
                };
                let end = to_usize(offsets.get(i)?)?;
                let data = bytes.get(start..end).ok_or(Error::Invalid)?;
                if let Some(nulls) = nulls
                    && nulls.get(i)? != 0
                {
                    return Ok(None);
                }
                let text = data.strip_suffix(&[0]).ok_or(Error::Invalid)?;
                str::from_utf8(text).map(Some).map_err(|_| Error::Invalid)
            }
        }
    }
}
