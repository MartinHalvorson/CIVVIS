//! Keep a board's exported rows intact for receipts while planning on the same data.

use serde::Deserialize;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

/// The planner and the receipt reader usually only read these rows. A change
/// such as carrying a build menu into a later frame belongs to one copy alone.
#[derive(Clone, Debug, Default)]
pub struct FrameRows<T>(Arc<Vec<T>>);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for FrameRows<T> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Vec::deserialize(d).map(|rows| Self(Arc::new(rows)))
    }
}

impl<T> Deref for FrameRows<T> {
    type Target = Vec<T>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T: Clone> DerefMut for FrameRows<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        Arc::make_mut(&mut self.0)
    }
}

impl<'a, T> IntoIterator for &'a FrameRows<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a, T: Clone> IntoIterator for &'a mut FrameRows<T> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mirror::{StateCity, StateMenuItem};

    #[test]
    fn filling_a_replan_menu_keeps_the_empty_menu_as_exported() {
        let raw: FrameRows<StateCity> =
            serde_json::from_str(r#"[{"id":2,"x":4,"y":7,"pop":3,"buildable":[]}]"#).unwrap();
        let mut planning = raw.clone();
        assert!(Arc::ptr_eq(&raw.0, &planning.0));
        planning[0].buildable = Some(vec![StateMenuItem::default()]);
        assert_eq!(planning[0].buildable.as_ref().unwrap().len(), 1);
        assert!(raw[0].buildable.as_ref().unwrap().is_empty());
    }
}
