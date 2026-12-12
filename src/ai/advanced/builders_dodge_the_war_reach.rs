//! `builders-dodge-the-war-reach`: a Builder keeps out of the reach of a
//! major (or Free City, or city-state) at war with us, while
//! `builders-work-through-raiders` keeps it working through barbarian
//! raiders.
//!
//! `builders-work-through-raiders` (live) turned the Builder's capture-reach
//! safety off because the live capture lessons, written for Settlers, held
//! Builders out of barbarian reach and left worked luxuries unimproved for
//! 40+ turns at Immortal. That switch is not scoped to barbarians: with it
//! on, a Builder answers no owner's reach, so on the live seat a Builder
//! walks into a war front exactly as it walks through raiders, and only
//! `builder_retreat_from_barbarian_capture` (barbarians alone) ever moves it
//! back.
//!
//! **Why (live, this host, 12-11/12-12, 54 runs).** Majors at war with us
//! captured 80 of our Builders in 32 runs, against 31 taken by barbarians.
//! In Immortal `civvis-t12-20261212T032623Z` France took 8 between t151 and
//! t185 on one front, two to five tiles from Amboise, each Builder holding a
//! job there with 1-5 charges left; the journal shows "Builder postpones a
//! job after a safe retreat" 49 times as Builders stepped off and came back
//! to the same tiles four turns later. A captured Builder is its cost lost
//! and a Builder handed to the rival.
//!
//! **The gene.** Where it alone switches the Builder's reach safety on
//! (`builder_reach_is_war_only`), the Builder's reach
//! (`AdvancedAi::builder_reach`) counts the units of every owner at war
//! with us except the barbarians, and the shipped Builder reach responses
//! read it: a job tile inside it is not a job today, a route step into it
//! sidesteps or holds, and a Builder standing inside it flees first (the
//! response the captures above lacked: a Builder working a job tile stays
//! on it while a major's unit walks up). At
//! peace the reach is empty and the Builder moves exactly as before. Under
//! `civilian-out-of-reach`, or the live lessons without
//! `builders-work-through-raiders`, the Builder keeps the full reach as
//! before. Settlers are untouched. Off, nothing changes.
//!
//! **Probe** (`gene_screen --games 6 --live-genome`, seeds 99352300-05, 17
//! seats on, 19 off): units lost to majors fell from 1.47 to 0.76 a seat
//! while units lost to barbarians held (3.16 off, 3.41 on); win 23.5% on
//! against 10.5% off (z +1.16) and share z +1.29. Armed on the live seat.

#[cfg(test)]
#[path = "builders_dodge_the_war_reach/tests.rs"]
mod tests;
