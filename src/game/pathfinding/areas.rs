//! Numbering the connected areas of a board from its table of neighbours.
//!
//! A flood from every area's first tile asks each open tile for all its neighbours and keeps a
//! list of where to go on. One pass in map order needs no list: a tile joins the areas of the
//! neighbours before it, and those after it join it in their turn.

use crate::world::NeighborIndices;

/// The area of each tile: 0 where `open` is 0, and otherwise the same number for two tiles just
/// where open ground connects them. Areas are numbered from 1 by their first tile.
///
/// `beside` must name two neighbours to each other.
pub(super) fn numbered(open: &[u8], beside: &[NeighborIndices]) -> Vec<u32> {
    // Until the second pass an open tile holds one more than an earlier tile of its area, or
    // than itself where it is the first one known.
    let mut areas = vec![0u32; open.len()];
    for (index, (&is_open, beside)) in open.iter().zip(beside).enumerate() {
        if is_open == 0 {
            continue;
        }
        let own = index as u32 + 1;
        let mut first = own;
        let (before, from_here) = areas.split_at_mut(index);
        for &neighbor in beside.as_slice() {
            let Some(&known) = before.get(neighbor as usize) else {
                continue;
            };
            if known == 0 || known == first {
                continue;
            }
            let other = first_of(before, known);
            if first == own {
                first = other;
            } else if other != first {
                let (low, high) = (first.min(other), first.max(other));
                before[high as usize - 1] = low;
                first = low;
            }
        }
        from_here[0] = first;
    }
    let mut count = 0;
    for index in 0..areas.len() {
        let known = areas[index];
        if known == index as u32 + 1 {
            count += 1;
            areas[index] = count;
        } else if known != 0 {
            // An earlier tile, which has its number by now.
            areas[index] = areas[known as usize - 1];
        }
    }
    areas
}

/// The first tile known of the area that `known` is in, and a shorter way to it for the next
/// one who asks. Tiles are one more than their index here.
fn first_of(areas: &mut [u32], mut known: u32) -> u32 {
    loop {
        let up = areas[known as usize - 1];
        if up == known {
            return known;
        }
        let further = areas[up as usize - 1];
        areas[known as usize - 1] = further;
        known = further;
    }
}

#[cfg(test)]
mod tests;
