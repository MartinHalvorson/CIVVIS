//! A local fight as numbers: the dice, the host AI's habits, and a compact
//! copy of the battle that plays forward.
//!
//! - `dice` carries a blow's whole damage distribution through a volley,
//!   wound penalty included, so a kill is a probability and not a margin.
//!   Checked against the live host: 4,669 strikes, dealt/preview mean 0.997,
//!   range 0.80-1.20. Its `death_chance` prices a defender's next turn for
//!   `defend_force_holds_the_city`.
//! - `host_enemy` holds when a visible enemy strikes and whom, fitted to live
//!   games (`docs/HOST_ENEMY_MODEL.md`). `defend_force_holds_the_city` and
//!   `host_tactics.rs` read it.
//! - `model` plays a siege or field fight forward, both sides on scripted
//!   turns, for `assault_forecast`.
//!
//! A search over this model, gene `battle-solver`, chose whole turns from
//! 2026-11 to 2026-12-16. It lost self-play games and cost 4% more compute,
//! so it was cut.

pub(super) mod dice;
pub mod host_enemy;
pub(super) mod model;
