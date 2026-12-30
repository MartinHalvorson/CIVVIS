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
//! alphabetical. So `Ord` compares text. It is still cheap: the table stores
//! each name's first eight bytes as a big-endian word, and identifiers rarely
//! agree that far, so the usual comparison is one integer compare with no
//! memory touched beyond the entry itself. Padding with zero bytes is exact
//! because a ruleset name never contains one.

use std::cell::Cell;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::fmt;
use std::hash::{BuildHasherDefault, Hash, Hasher};
use std::num::NonZeroU16;
use std::ops::Deref;
use std::sync::atomic::{AtomicU16, Ordering as Atomic};
use std::sync::{OnceLock, RwLock};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// How many distinct names one process can hold. The shipped ruleset interns
/// a few thousand, counting every spec id and every effect key; the ceiling is
/// generous so that a mod, a scenario or a generated identifier cannot quietly
/// run into it. Exceeding it is a panic rather than a fallback, because a
/// silent second identity for the same text would break every equality test in
/// the engine.
#[cfg(not(all(target_arch = "wasm32", feature = "embedded-orders")))]
const CAPACITY: usize = 1 << 15;
/// The planner inside Civilization VI plays the shipped rulesets, whose names
/// and those of a recorded game come to 2,700. Every rival has a memory of its
/// own there, and in it a slot is 96 bytes, used or not.
#[cfg(all(target_arch = "wasm32", feature = "embedded-orders"))]
const CAPACITY: usize = 1 << 13;
const _: () = assert!(CAPACITY <= u16::MAX as usize);

#[derive(Clone, Copy)]
struct Entry {
    text: &'static str,
    /// First eight bytes, big-endian, zero padded — an exact lexicographic
    /// prefix for NUL-free text. Keeping `OnceLock<Entry>` at 32 bytes fits two
    /// entries per 64-byte cache line with power-of-two indexing.
    head: u64,
}

// Leave slot zero empty so reads can use the stored value directly.
static SLOTS: [OnceLock<Entry>; CAPACITY + 1] = [const { OnceLock::new() }; CAPACITY + 1];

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

const TLS_CACHE_SETS: usize = 1024;
const TLS_CACHE_MASK: usize = TLS_CACHE_SETS - 1;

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
    /// Lock-free 2-way set-associative thread-local mirror of the append-only
    /// global interning table (2,048 entries in 64 KB; both 32-byte ways share
    /// one 64-byte cache line and carry `text` inline so hits never touch
    /// `SLOTS`). Eliminates global `RwLock::read()` contention and direct-mapped
    /// conflict thrashing on `Name::new`.
    static TLS_NAME_CACHE: Box<[(Cell<NameCacheSlot>, Cell<NameCacheSlot>); TLS_CACHE_SETS]> =
        (0..TLS_CACHE_SETS)
            .map(|_| (Cell::new(EMPTY_CACHE_SLOT), Cell::new(EMPTY_CACHE_SLOT)))
            .collect::<Vec<_>>()
            .into_boxed_slice()
            .try_into()
            .unwrap_or_else(|_| unreachable!("TLS_NAME_CACHE length matches TLS_CACHE_SETS"));
}

#[inline]
fn eq_str_fast(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    ab.len() == bb.len()
        && (std::ptr::eq(ab.as_ptr(), bb.as_ptr()) || crate::specmap::same_bytes(ab, bb))
}

/// Read-write rather than exclusive: interning a name that already exists —
/// which is what every lookup from borrowed text does — needs only a shared
/// borrow, so seats running in parallel do not serialise on each other.
fn registry() -> &'static RwLock<Registry> {
    static REGISTRY: OnceLock<RwLock<Registry>> = OnceLock::new();
    REGISTRY.get_or_init(|| RwLock::new(Registry::default()))
}

fn head_of(text: &str) -> u64 {
    let bytes = text.as_bytes();
    let mut head = [0u8; 8];
    let take = bytes.len().min(8);
    head[..take].copy_from_slice(&bytes[..take]);
    u64::from_be_bytes(head)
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
    #[inline]
    pub fn new(text: &str) -> Name {
        let hash = crate::specmap::hash_bytes(0, text.as_bytes());
        let idx = (hash as usize) & TLS_CACHE_MASK;
        if let Ok(Some(hit)) = TLS_NAME_CACHE.try_with(|cache| {
            let (way0, way1) = &cache[idx];
            let s0 = way0.get();
            if s0.hash == hash && eq_str_fast(s0.text, text) {
                return s0.name;
            }
            let s1 = way1.get();
            if s1.hash == hash && eq_str_fast(s1.text, text) {
                way1.set(s0);
                way0.set(s1);
                return s1.name;
            }
            None
        }) {
            return hit;
        }
        let name = Self::new_slow(text);
        let _ = TLS_NAME_CACHE.try_with(|cache| {
            let (way0, way1) = &cache[idx];
            let prev0 = way0.get();
            way1.set(prev0);
            way0.set(NameCacheSlot {
                hash,
                text: name.as_str(),
                name: Some(name),
            });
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
        let entry = Entry {
            text: leaked,
            head: head_of(leaked),
        };
        // Published before the id escapes the lock, so every later reader of
        // this slot sees a complete entry.
        let name = Name(NonZeroU16::new((id + 1) as u16).expect("slot fits the name table"));
        SLOTS[name.slot()]
            .set(entry)
            .unwrap_or_else(|_| unreachable!("a name id is handed out once"));
        registry.insert(leaked, name);
        name
    }

    #[inline]
    fn entry(self) -> &'static Entry {
        SLOTS[self.slot()]
            .get()
            .expect("a Name always names an interned slot")
    }

    #[inline]
    pub fn as_str(self) -> &'static str {
        self.entry().text
    }

    /// One-based index for tables that leave index zero unused.
    #[inline]
    pub fn slot(self) -> usize {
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
        self.entry().text
    }
}

impl AsRef<str> for Name {
    #[inline]
    fn as_ref(&self) -> &str {
        self.entry().text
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
        let (a, b) = (self.entry(), other.entry());
        match a.head.cmp(&b.head) {
            Ordering::Equal => a.text.cmp(b.text),
            ordered => ordered,
        }
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.entry().text)
    }
}

impl fmt::Debug for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.entry().text, f)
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
        self.entry().text == other
    }
}

impl PartialEq<&str> for Name {
    #[inline]
    fn eq(&self, other: &&str) -> bool {
        self.entry().text == *other
    }
}

impl PartialEq<String> for Name {
    #[inline]
    fn eq(&self, other: &String) -> bool {
        self.entry().text == other.as_str()
    }
}

impl PartialEq<Name> for str {
    #[inline]
    fn eq(&self, other: &Name) -> bool {
        self == other.entry().text
    }
}

impl PartialEq<Name> for &str {
    #[inline]
    fn eq(&self, other: &Name) -> bool {
        *self == other.entry().text
    }
}

impl PartialEq<Name> for String {
    #[inline]
    fn eq(&self, other: &Name) -> bool {
        self.as_str() == other.entry().text
    }
}

impl Serialize for Name {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.entry().text)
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

/// The name of one string literal, kept at its call site: what [`name!`]
/// declares. Zero until the literal is first interned, then the name.
///
/// ⭐ One type for every literal, and that is the point. Until 2026-12-23 each
/// call site held a `OnceLock<Name>` and a closure to fill it, and a closure is
/// a type of its own: the compiler built `OnceLock`'s and `Once`'s machinery
/// again for each of the crate's two thousand literals outside its tests. It
/// needs no `Once`: [`Name::new`] answers the same text with the same name on
/// every thread, so two that race here store the same two bytes.
pub struct Literal(AtomicU16);

impl Literal {
    #[allow(clippy::new_without_default)] // only `name!` makes one
    pub const fn new() -> Literal {
        Literal(AtomicU16::new(0))
    }

    /// The name of `text`, which must be the same literal at every call.
    #[inline]
    pub fn get(&self, text: &'static str) -> Name {
        match NonZeroU16::new(self.0.load(Atomic::Acquire)) {
            Some(stored) => Name(stored),
            None => self.intern(text),
        }
    }

    #[cold]
    #[inline(never)]
    fn intern(&self, text: &'static str) -> Name {
        let name = Name::new(text);
        self.0.store(name.0.get(), Atomic::Release);
        name
    }
}

/// Intern a string literal once per call site.
///
/// The first evaluation takes the registry lock; every later one is an atomic
/// load, which is what makes a literal usable in a hot loop.
#[macro_export]
macro_rules! name {
    ($text:literal) => {{
        static ONCE: $crate::name::Literal = $crate::name::Literal::new();
        ONCE.get($text)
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
            assert_eq!(SLOTS[name.slot()].get().unwrap().text, text);
            assert_eq!(hash(name), hash(id));
            assert_eq!(hash(Some(name)), hash(Some(id)));
        }
        assert_eq!(hash(None::<Name>), hash(None::<u32>));
    }

    #[test]
    fn a_literal_is_its_name_on_every_thread_and_every_visit() {
        // Two bytes a call site: the text stays in the code that asks.
        assert_eq!(std::mem::size_of::<Literal>(), 2);
        fn site() -> Name {
            name!("a_literal_only_this_test_asks_for")
        }
        let names: Vec<Name> = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..8).map(|_| scope.spawn(site)).collect();
            threads.into_iter().map(|one| one.join().unwrap()).collect()
        });
        assert!(names
            .iter()
            .all(|&name| name == Name::new("a_literal_only_this_test_asks_for")));
        assert_eq!(site(), names[0]);
        assert_eq!(site().as_str(), "a_literal_only_this_test_asks_for");
        // Two sites of one text are one name, and two texts are two.
        assert_eq!(name!("forest"), name!("forest"));
        assert_ne!(name!("forest"), name!("mine"));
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
        // The eight-byte head is equal for both, so the comparison has to fall
        // through to the full text.
        let a = Name::new("district_holy_site");
        let b = Name::new("district_campus");
        assert_eq!(a.cmp(&b), "district_holy_site".cmp("district_campus"));
        // Beyond the sixteen-byte prefix too.
        let c = Name::new("building_university_alpha");
        let d = Name::new("building_university_beta");
        assert_eq!(
            c.cmp(&d),
            "building_university_alpha".cmp("building_university_beta")
        );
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
