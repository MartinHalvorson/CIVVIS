//! A tile's mark: a hash of its typed document, taken without writing it out.
//!
//! Marks are compared only between documents of one type, so what the type
//! already says is not hashed: a struct's fields come in one order, and its
//! field names are the same every time. What can differ is fed in: a value, or
//! that it is null or skipped, and the length of each string and sequence. So
//! two documents feed the same stream exactly when they would serialize to the
//! same JSON.
//!
//! ★★★ A TILE'S FIELD NAMES WERE HASHED 3,242 TIMES A TURN. Thirty-one names
//! a tile, each with its length and a tag, were two thirds of what a mark
//! read, and a tag of its own went in before every value.

use serde::ser::{self, Serialize};
use std::hash::Hasher;

/// The mark of a value: equal values mark alike, and different values mark
/// apart but for a 64-bit collision.
pub(crate) fn mark_of(value: &impl Serialize) -> u64 {
    let mut marker = Marker(crate::fast_map::FastHasher::default());
    // A state of zero swallows zeros: start from another.
    marker.0.write_u64(START);
    // A `Marker` cannot fail; the type only names an error for `serde`.
    let _ = value.serialize(&mut marker);
    marker.0.finish()
}

struct Marker(crate::fast_map::FastHasher);

/// Words no value of a tile takes, for what is not a value.
pub(super) const START: u64 = 0x5F1D_36F1_A5C9_7E21;
const NULL: u64 = 0x9A3C_71E5_0D2B_48F7;
const SKIPPED: u64 = 0xC6E1_0B97_83D4_5A3D;
const END: u64 = 0xE27B_594D_16AF_C08B;

#[derive(Debug)]
struct Never;

impl std::fmt::Display for Never {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a mark cannot fail")
    }
}

impl std::error::Error for Never {}

impl ser::Error for Never {
    fn custom<T: std::fmt::Display>(_: T) -> Self {
        Never
    }
}

impl ser::Serializer for &mut Marker {
    type Ok = ();
    type Error = Never;
    type SerializeSeq = Self;
    type SerializeTuple = Self;
    type SerializeTupleStruct = Self;
    type SerializeTupleVariant = Self;
    type SerializeMap = Self;
    type SerializeStruct = Self;
    type SerializeStructVariant = Self;

    fn serialize_bool(self, v: bool) -> Result<(), Never> {
        self.0.write_u64(u64::from(v));
        Ok(())
    }
    fn serialize_i8(self, v: i8) -> Result<(), Never> {
        self.serialize_i64(i64::from(v))
    }
    fn serialize_i16(self, v: i16) -> Result<(), Never> {
        self.serialize_i64(i64::from(v))
    }
    fn serialize_i32(self, v: i32) -> Result<(), Never> {
        self.serialize_i64(i64::from(v))
    }
    fn serialize_i64(self, v: i64) -> Result<(), Never> {
        self.0.write_i64(v);
        Ok(())
    }
    fn serialize_u8(self, v: u8) -> Result<(), Never> {
        self.serialize_u64(u64::from(v))
    }
    fn serialize_u16(self, v: u16) -> Result<(), Never> {
        self.serialize_u64(u64::from(v))
    }
    fn serialize_u32(self, v: u32) -> Result<(), Never> {
        self.serialize_u64(u64::from(v))
    }
    fn serialize_u64(self, v: u64) -> Result<(), Never> {
        self.0.write_u64(v);
        Ok(())
    }
    fn serialize_f32(self, v: f32) -> Result<(), Never> {
        self.serialize_f64(f64::from(v))
    }
    fn serialize_f64(self, v: f64) -> Result<(), Never> {
        // JSON has no NaN or infinity: `serde_json` writes them as null.
        if !v.is_finite() {
            return self.serialize_none();
        }
        self.0.write_u64(v.to_bits());
        Ok(())
    }
    fn serialize_char(self, v: char) -> Result<(), Never> {
        let mut buffer = [0u8; 4];
        self.serialize_str(v.encode_utf8(&mut buffer))
    }
    fn serialize_str(self, v: &str) -> Result<(), Never> {
        self.serialize_bytes(v.as_bytes())
    }
    fn serialize_bytes(self, v: &[u8]) -> Result<(), Never> {
        self.0.write_usize(v.len());
        self.0.write(v);
        Ok(())
    }
    fn serialize_none(self) -> Result<(), Never> {
        self.0.write_u64(NULL);
        Ok(())
    }
    fn serialize_some<T: ?Sized + Serialize>(self, value: &T) -> Result<(), Never> {
        // `Some(x)` serializes as `x`, as `serde_json` writes it.
        value.serialize(self)
    }
    fn serialize_unit(self) -> Result<(), Never> {
        self.serialize_none()
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result<(), Never> {
        self.serialize_none()
    }
    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
    ) -> Result<(), Never> {
        self.serialize_str(variant)
    }
    fn serialize_newtype_struct<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        value: &T,
    ) -> Result<(), Never> {
        value.serialize(self)
    }
    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<(), Never> {
        self.serialize_str(variant)?;
        value.serialize(self)
    }
    fn serialize_seq(self, len: Option<usize>) -> Result<Self, Never> {
        self.0.write_usize(len.unwrap_or(usize::MAX));
        Ok(self)
    }
    fn serialize_tuple(self, _: usize) -> Result<Self, Never> {
        Ok(self)
    }
    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Self, Never> {
        Ok(self)
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<Self, Never> {
        self.serialize_str(variant)?;
        self.serialize_tuple(len)
    }
    fn serialize_map(self, len: Option<usize>) -> Result<Self, Never> {
        self.0.write_usize(len.unwrap_or(usize::MAX));
        Ok(self)
    }
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Self, Never> {
        Ok(self)
    }
    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        _: usize,
    ) -> Result<Self, Never> {
        self.serialize_str(variant)?;
        Ok(self)
    }
}

// A sequence may not know its length when it starts, so its end is marked; a
// tuple's length is its type's.
macro_rules! element {
    ($trait:ident, $method:ident, $end:expr) => {
        impl<'a> ser::$trait for &'a mut Marker {
            type Ok = ();
            type Error = Never;
            fn $method<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Never> {
                value.serialize(&mut **self)
            }
            fn end(self) -> Result<(), Never> {
                if let Some(end) = $end {
                    self.0.write_u64(end);
                }
                Ok(())
            }
        }
    };
}

element!(SerializeSeq, serialize_element, Some(END));
element!(SerializeTuple, serialize_element, None);
element!(SerializeTupleStruct, serialize_field, None);
element!(SerializeTupleVariant, serialize_field, None);

impl ser::SerializeMap for &mut Marker {
    type Ok = ();
    type Error = Never;
    fn serialize_key<T: ?Sized + Serialize>(&mut self, key: &T) -> Result<(), Never> {
        key.serialize(&mut **self)
    }
    fn serialize_value<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Never> {
        value.serialize(&mut **self)
    }
    fn end(self) -> Result<(), Never> {
        self.0.write_u64(END);
        Ok(())
    }
}

macro_rules! fields {
    ($trait:ident) => {
        impl<'a> ser::$trait for &'a mut Marker {
            type Ok = ();
            type Error = Never;
            fn serialize_field<T: ?Sized + Serialize>(
                &mut self,
                _: &'static str,
                value: &T,
            ) -> Result<(), Never> {
                value.serialize(&mut **self)
            }
            // A field left out has to say so: the next one's value would
            // otherwise stand in its place.
            fn skip_field(&mut self, _: &'static str) -> Result<(), Never> {
                self.0.write_u64(SKIPPED);
                Ok(())
            }
            fn end(self) -> Result<(), Never> {
                Ok(())
            }
        }
    };
}

fields!(SerializeStruct);
fields!(SerializeStructVariant);

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(serde::Serialize, Clone)]
    struct Yields {
        food: f64,
        gold: f64,
    }

    /// Each kind of field a tile has, the ones that are left out included.
    #[derive(serde::Serialize, Clone)]
    struct Doc {
        sources: Option<Vec<f64>>,
        edges: [bool; 2],
        #[serde(skip_serializing_if = "Option::is_none")]
        pasture: Option<Yields>,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        inactive: bool,
        dry: bool,
        owner: Option<i64>,
        name: Option<&'static str>,
        storm: Option<&'static str>,
        yields: Option<Yields>,
    }

    #[test]
    fn marks_are_equal_exactly_when_the_text_is() {
        let yields = [
            None,
            Some(Yields {
                food: 0.0,
                gold: 0.0,
            }),
            Some(Yields {
                food: 0.0,
                gold: 1.0,
            }),
            Some(Yields {
                food: 1.0,
                gold: 0.0,
            }),
        ];
        let mut text_of = HashMap::new();
        let mut docs = 0;
        for sources in [None, Some(vec![]), Some(vec![0.0]), Some(vec![0.0, 0.0])] {
            for edges in [[false, false], [false, true], [true, false]] {
                for pasture in &yields {
                    for flags in 0..4 {
                        for owner in [None, Some(0), Some(1), Some(-1)] {
                            for name in [None, Some(""), Some("a"), Some("desert_hills")] {
                                for storm in [None, Some(""), Some("a"), Some("desert_hills")] {
                                    for worked in &yields {
                                        let doc = Doc {
                                            sources: sources.clone(),
                                            edges,
                                            pasture: pasture.clone(),
                                            inactive: flags & 1 != 0,
                                            dry: flags & 2 != 0,
                                            owner,
                                            name,
                                            storm,
                                            yields: worked.clone(),
                                        };
                                        let text = serde_json::to_string(&doc).unwrap();
                                        assert_eq!(mark_of(&doc), mark_of(&doc.clone()));
                                        let known = text_of.insert(mark_of(&doc), text.clone());
                                        assert!(known.is_none(), "{known:?} marks like {text}");
                                        docs += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(text_of.len(), docs);
    }
}
