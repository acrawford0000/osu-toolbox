//! Bound retained JSON independently of the serialized output. A compact
//! stream of numbers can allocate a much larger Vec<Value>. The input text
//! is limited to 64 Ki UTF-16 units before parsing each individual field.

use crate::Error;
use serde_json::Value;
use std::collections::HashMap;

const MAX_DEPTH: usize = 16;
const MAX_CHILDREN: usize = 256;
const MAX_VALUES: usize = 4096;
const MAX_BYTES: usize = 256 * 1024 * 1024;

pub(super) struct GameplayBudget {
    remaining: usize,
}

impl GameplayBudget {
    pub(super) fn new() -> Self {
        Self {
            remaining: MAX_BYTES,
        }
    }

    fn charge(&mut self, amount: usize) -> Result<(), Error> {
        self.remaining = self.remaining.checked_sub(amount).ok_or(Error::Limit)?;
        Ok(())
    }

    pub(super) fn record(
        &mut self,
        mods: &Value,
        stats: &HashMap<String, u32>,
        maximum: &HashMap<String, u32>,
    ) -> Result<(), Error> {
        let mut values = MAX_VALUES;
        self.visit(mods, 0, &mut values)?;
        for map in [stats, maximum] {
            // Include unused buckets, control bytes and owned judgement names.
            self.charge(map.capacity() * (size_of::<(String, u32)>() + 16))?;
            for key in map.keys() {
                self.charge(key.capacity())?;
            }
        }
        Ok(())
    }

    fn visit(&mut self, value: &Value, depth: usize, values: &mut usize) -> Result<(), Error> {
        if depth > MAX_DEPTH {
            return Err(Error::Limit);
        }
        *values = values.checked_sub(1).ok_or(Error::Limit)?;
        match value {
            Value::Array(items) => {
                if items.len() > MAX_CHILDREN {
                    return Err(Error::Limit);
                }
                self.charge(items.capacity() * size_of::<Value>())?;
                for item in items {
                    self.visit(item, depth + 1, values)?;
                }
            }
            Value::Object(items) => {
                if items.len() > MAX_CHILDREN {
                    return Err(Error::Limit);
                }
                // A small serde_json object can retain a whole B-tree node.
                // Use a conservative logical charge for the node and entries.
                if !items.is_empty() {
                    self.charge(768 + 128 * items.len())?;
                }
                for (key, item) in items {
                    self.charge(key.capacity())?;
                    self.visit(item, depth + 1, values)?;
                }
            }
            Value::String(s) => self.charge(s.capacity())?,
            _ => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_mod_payloads_have_separate_width_depth_and_node_limits() {
        let empty = HashMap::new();
        let reject = |v| {
            assert_eq!(
                GameplayBudget::new().record(&v, &empty, &empty),
                Err(Error::Limit)
            )
        };
        // This fits inside both the 64 KiB source text and 256 KiB wire cap.
        let text = format!("[[{}0]]", "0,".repeat(29_999));
        reject(serde_json::from_str(&text).expect("compact nested array"));
        let mut deep = Value::Null;
        for _ in 0..=MAX_DEPTH {
            deep = Value::Array(vec![deep]);
        }
        reject(deep);
        let block = Value::Array(vec![Value::Null; MAX_CHILDREN]);
        reject(Value::Array(vec![block; MAX_VALUES / MAX_CHILDREN]));
    }

    #[test]
    fn mods_and_both_statistics_tables_share_the_budget_across_scores() {
        let mods = serde_json::json!([{"acronym":"DT","settings":{"speed_change":1.2}}]);
        let stats = HashMap::from([("Great".to_owned(), 97)]);
        let maximum = HashMap::from([("Great".to_owned(), 100)]);
        let mut budget = GameplayBudget::new();
        budget
            .record(&mods, &stats, &maximum)
            .expect("ordinary score");
        let cost = MAX_BYTES - budget.remaining;
        assert!(cost > 0);
        let mut short = GameplayBudget {
            remaining: 2 * cost - 1,
        };
        short.record(&mods, &stats, &maximum).expect("first score");
        assert_eq!(short.record(&mods, &stats, &maximum), Err(Error::Limit));
        let empty = HashMap::new();
        let mut only_mods = GameplayBudget {
            remaining: cost - 1,
        };
        only_mods.record(&mods, &empty, &empty).expect("mod budget");
    }
}
