//! One Workshop frame checked 7,354 production offers, 1,764 distinct
//! (city, item) pairs and 311 distinct items. Keep only the answer to
//! the host's exact string lookup. Refusals, sites and the current queue
//! are separate inputs, still checked by the caller on every question.

use super::{BTreeMap, HostMenuEntry, ProductionKey};
use std::cell::RefCell;
use std::sync::{Arc, Weak};

type Offers = BTreeMap<String, HostMenuEntry>;
type Cities = BTreeMap<u32, Offers>;

pub(super) struct Lookup<'a> {
    menus: &'a Arc<Cities>,
    city: u32,
}

struct Answer {
    key: ProductionKey,
    text: String,
    asked: u32,
    listed: u32,
}

// One bounded table per worker. A slot collision loses a hit, never a
// distinction between item kinds or between a unit, corps and army.
const SLOTS: usize = 1024;
fn slot(key: ProductionKey) -> usize {
    use ProductionKey::*;
    let id = match key {
        Formation(unit, tier) => unit.id() + u32::from(tier) * 353,
        Unit(n) | Building(n) | District(n) | Wonder(n) | Repair(n) | Project(n) | Product(n) => {
            n.id()
        }
    };
    id as usize % SLOTS
}

#[derive(Default)]
struct Last {
    menus: Weak<Cities>,
    answers: Vec<Option<Answer>>,
}

thread_local! {
    static LAST: RefCell<Last> = RefCell::new(Last::default());
}

impl<'a> Lookup<'a> {
    pub(super) fn new(menus: &'a Arc<Cities>, city: u32) -> Self {
        Self { menus, city }
    }

    pub(super) fn contains(&self, offered: &Offers, key: ProductionKey) -> bool {
        // The mirror plants our cities first. A larger id simply uses
        // the original lookup.
        let Some(bit) = 1u32.checked_shl(self.city.wrapping_sub(1)) else {
            return offered.contains_key(&key.to_block_string());
        };
        LAST.with(|last| {
            let mut last = last.borrow_mut();
            // Even a refresh of the same turn can replace these menus.
            // A weak handle prevents address reuse and a copy-on-write
            // edit detaches it without making us retain the old menus.
            if last.menus.as_ptr() != Arc::as_ptr(self.menus) {
                last.menus = Arc::downgrade(self.menus);
                last.answers.clear();
                last.answers.resize_with(SLOTS, || None);
            }
            let entry = &mut last.answers[slot(key)];
            let answer = match entry {
                Some(a) if a.key == key => a,
                _ => entry.insert(Answer {
                    key,
                    text: key.to_block_string(),
                    asked: 0,
                    listed: 0,
                }),
            };
            if answer.asked & bit == 0 {
                if offered.contains_key(&answer.text) {
                    answer.listed |= bit;
                }
                answer.asked |= bit;
            }
            answer.listed & bit != 0
        })
    }
}

#[cfg(test)]
mod tests;
