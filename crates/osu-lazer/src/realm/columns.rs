//! Checked scalar columns. Only the requested fields of one leaf are live.

use super::{
    Error, Kind, Node, Reader, Sink, Strings,
    schema::{Columns, Type},
};

pub(super) struct Integers {
    data: Node,
    sentinel: Option<i64>,
}

impl Integers {
    pub(super) fn optional(&self, i: usize) -> Result<Option<i64>, Error> {
        let value = self.data.signed(i + usize::from(self.sentinel.is_some()))?;
        Ok((Some(value) != self.sentinel).then_some(value))
    }

    pub(super) fn get(&self, i: usize) -> Result<i64, Error> {
        self.optional(i)?.ok_or(Error::Invalid)
    }
}

pub(super) struct Dates {
    seconds: Node,
    nanos: Node,
}

impl Dates {
    pub(super) fn read<F: FnMut() -> bool>(
        r: &mut Reader<F>,
        time: Node,
        count: usize,
    ) -> Result<Self, Error> {
        if time.kind != Kind::Refs || time.len != 2 {
            return Err(Error::Invalid);
        }
        let seconds = r.child(&time, 0, Kind::Int)?;
        let nanos = r.child(&time, 1, Kind::Int)?;
        if seconds.len != count + 1 || nanos.len != count {
            return Err(Error::Invalid);
        }
        Ok(Self { seconds, nanos })
    }

    pub(super) fn millis(&self, i: usize) -> Result<i64, Error> {
        let sec = self.seconds.signed(i + 1)?;
        let ns = self.nanos.signed(i)?;
        if sec == self.seconds.signed(0)?
            || ns.unsigned_abs() >= 1_000_000_000
            || (sec != 0 && ns != 0 && sec.signum() != ns.signum())
        {
            return Err(Error::Invalid);
        }
        let value = sec
            .checked_mul(1000)
            .and_then(|ms| ms.checked_add(ns / 1_000_000))
            .ok_or(Error::Invalid)?;
        if !(-62_135_596_800_000..=253_402_300_799_999).contains(&value) {
            return Err(Error::Invalid);
        }
        Ok(value)
    }
}

impl<F: FnMut() -> bool> Columns<'_, F> {
    pub(super) fn text(&mut self, name: &str) -> Result<Strings, Error> {
        let (node, nullable) = self.read(name, Type::Text)?;
        let strings = self.r.strings(node, nullable)?;
        if strings.len() != self.leaf.len() {
            return Err(Error::Invalid);
        }
        Ok(strings)
    }

    pub(super) fn numbers(&mut self, name: &str) -> Result<Integers, Error> {
        let (node, nullable) = self.read(name, Type::Integer)?;
        if node.len != self.leaf.len() + usize::from(nullable) {
            return Err(Error::Invalid);
        }
        let data = node.require(Kind::Int)?;
        let sentinel = if nullable {
            Some(data.signed(0)?)
        } else {
            None
        };
        Ok(Integers { data, sentinel })
    }

    pub(super) fn dates(&mut self, name: &str) -> Result<Dates, Error> {
        let (time, _) = self.read(name, Type::Date)?;
        Dates::read(self.r, time, self.leaf.len())
    }

    pub(super) fn ids(&mut self) -> Result<Node, Error> {
        let (node, _) = self.read("ID", Type::Uuid)?;
        validate_ids(&node, self.leaf.len())?;
        Ok(node)
    }

    fn fixed(&mut self, name: &str, ty: Type, kind: Kind) -> Result<Node, Error> {
        let (data, _) = self.read(name, ty)?;
        if data.len != self.leaf.len() {
            return Err(Error::Invalid);
        }
        data.require(kind)
    }

    pub(super) fn flag(&mut self, name: &str) -> Result<Node, Error> {
        self.fixed(name, Type::Boolean, Kind::Int)
    }

    pub(super) fn double(&mut self, name: &str) -> Result<Node, Error> {
        self.fixed(name, Type::Double, Kind::Inline)
    }

    pub(super) fn link(&mut self, name: &str) -> Result<Node, Error> {
        self.fixed(name, Type::Link, Kind::Int)
    }

    pub(super) fn lists(&mut self, name: &str) -> Result<Node, Error> {
        self.fixed(name, Type::Links, Kind::Refs)
    }

    pub(super) fn file_keys(&mut self, lists: &Node, i: usize) -> Result<Vec<u64>, Error> {
        self.bounded_file_keys(lists, i, 100_000)
    }

    pub(super) fn bounded_file_keys(
        &mut self,
        lists: &Node,
        i: usize,
        max: usize,
    ) -> Result<Vec<u64>, Error> {
        let list = self.r.list(lists.get(i)?, super::ListType::Links)?;
        let len = list.len()?;
        if len > max {
            return Err(Error::Limit);
        }
        let mut keys = Vec::with_capacity(len);
        self.r.append(list, &mut Sink::Links(&mut keys), 0)?;
        Ok(keys)
    }
}

pub(super) fn validate_ids(node: &Node, count: usize) -> Result<(), Error> {
    if node.kind != Kind::Inline
        || node.data.len() != 16 * count + count.div_ceil(8)
        || (count > 0 && node.width != 1)
    {
        return Err(Error::Invalid);
    }
    Ok(())
}

impl Node {
    pub(super) fn flag(&self, i: usize) -> Result<bool, Error> {
        match self.get(i)? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Error::Invalid),
        }
    }

    pub(super) fn link(&self, i: usize) -> Result<Option<u64>, Error> {
        // Single object links reserve zero for null. Entries inside a list
        // store the key directly, and key zero is a valid destination.
        Ok(self.get(i)?.checked_sub(1))
    }

    pub(super) fn double(&self, i: usize) -> Result<f64, Error> {
        if self.width == 0 {
            return Ok(0.0);
        }
        if self.width != 8 || i >= self.len {
            return Err(Error::Invalid);
        }
        let raw = self.data.get(i * 8..i * 8 + 8).ok_or(Error::Invalid)?;
        Ok(f64::from_le_bytes(
            raw.try_into().map_err(|_| Error::Invalid)?,
        ))
    }
}
