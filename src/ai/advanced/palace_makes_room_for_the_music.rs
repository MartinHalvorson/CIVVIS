//! `palace-makes-room-for-the-music`: while a Great Musician has nowhere to
//! put its work, the Palace's Writing or art moves out to an empty slot of
//! its own kind.
//!
//! **Why (tourney fixer, four Deity Culture games of 2026-11-28).** Before
//! Radio the only Music slots are the Palace's one any-kind slot
//! (`GREATWORKSLOT_PALACE` takes `GREATWORKOBJECT_MUSIC`) and three wonders'
//! (Bolshoi, Broadway, Sydney); Amphitheaters take Writing only and Art
//! Museums art only (Base/Assets/Gameplay/Data/Buildings.xml, GreatWorks.xml).
//! The first Writer or Artist fills the Palace, and `great-works-never-wait`
//! only keeps *Writers* out, and only while it is armed, so a Musician
//! recruited later stands still until a Broadcast Center is built:
//! - civvis-t7-20261128T111318Z: Beethoven idle t117-t167 and never used;
//!   the Palace held Rumi's Writing while 2-4 Writing slots stood empty.
//! - civvis-t7-20261128T134711Z: Bach idle t107-t182; the Palace held a
//!   Behzad Landscape, an Art Museum slot was empty.
//! - civvis-t7-20261129T011813Z: Beethoven idle t109-t148; the Palace held
//!   El Greco's religious work, 2-7 Art slots were empty.
//! - civvis-t7-20261128T150714Z: Kengyo idle t99-t145; a Donatello in the
//!   Palace, but no Art Museum yet (the gene cannot help there).
//!
//! **What the gene does** (live bridge, `civvis_orders/palace_makes_room_for_the_music.rs`):
//! - While one of our Great Musicians is slot-starved
//!   (`StateGreatPerson::slot_starved`) and the Palace holds a non-Music
//!   work, the bridge sends one `palace_rehang` order moving that work to an
//!   empty, unpillaged Amphitheater (Writing) or Art Museum (art) slot. Art
//!   waits out its ten-turn lock. The control mod re-checks all of it against
//!   the host before `MOVE_GREAT_WORK`. The work keeps its yields; the
//!   Musician then reaches the Palace and adds a Music work.
//! - While a Musician can reach the open Palace slot, a Writer or Artist
//!   bound for the Palace walks to another open slot within a detour instead
//!   (the `great-works-never-wait` retarget, widened to both classes).
//!
//! Off, nothing changes. No victory target is assumed: a Music work is
//! Culture and Tourism for any seat, and the move costs nothing.

use super::*;

impl AdvancedAi {
    /// Whether the live bridge frees the Palace slot for a waiting Musician.
    pub fn palace_makes_room_for_the_music_on(&self) -> bool {
        self.palace_makes_room_for_the_music
    }
}
