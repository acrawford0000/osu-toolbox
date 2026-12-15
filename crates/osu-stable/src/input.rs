use crate::Error;

const MAX_STRING_BYTES: usize = 1 << 20;
const MAX_DATETIME_TICKS: u64 = 3_155_378_975_999_999_999; // .NET DateTime.MaxValue

/// Borrow the wire input; account for the parser's decoded strings and collection elements.
pub(super) struct Input<'a> {
    remaining: &'a [u8],
    budget: usize,
}

impl<'a> Input<'a> {
    pub fn new(bytes: &'a [u8], max: usize) -> Result<Self, Error> {
        if bytes.len() > max {
            return Err(Error::Limit);
        }
        Ok(Self {
            remaining: bytes,
            budget: 768 << 20,
        })
    }

    pub fn left(&self) -> usize {
        self.remaining.len()
    }

    pub fn finish(self) -> Result<(), Error> {
        if self.remaining.is_empty() {
            Ok(())
        } else {
            Err(Error::Invalid)
        }
    }

    pub fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let (head, tail) = self.remaining.split_at_checked(n).ok_or(Error::Invalid)?;
        self.remaining = tail;
        Ok(head)
    }

    pub fn read<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        self.take(N)?.try_into().map_err(|_| Error::Invalid)
    }

    pub fn byte(&mut self) -> Result<u8, Error> {
        Ok(self.read::<1>()?[0])
    }

    pub fn word(&mut self) -> Result<u32, Error> {
        Ok(u32::from_le_bytes(self.read()?))
    }

    pub fn length(&mut self) -> Result<usize, Error> {
        usize::try_from(self.word()?).map_err(|_| Error::Limit)
    }

    fn charge(&mut self, bytes: usize) -> Result<(), Error> {
        self.budget = self.budget.checked_sub(bytes).ok_or(Error::Limit)?;
        Ok(())
    }

    pub fn count<T>(&mut self, max: usize, min_wire_bytes: usize) -> Result<usize, Error> {
        let count = self.length()?;
        if count > max {
            return Err(Error::Limit);
        }
        if count > self.left() / min_wire_bytes {
            return Err(Error::Invalid);
        }
        self.charge(count.checked_mul(size_of::<T>()).ok_or(Error::Limit)?)?;
        Ok(count)
    }

    pub fn mode(&mut self) -> Result<(), Error> {
        osu_db::Mode::from_raw(self.byte()?).ok_or(Error::Invalid)?;
        Ok(())
    }

    pub fn flag(&mut self) -> Result<(), Error> {
        if self.byte()? > 1 {
            return Err(Error::Invalid);
        }
        Ok(())
    }

    pub fn date(&mut self) -> Result<(), Error> {
        if u64::from_le_bytes(self.read()?) > MAX_DATETIME_TICKS {
            return Err(Error::Invalid);
        }
        Ok(())
    }

    pub fn string(&mut self) -> Result<(), Error> {
        self.text().map(|_| ())
    }

    pub fn hash(&mut self) -> Result<Option<&'a str>, Error> {
        // A group hash can be reused by every score in that group.
        let hash = self.text()?;
        if hash.is_some_and(|s| s.len() > 128) {
            return Err(Error::Limit);
        }
        Ok(hash)
    }

    pub(super) fn text(&mut self) -> Result<Option<&'a str>, Error> {
        match self.byte()? {
            0 => return Ok(None),
            0x0b => (),
            _ => return Err(Error::Invalid),
        }

        // BinaryWriter uses a nonnegative Int32 byte length. Reject overflow and overlong
        // encodings here: the dependency shifts by seven for every continuation byte.
        let mut len = 0_u32;
        for shift in [0, 7, 14, 21, 28] {
            let byte = self.byte()?;
            if (shift == 28 && byte > 7) || (shift > 0 && byte == 0) {
                return Err(Error::Invalid);
            }
            len |= u32::from(byte & 0x7f) << shift;
            if byte < 0x80 {
                let len = usize::try_from(len).map_err(|_| Error::Limit)?;
                if len > MAX_STRING_BYTES {
                    return Err(Error::Limit);
                }
                self.charge(len)?;
                let value = std::str::from_utf8(self.take(len)?).map_err(|_| Error::Invalid)?;
                return Ok(Some(value));
            }
        }
        Err(Error::Invalid)
    }
}
