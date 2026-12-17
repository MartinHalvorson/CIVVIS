//! `statue-civic-before-the-spy-civics`: on a Diplomatic seat, the Spy
//! civics of `rival-science-run-opens-the-spy-civics` wait while the Statue
//! of Liberty's civic road is open.
//!
//! **Why (calibrated Deity proxy, 2026-12-16).** Same seeds, same civs, same
//! genome (the live genome with the Statue genes): the Science lane won the
//! Diplomatic victory in 44 of 60 games, the Diplomatic lane in 30
//! (seeds `2026121599000..029` and `2026121598000..029`; the lanes disagreed
//! on 22 seeds and the Science lane won 18 of them). The Diplomatic seat
//! made 28 Culture a turn at t100 against 34 (52 against 53 at t150), held
//! 15 civics at t100 against 19, adopted Civil Engineering at t143 against
//! t126 and started the Statue at t149 against t130 (medians). Its losses
//! ended on 15-19 of the twenty points.
//!
//! The journal of seed `…010` (Ottomans) shows the order. Both seats had a
//! rival making well over 1.5 times their Science from about t70, so
//! `rival-science-run-opens-the-spy-civics` named Diplomatic Service, then
//! Nationalism, ahead of the government ladder, but only off a Science aim:
//!
//! | Civic | Science lane | Diplomatic lane |
//! |---|---|---|
//! | Divine Right (tier two) | t72 | t122 |
//! | Diplomatic Service | t118 | t78 |
//! | Nationalism | t128 | t110 |
//! | Civil Engineering | t110 | t132 |
//! | Statue started | t123 | t163 |
//! | Result | won t172, 20 points | lost t186 to Science, 19 points |
//!
//! `diplo_statue_civic_goal` names Civil Engineering only once a tier-two
//! government civic is held, and the Spy civics held the slot ahead of the
//! ladder that brings one. The Spy civics feed the space-race denial, which
//! a Diplomatic seat with the Statue still to build cannot afford first:
//! the Statue is four of its twenty points.
//!
//! **What it does.** With the gene on, the Spy civic goal is `None` on a
//! seat aiming at Diplomacy, with the Diplomatic victory on and the lane not
//! lost, while the Statue of Liberty is open, Civil Engineering is not
//! adopted, and a city of ours holds a Harbor that leaves the Statue a site
//! or has a Harbor site with room for it. The government ladder and the
//! Statue's civic goal then run as on a Science seat. Once Civil Engineering
//! is adopted, the Statue is gone, or no city can host it, the Spy civics
//! resume. Other seats, and the gene off, are unchanged.

use super::*;

impl AdvancedAi {}
