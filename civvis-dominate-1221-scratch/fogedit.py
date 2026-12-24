p='src/ai/advanced/settler_fallback_takes_seen_ground.rs'; s=open(p).read()
def one(a,b):
    global s
    assert s.count(a)==1,(s.count(a),a[:80]); s=s.replace(a,b)
a=s.index("            Self::LandEdge => {"); b=s.index("        }\n    }\n}\n\nimpl AdvancedAi {")
s=s[:a]+"            Self::NotSea => !AdvancedAi::fog_is_sea(g, pos),\n"+s[b:]
one("""#[derive(Clone, Copy)]
pub(super) enum Ground {
    Seen,
    LandEdge,
    Any,
}""","""/// How far [`AdvancedAi::fog_is_sea`] looks for seen plots around fog.
const FOG_SIGHT: i32 = 3;

#[derive(Clone, Copy)]
pub(super) enum Ground {
    Seen,
    /// Any plot but fog that is almost surely sea ([`AdvancedAi::fog_is_sea`]).
    NotSea,
    Any,
}""")
a=s.index("    /// Two stretches of Coast without any known land also suggest water."); b=s.index("    /// A march into fog is provisional.")
s=s[:a]+'''    /// Whether `pos` is fog that is almost surely sea: the nearest plots seen
    /// around it, at most [`FOG_SIGHT`] tiles away, are all sea, or one beside
    /// it is Ocean, which never touches land.
    pub(super) fn fog_is_sea(g: &Game, pos: Pos) -> bool {
        if !Self::plot_is_unseen(g, pos) {
            return false;
        }
        for reach in 1..=FOG_SIGHT {
            let (mut sea, mut land, mut ocean) = (false, false, false);
            for near in g.wring(pos, reach) {
                let Some(tile) = g.map.get(near) else { continue };
                if g.rules.is_unknown(tile) {
                    continue;
                }
                if g.rules.is_water(tile) {
                    sea = true;
                    ocean |= tile.terrain == "ocean";
                } else {
                    land = true;
                }
            }
            if sea || land {
                return !land || (reach == 1 && ocean);
            }
        }
        false
    }

'''+s[b:]
one("""    /// return them; both keep their ranked order. Outside the native policy
""","""    /// return them; both keep their ranked order, and fog that is almost
    /// surely sea is in neither. Outside the native policy
""")
one("""            .partition(|(pos, _)| !Self::plot_is_unseen(g, *pos));
""","""            .filter(|(pos, _)| !Self::fog_is_sea(g, *pos))
            .partition(|(pos, _)| !Self::plot_is_unseen(g, *pos));
""")
one("""//! 3. Only then are the ranked tier's unseen plots asked, in its order, and
//!    after them tier 3 over every plot. If the native expansion fallback
//!    names fog facing open water, try a nearby continuation of land first.
""","""//! 3. Only then are the ranked tier's unseen plots asked, in its order, and
//!    after them tier 3 over every plot.
//!
//! Fog that is almost surely sea is never named, nor walked to by a stranded
//! Settler while other fog is in reach ([`AdvancedAi::fog_is_sea`]).
//!
//! ## Which fog is sea (2026-12-24)
//!
//! Every plot unseen at turn 15, 25 or 35 of 142 live games and seen later, by
//! the nearest plots seen around it then:
//!
//! | Nearest seen plots | 1 tile away | 2 tiles | 3 tiles |
//! |---|---|---|---|
//! | all land | land 89-99% | 83% | 74% |
//! | land and Coast | 42-64% | 39% | 35% |
//! | all Coast | 0-10% | 8% | 9% |
//! | all sea, Ocean among them | 0% of 2,265 | 1% | 2% |
//!
//! Before this, fog facing open water gave way only to land-facing fog at most
//! two tiles farther off, and was kept where there was none. In
//! `single-20261224T225040Z` the Settler seat 5 trained on turn 16 was sent to
//! (31, 18), (33, 18) and (33, 32), all three sea, and back again. It walked
//! until turn 128 and founded nothing.
""")
open(p,'w').write(s)
p='src/ai/advanced/settler_never_idles.rs'; s=open(p).read()
one("""                return Some(self.reconsider_ocean_site(g, pid, uid, site, avoided, cache));
            }
        }
        let site = self.exhaustion_legal_site_with_cache(
            g,
            pid,
            uid,
            radius,
            avoided,
            Ground::Any,
            cache,
        )?;
        Some(self.reconsider_ocean_site(g, pid, uid, site, avoided, cache))
""","""                return Some(site);
            }
        }
        let ground = if self.exhaustion_prefers_seen_ground(g, pid) {
            Ground::NotSea
        } else {
            Ground::Any
        };
        self.exhaustion_legal_site_with_cache(g, pid, uid, radius, avoided, ground, cache)
""")
one("""        let Some(next) = g
            .route_step_to_any(uid, &goals)
            .filter(|next| g.can_move(uid, *next))
        else {
            return false;
        };
        let reach = self.barbarian_reach(g, pid, current, REACH_SCAN_RADIUS);
        if !self.watchdog_tile_is_safe""","""        // Fog behind the sea shows no site: look behind the land first.
        let goals = if self.exhaustion_prefers_seen_ground(g, pid) {
            let (sea, land): (HashSet<Pos>, HashSet<Pos>) =
                goals.into_iter().partition(|pos| Self::fog_is_sea(g, *pos));
            if land.is_empty() {
                sea
            } else {
                land
            }
        } else {
            goals
        };
        let Some(next) = g
            .route_step_to_any(uid, &goals)
            .filter(|next| g.can_move(uid, *next))
        else {
            return false;
        };
        let reach = self.barbarian_reach(g, pid, current, REACH_SCAN_RADIUS);
        if !self.watchdog_tile_is_safe""")
open(p,'w').write(s)
p='src/ai/advanced/settler_fallback_takes_seen_ground/tests.rs'; s=open(p).read()
a=s.index("#[test]\nfn only_an_unknown_extension_of_land"); b=s.index("#[test]\nfn the_stock_agent_starts_without_the_gene")
s=s[:a]+'''/// Give the plots `reach` tiles from `site` these terrains, in turn.
fn ring(g: &mut Game, site: Pos, reach: i32, terrains: &[&str]) {
    for (at, pos) in g.wring(site, reach).into_iter().enumerate() {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = terrains[at % terrains.len()].into();
        tile.assumed_traversable = tile.terrain == "unknown";
        tile.feature = None;
    }
}

#[test]
fn fog_is_sea_when_the_nearest_ground_seen_is() {
    let (mut g, _) = board();
    let site = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|&pos| g.wdisk(pos, 4).len() == 61)
        .unwrap();
    assert!(!AdvancedAi::fog_is_sea(&g, site), "a seen plot is no fog");
    fog(&mut g, site);
    let cases: [(i32, &[&str], bool); 13] = [
        (1, &["coast"], true),
        (1, &["coast", "unknown", "unknown"], true),
        (1, &["ocean", "unknown"], true),
        (1, &["grassland", "coast"], false),
        // Ocean never touches land.
        (1, &["grassland", "ocean"], true),
        (1, &["grassland", "unknown"], false),
        // Deeper fog is read by the nearest ring with anything seen in it.
        (2, &["coast"], true),
        (2, &["grassland", "ocean"], false),
        (3, &["ocean", "unknown"], true),
        (3, &["grassland"], false),
        (3, &["grassland", "coast"], false),
        // Four tiles off says nothing about it.
        (4, &["ocean"], false),
        (4, &["grassland"], false),
    ];
    for (reach, terrains, sea) in cases {
        for nearer in 1..reach {
            ring(&mut g, site, nearer, &["unknown"]);
        }
        ring(&mut g, site, reach, terrains);
        assert_eq!(AdvancedAi::fog_is_sea(&g, site), sea, "{reach}: {terrains:?}");
    }
}

#[test]
fn a_settler_is_not_sent_to_fog_that_is_sea() {
    let (mut g, uid) = board();
    // One legal site in reach, and it is fog.
    let site = agent(true)
        .exhaustion_legal_site(&g, 0, uid, 6, None, true)
        .unwrap();
    let others: Vec<Pos> = g.map.tiles.keys().copied().filter(|p| *p != site).collect();
    Arc::make_mut(&mut g.blocked_city_sites).extend(others);
    fog(&mut g, site);
    let named = |g: &Game, ground| {
        agent(true).exhaustion_legal_site_with_cache(
            g,
            0,
            uid,
            6,
            None,
            ground,
            &mut Default::default(),
        )
    };
    ring(&mut g, site, 1, &["grassland"]);
    assert_eq!(named(&g, super::Ground::NotSea), Some(site));
    ring(&mut g, site, 1, &["grassland", "ocean"]);
    assert_eq!(named(&g, super::Ground::Any), Some(site));
    assert_eq!(named(&g, super::Ground::NotSea), None);

    let mut ranked = vec![(site, 50.0)];
    let fogged = agent(true).exhaustion_fog_set_aside(&g, 0, &mut ranked);
    assert!(ranked.is_empty() && fogged.is_empty());
    let mut untouched = vec![(site, 50.0)];
    agent(false).exhaustion_fog_set_aside(&g, 0, &mut untouched);
    assert_eq!(untouched, vec![(site, 50.0)]);
}

'''+s[b:]
open(p,'w').write(s); print('edited')
