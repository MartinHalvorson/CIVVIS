use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::doctrine::{build, position};
use crate::hex;

fn open_field() -> Game {
    let mut g = build(position("the_reserve").expect("known"), 3).expect("buildable");
    let seeded: Vec<u32> = (0..2).flat_map(|pid| g.player_unit_ids(pid)).collect();
    for uid in seeded {
        g.remove_unit(uid);
    }
    g
}

fn at(col: i32, row: i32) -> Pos {
    hex::offset_to_axial(col, row)
}
