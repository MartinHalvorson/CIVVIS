//! Interned ruleset identifiers.
//!
//! Everything in this engine is named: a tile's terrain, a unit's kind, a
//! city's buildings, a player's techs, every effect key in the ruleset. Those
//! names were `String`s, which made three costs unavoidable.
//!
//! *Looking one up* hashed the text and then compared it byte for byte against
//! the table's copy — two dependent cache misses and a `memcmp` for a question
//! whose answer is a table slot. *Comparing two* was a `memcmp`. *Copying game
//! state* — which the AI does once per search branch — allocated a fresh heap
//! buffer for every name in every tile, unit and city it copied. Profiling a
//! 400-turn six-player game found `memcmp`, `memmove` and the allocator
//! together holding about **forty percent** of the machine, spread thinly over
//! hundreds of call sites with no single one worth fixing.
//!
//! A [`Name`] stores a slot in a process-wide table of leaked strings.
//! Both the name and an optional name take two bytes. Equality is one integer
//! comparison, and a [`SpecMap`](crate::specmap::SpecMap) can answer a lookup
//! by indexing an array with the slot number.
//!
//! **It still behaves like a string.** `Deref<Target = str>` means every read
//! site — formatting, matching against a literal, passing to a `&str`
//! parameter, `Option::as_deref` — compiles unchanged. It serializes as its
//! text, so saves and observations keep exactly the shape they had.
//!
//! **Ordering is the text's, not the id's.** `BTreeMap`, `BTreeSet` and every
//! `sort` in the engine decide iteration order, and iteration order decides
//! outcomes; ids are handed out in the order names are first seen, which is not
//! alphabetical. A table holds the first machine word of each name in
//! big-endian order with zero padding. An unequal word decides the order
//! immediately. On a tie the full strings decide, even for embedded zeros.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::fmt;
use std::hash::{BuildHasherDefault, Hash, Hasher};
use std::num::NonZeroU16;
use std::ops::Deref;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{OnceLock, RwLock};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// How many distinct names one process can hold. The shipped ruleset interns
/// a few thousand, counting every spec id and every effect key; the ceiling is
/// generous so that a mod, a scenario or a generated identifier cannot quietly
/// run into it. Exceeding it is a panic rather than a fallback, because a
/// silent second identity for the same text would break every equality test in
/// the engine.
const CAPACITY: usize = 1 << 15;
const _: () = assert!(CAPACITY <= u16::MAX as usize);

// Leave slot zero empty so reads can use the stored value directly.
static SLOTS: [OnceLock<&'static str>; CAPACITY + 1] = [const { OnceLock::new() }; CAPACITY + 1];
// Ordered lookups in a player's techs and civics compare many names per
// query. Keep their prefixes adjacent so a comparison usually reads just
// two words without touching the string pointers or their OnceLocks.
static HEADS: [AtomicUsize; CAPACITY + 1] = [const { AtomicUsize::new(0) }; CAPACITY + 1];

/// The same multiply-shift hash `SpecMap` uses. The registry is read far more
/// often than it is written — every `Name::new` on a borrowed string is a read
/// — and the standard hasher's SipHash rounds cost more than everything else
/// in the lookup put together.
#[derive(Default)]
struct NameHasher(u64);

impl Hasher for NameHasher {
    fn write(&mut self, bytes: &[u8]) {
        self.0 = crate::specmap::hash_bytes(self.0, bytes);
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

type Registry = HashMap<&'static str, Name, BuildHasherDefault<NameHasher>>;

const TLS_CACHE_SIZE: usize = 2048;
const TLS_CACHE_MASK: usize = TLS_CACHE_SIZE - 1;

#[derive(Clone, Copy)]
struct NameCacheSlot {
    hash: u64,
    text: &'static str,
    name: Option<Name>,
}

const EMPTY_CACHE_SLOT: NameCacheSlot = NameCacheSlot {
    hash: 0,
    text: "",
    name: None,
};

thread_local! {
    /// Lock-free direct-mapped thread-local mirror of the append-only global
    /// interning table. Eliminates global `RwLock::read()` atomic contention
    /// across worker threads and SwissTable probes on repeated `Name::new` calls.
    static TLS_NAME_CACHE: RefCell<Box<[NameCacheSlot]>> =
        RefCell::new(vec![EMPTY_CACHE_SLOT; TLS_CACHE_SIZE].into_boxed_slice());
}

/// Read-write rather than exclusive: interning a name that already exists —
/// which is what every lookup from borrowed text does — needs only a shared
/// borrow, so seats running in parallel do not serialise on each other.
fn registry() -> &'static RwLock<Registry> {
    static REGISTRY: OnceLock<RwLock<Registry>> = OnceLock::new();
    REGISTRY.get_or_init(|| RwLock::new(Registry::default()))
}

fn head_of(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut head = [0u8; std::mem::size_of::<usize>()];
    let take = bytes.len().min(head.len());
    head[..take].copy_from_slice(&bytes[..take]);
    usize::from_be_bytes(head)
}

/// An interned ruleset identifier: a name by value, comparable in one
/// instruction and copyable without touching the allocator.
///
/// Store id + 1 so that `Option<Name>` can use zero for an absent
/// feature, resource, improvement, district or Wonder on every tile.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Name(NonZeroU16);

impl Hash for Name {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        // Keep the original zero-based u32 input to all game hashes.
        self.id().hash(state);
    }
}

impl Name {
    /// Intern `text`, returning the same `Name` every time for equal text.
    ///
    /// This takes a lock and hashes, so it belongs at the edges — loading a
    /// ruleset, reading a save, parsing a command line. Hot code should carry
    /// a `Name` it was given, or use [`name!`](macro@crate::name) for a literal,
    /// which interns once and then costs an atomic load.
    pub fn new(text: &str) -> Name {
        let hash = crate::specmap::hash_bytes(0, text.as_bytes());
        let idx = (hash as usize) & TLS_CACHE_MASK;
        if let Ok(Some(hit)) = TLS_NAME_CACHE.try_with(|cell| {
            let cache = cell.borrow();
            let slot = cache[idx];
            if slot.hash == hash && slot.text == text {
                slot.name
            } else {
                None
            }
        }) {
            return hit;
        }
        let name = Self::new_slow(text);
        let _ = TLS_NAME_CACHE.try_with(|cell| {
            if let Ok(mut cache) = cell.try_borrow_mut() {
                cache[idx] = NameCacheSlot {
                    hash,
                    text: name.as_str(),
                    name: Some(name),
                };
            }
        });
        name
    }

    #[cold]
    fn new_slow(text: &str) -> Name {
        if let Some(&name) = registry()
            .read()
            .expect("the name registry was poisoned")
            .get(text)
        {
            return name;
        }
        let mut registry = registry().write().expect("the name registry was poisoned");
        if let Some(&name) = registry.get(text) {
            return name;
        }
        let id = registry.len();
        assert!(
            id < CAPACITY,
            "more than {CAPACITY} distinct names were interned; \
             raise name::CAPACITY if a ruleset really is this large"
        );
        let leaked: &'static str = Box::leak(text.to_string().into_boxed_str());
        // This is the only constructor. Both slots are written exactly once
        // before the Name leaves the registry's write lock. Readers already
        // have the Name, so the prefix needs no separate publication fence.
        let name = Name(NonZeroU16::new((id + 1) as u16).expect("slot fits the name table"));
        HEADS[name.slot()].store(head_of(leaked), Relaxed);
        SLOTS[name.slot()]
            .set(leaked)
            .unwrap_or_else(|_| unreachable!("a name id is handed out once"));
        registry.insert(leaked, name);
        name
    }

    #[inline]
    pub fn as_str(self) -> &'static str {
        SLOTS[self.slot()]
            .get()
            .copied()
            .expect("a Name always names an interned slot")
    }

    /// One-based index for tables that leave index zero unused.
    #[inline]
    pub(crate) fn slot(self) -> usize {
        usize::from(self.0.get())
    }

    /// The zero-based id of this name. Callers that keep their own
    /// name-indexed tables use it; nothing about it is stable across runs, so
    /// it must never be serialized or compared for order.
    #[inline]
    pub fn id(self) -> u32 {
        u32::from(self.0.get()) - 1
    }

    /// How many names have been interned so far — the exclusive upper bound on
    /// any live [`Name::id`].
    pub fn interned() -> usize {
        registry()
            .read()
            .expect("the name registry was poisoned")
            .len()
    }
}

impl Deref for Name {
    type Target = str;
    #[inline]
    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl AsRef<str> for Name {
    #[inline]
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl PartialOrd for Name {
    #[inline]
    fn partial_cmp(&self, other: &Name) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Name {
    #[inline]
    fn cmp(&self, other: &Name) -> Ordering {
        if self.0 == other.0 {
            return Ordering::Equal;
        }
        let a = HEADS[self.slot()].load(Relaxed);
        let b = HEADS[other.slot()].load(Relaxed);
        match a.cmp(&b) {
            Ordering::Equal => self.as_str().cmp(other.as_str()),
            ordered => ordered,
        }
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Debug for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

impl From<&str> for Name {
    #[inline]
    fn from(text: &str) -> Name {
        Name::new(text)
    }
}

impl From<String> for Name {
    #[inline]
    fn from(text: String) -> Name {
        Name::new(&text)
    }
}

impl From<&String> for Name {
    #[inline]
    fn from(text: &String) -> Name {
        Name::new(text)
    }
}

impl From<&Name> for Name {
    #[inline]
    fn from(name: &Name) -> Name {
        *name
    }
}

impl From<Name> for String {
    #[inline]
    fn from(name: Name) -> String {
        name.as_str().to_string()
    }
}

impl PartialEq<str> for Name {
    #[inline]
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

impl PartialEq<&str> for Name {
    #[inline]
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl PartialEq<String> for Name {
    #[inline]
    fn eq(&self, other: &String) -> bool {
        self.as_str() == other.as_str()
    }
}

impl PartialEq<Name> for str {
    #[inline]
    fn eq(&self, other: &Name) -> bool {
        self == other.as_str()
    }
}

impl PartialEq<Name> for &str {
    #[inline]
    fn eq(&self, other: &Name) -> bool {
        *self == other.as_str()
    }
}

impl PartialEq<Name> for String {
    #[inline]
    fn eq(&self, other: &Name) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Serialize for Name {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for Name {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Name, D::Error> {
        Ok(Name::new(&String::deserialize(deserializer)?))
    }
}

/// Anything that already *is* an interned name, by value or by reference.
///
/// Query helpers take `impl AsName` so a caller can hand over a `Name`, a
/// `&Name` from an iterator, or the `&&Name` a nested closure produces without
/// sprinkling stars through the call site. Deliberately **not** implemented for
/// strings: interning takes a lock, and a silent one in a hot query is exactly
/// the cost this type exists to remove.
pub trait AsName: Copy {
    fn as_name(self) -> Name;
}

impl AsName for Name {
    #[inline]
    fn as_name(self) -> Name {
        self
    }
}

impl AsName for &Name {
    #[inline]
    fn as_name(self) -> Name {
        *self
    }
}

impl AsName for &&Name {
    #[inline]
    fn as_name(self) -> Name {
        **self
    }
}

/// Intern a string literal once per call site.
///
/// The first evaluation takes the registry lock; every later one is an atomic
/// load, which is what makes a literal usable in a hot loop.
#[macro_export]
macro_rules! name {
    ($text:literal) => {{
        static ONCE: std::sync::OnceLock<$crate::name::Name> = std::sync::OnceLock::new();
        *ONCE.get_or_init(|| $crate::name::Name::new($text))
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optional_names_fit_in_two_bytes_and_keep_the_original_slot_hash() {
        use std::mem::size_of;
        assert_eq!(size_of::<Name>(), 2);
        assert_eq!(size_of::<Option<Name>>(), 2);

        fn hash(value: impl Hash) -> u64 {
            let mut state = NameHasher::default();
            value.hash(&mut state);
            state.finish()
        }
        for text in ["forest", "mine", "iron", "holy_site", "great_library"] {
            let name = Name::new(text);
            let id = name.id();
            assert_eq!(name.slot(), id as usize + 1);
            assert_eq!(SLOTS[name.slot()].get().copied(), Some(text));
            assert_eq!(HEADS[name.slot()].load(Relaxed), head_of(text));
            assert_eq!(hash(name), hash(id));
            assert_eq!(hash(Some(name)), hash(Some(id)));
        }
        assert_eq!(hash(None::<Name>), hash(None::<u32>));
    }

    #[test]
    fn equal_text_interns_to_one_name() {
        let a = Name::new("granary");
        let b = Name::new(&String::from("granary"));
        assert_eq!(a, b);
        assert_eq!(a.id(), b.id());
        assert_eq!(a.as_str(), "granary");
    }

    #[test]
    fn a_name_reads_as_its_text() {
        let name = Name::new("holy_site");
        assert_eq!(&*name, "holy_site");
        assert_eq!(name, "holy_site");
        assert!(name.starts_with("holy"));
        assert_eq!(format!("{name}"), "holy_site");
        assert_eq!(format!("{name:?}"), "\"holy_site\"");
    }

    /// Iteration order is outcome-bearing, so ordering must be the text's —
    /// never the order names happened to be interned in.
    #[test]
    fn names_order_like_their_text() {
        let mut interned = [
            Name::new("zebra_pen"),
            Name::new("aqueduct"),
            Name::new("aqueducts"),
            Name::new("aqueduct_of_a_very_long_name"),
            Name::new("barracks"),
        ];
        interned.sort();
        let mut text: Vec<String> = interned.iter().map(|n| n.to_string()).collect();
        let sorted = {
            let mut sorted = text.clone();
            sorted.sort();
            sorted
        };
        assert_eq!(text, sorted);
        text.clear();
    }

    #[test]
    fn long_names_that_share_a_prefix_still_order_by_text() {
        // The prefix is equal for both, so the comparison has to fall
        // through to the full text.
        let a = Name::new("district_holy_site");
        let b = Name::new("district_campus");
        assert_eq!(a.cmp(&b), "district_holy_site".cmp("district_campus"));
    }

    #[test]
    fn prefix_order_handles_short_text_zero_padding_and_split_utf8() {
        let texts = [
            "campus_é",
            "campus_ê",
            "campus_中",
            "campus_文",
            "campus_",
            "campus",
            "abcé",
            "abcê",
            "a\0",
            "a\0b",
            "a",
            "",
            "\0",
            "\0\0",
            "\u{10ffff}",
        ];
        for a in texts {
            for b in texts {
                assert_eq!(Name::new(a).cmp(&Name::new(b)), a.cmp(b));
            }
        }
    }

    #[test]
    fn a_name_serializes_as_a_plain_string() {
        let name = Name::new("chariot");
        let json = serde_json::to_string(&name).unwrap();
        assert_eq!(json, "\"chariot\"");
        let back: Name = serde_json::from_str(&json).unwrap();
        assert_eq!(back, name);
    }
}
