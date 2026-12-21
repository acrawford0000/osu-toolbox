//! Map Realm schema names to column keys and declared link targets.
//! Names omit backlinks. The key's low bits index both the leaf and the
//! opposite-table array, so a column's position in the spec is insufficient.

use super::{Error, Kind, Node, Reader, tree::Leaf};
use std::collections::{HashMap, HashSet};

pub(super) struct Catalog {
    names: HashMap<String, u64>,
    tables: HashMap<u64, Node>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Type {
    Integer,
    Boolean,
    Text,
    Date,
    Double,
    Link,
    Links,
    Uuid,
    TextList,
    Other,
}

#[derive(Clone, Copy)]
pub(super) struct Field {
    pub(super) slot: usize,
    pub(super) nullable: bool,
    pub(super) key: u64,
    kind: Type,
    target: Option<u64>,
}

pub(super) struct Table {
    key: u64,
    root: u64,
    fields: HashMap<String, Field>,
}

/// Group::remove_table clears the name and replaces the reference with
/// a tagged 15-bit generation. A named slot must still point at a table.
pub(super) fn table_name<'a>(
    names: &'a Node,
    refs: &Node,
    index: usize,
) -> Result<Option<&'a str>, Error> {
    let value = refs.get(index)?;
    if value & 1 == 0 {
        return names.short(index).map(Some);
    }
    if value >> 1 > 0x7fff
        || names
            .short_value(index, true)?
            .is_some_and(|s| !s.is_empty())
    {
        return Err(Error::Invalid);
    }
    Ok(None)
}

impl Catalog {
    pub(super) fn read<F: FnMut() -> bool>(r: &mut Reader<F>, group: &Node) -> Result<Self, Error> {
        let names = r.child(group, 0, Kind::Inline)?;
        let refs = r.child(group, 1, Kind::Refs)?;
        if names.len != refs.len {
            return Err(Error::Invalid);
        }
        if names.len > 1024 {
            return Err(Error::Limit);
        }
        let mut catalog = Self {
            names: HashMap::new(),
            tables: HashMap::new(),
        };
        for i in 0..names.len {
            let Some(name) = table_name(&names, &refs, i)? else {
                continue;
            };
            let table = r.child(&refs, i, Kind::Refs)?;
            let key = table.tagged(3)?;
            if table.len > 64
                || key > u64::from(u32::MAX)
                || catalog.names.insert(name.to_owned(), key).is_some()
                || catalog.tables.insert(key, table).is_some()
            {
                return Err(Error::Invalid);
            }
        }
        Ok(catalog)
    }

    pub(super) fn named<F: FnMut() -> bool>(
        &self,
        r: &mut Reader<F>,
        name: &str,
    ) -> Result<Table, Error> {
        let key = self.names.get(name).ok_or(Error::Schema)?;
        self.load(r, *key)
    }

    pub(super) fn linked<F: FnMut() -> bool>(
        &self,
        r: &mut Reader<F>,
        from: &Table,
        name: &str,
        many: bool,
    ) -> Result<Table, Error> {
        self.load(r, from.target(name, many)?)
    }

    fn load<F: FnMut() -> bool>(&self, r: &mut Reader<F>, key: u64) -> Result<Table, Error> {
        let table = self.tables.get(&key).ok_or(Error::Invalid)?;
        let fields = fields(r, table)?;
        Ok(Table {
            key,
            root: table.get(2)?,
            fields,
        })
    }
}

pub(super) fn fields<F: FnMut() -> bool>(
    r: &mut Reader<F>,
    table: &Node,
) -> Result<HashMap<String, Field>, Error> {
    let spec = r.child(table, 0, Kind::Refs)?;
    let types = r.child(&spec, 0, Kind::Int)?;
    let names = r.child(&spec, 1, Kind::Inline)?;
    let attrs = r.child(&spec, 2, Kind::Int)?;
    let keys = r.child(&spec, 5, Kind::Int)?;
    if types.len != attrs.len || keys.len != attrs.len || names.len > keys.len {
        return Err(Error::Invalid);
    }
    if keys.len > 4096 {
        return Err(Error::Limit);
    }
    let targets = match table.get(7)? {
        0 => None,
        at => Some(r.at(at)?.require(Kind::Int)?),
    };
    let mut fields = HashMap::with_capacity(names.len);
    let mut slots = HashSet::with_capacity(keys.len);
    for index in 0..keys.len {
        let key = keys.get(index)?;
        let ty = types.get(index)?;
        let flags = attrs.get(index)?;
        // Older Realm Core versions used column type 13 for link lists.
        // As in Spec::migrate_column_keys(), treat it as Link only when the
        // attribute and the stored ColKey both describe a list of links.
        let ty = if ty == 13 && flags & 0xe0 == 32 {
            12
        } else {
            ty
        };
        let slot = (key & 0xffff) as usize;
        if !slots.insert(slot) || ty != (key >> 16) & 63 || flags & 0xf0 != (key >> 22) & 0xf0 {
            return Err(Error::Invalid);
        }
        if index >= names.len {
            if ty != 14 {
                return Err(Error::Schema);
            }
            continue;
        }
        let kind = match (ty, flags & 0xe0) {
            (0, 0) => Type::Integer,
            (1, 0) => Type::Boolean,
            (2, 0) => Type::Text,
            (2, 32) => Type::TextList,
            (8, 0) => Type::Date,
            (10, 0) => Type::Double,
            (12, 0) => Type::Link,
            (12, 32) => Type::Links,
            (17, 0) => Type::Uuid,
            _ => Type::Other,
        };
        let target = if matches!(kind, Type::Link | Type::Links) {
            Some(targets.as_ref().ok_or(Error::Invalid)?.get(slot)?)
        } else {
            None
        };
        let field = Field {
            slot: slot + 1,
            key,
            nullable: flags & 16 != 0,
            kind,
            target,
        };
        if fields
            .insert(names.short(index)?.to_owned(), field)
            .is_some()
        {
            return Err(Error::Invalid);
        }
    }
    Ok(fields)
}

pub(super) fn require(
    fields: &HashMap<String, Field>,
    name: &str,
    kind: Type,
) -> Result<Field, Error> {
    fields
        .get(name)
        .filter(|f| f.kind == kind)
        .copied()
        .ok_or(Error::Schema)
}

impl Table {
    pub(super) fn has_field(&self, name: &str) -> bool {
        self.fields.contains_key(name)
    }

    fn target(&self, name: &str, many: bool) -> Result<u64, Error> {
        let kind = if many { Type::Links } else { Type::Link };
        require(&self.fields, name, kind)?
            .target
            .ok_or(Error::Schema)
    }

    pub(super) fn check_target(&self, name: &str, many: bool, table: &Table) -> Result<(), Error> {
        if self.target(name, many)? != table.key {
            return Err(Error::Schema);
        }
        Ok(())
    }

    pub(super) fn scan<F: FnMut() -> bool>(
        &self,
        r: &mut Reader<F>,
        max: usize,
        mut visit: impl FnMut(&mut Columns<'_, F>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        r.scan(self.root, max, |r, leaf| {
            visit(&mut Columns {
                r,
                table: self,
                leaf,
            })
        })
    }
}

pub(super) struct Columns<'a, F> {
    pub(super) r: &'a mut Reader<F>,
    pub(super) leaf: &'a Leaf,
    table: &'a Table,
}

impl<F: FnMut() -> bool> Columns<'_, F> {
    pub(super) fn read(&mut self, name: &str, kind: Type) -> Result<(Node, bool), Error> {
        let field = require(&self.table.fields, name, kind)?;
        let offset = self.leaf.node.get(field.slot)?;
        // A non-materialised column is an unsupported layout. Do not synthesize
        // values, since that could drop scores or mistaken file associations.
        if offset == 0 {
            return Err(Error::Schema);
        }
        Ok((self.r.at(offset)?, field.nullable))
    }
}
