//! SCRATCH: log lines of a test, kept by game and written on its rows, and the
//! dials a test sets. Never for `main`.
use std::collections::BTreeMap;
use std::sync::Mutex;

static NOTES: Mutex<BTreeMap<u64, Vec<String>>> = Mutex::new(BTreeMap::new());

/// Keep a line for the game on `seed`.
pub fn note(seed: u64, line: String) {
    if let Ok(mut notes) = NOTES.lock() {
        notes.entry(seed).or_default().push(line);
    }
}

/// The lines of the game on `seed`, once.
pub fn take(seed: u64) -> Vec<String> {
    let mut lines = NOTES
        .lock()
        .ok()
        .and_then(|mut notes| notes.remove(&seed))
        .unwrap_or_default();
    let paid = PAID.lock().ok().and_then(|mut all| all.remove(&seed));
    let owed = OWED.lock().ok().and_then(|mut all| all.remove(&seed));
    if let Ok(mut all) = SOLD.lock() {
        all.remove(&seed);
    }
    if std::env::var_os("CIVVIS_GIFTS").is_some() {
        let on: String = gifts(seed)
            .iter()
            .map(|&g| if g { '1' } else { '0' })
            .collect();
        let given = GIVEN
            .lock()
            .ok()
            .and_then(|mut all| all.remove(&seed))
            .unwrap_or_default();
        lines.push(format!("GIFTS {on} {given:?}"));
    }
    if let Some(paid) = paid.filter(|_| owed.is_some()) {
        lines.push(format!("FVP {paid:.0}"));
    }
    lines
}

/// `CIVVIS_FAVOR=from:until:reserve:lot`: our seat sells Favor to a rival at peace.
pub fn favor() -> Option<(u32, u32, f64, f64)> {
    static SET: std::sync::OnceLock<Option<(u32, u32, f64, f64)>> = std::sync::OnceLock::new();
    *SET.get_or_init(|| {
        let set = std::env::var("CIVVIS_FAVOR").ok()?;
        let v: Vec<f64> = set
            .split(':')
            .map(|x| x.parse().expect("CIVVIS_FAVOR"))
            .collect();
        Some((v[0] as u32, v[1] as u32, v[2], v[3]))
    })
}

type Debt = (usize, f64, u32);
static OWED: Mutex<BTreeMap<u64, Vec<Debt>>> = Mutex::new(BTreeMap::new());
static PAID: Mutex<BTreeMap<u64, f64>> = Mutex::new(BTreeMap::new());

/// What buyers of the game on `seed` owe our seat a turn, and until when.
pub fn debts(seed: u64) -> Vec<Debt> {
    OWED.lock()
        .ok()
        .and_then(|all| all.get(&seed).cloned())
        .unwrap_or_default()
}

pub fn owe(seed: u64, debt: Debt) {
    if let Ok(mut all) = OWED.lock() {
        all.entry(seed).or_default().push(debt);
    }
}

pub fn paid(seed: u64, gold: f64) {
    if let Ok(mut all) = PAID.lock() {
        *all.entry(seed).or_default() += gold;
    }
}

static SOLD: Mutex<BTreeMap<u64, Vec<(String, u32)>>> = Mutex::new(BTreeMap::new());

/// Whether our seat's `kind` is away on a sale of the game on `seed`.
pub fn sold(seed: u64, kind: &str, turn: u32) -> bool {
    SOLD.lock().is_ok_and(|all| {
        all.get(&seed)
            .is_some_and(|v| v.iter().any(|(k, ends)| k == kind && turn < *ends))
    })
}

pub fn sell(seed: u64, kind: String, ends: u32) {
    if let Ok(mut all) = SOLD.lock() {
        all.entry(seed).or_default().push((kind, ends));
    }
}

/// `CIVVIS_SOLE=from`: last copies of our own Luxuries go for Gold from that turn.
pub fn sole() -> Option<u32> {
    static ON: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("CIVVIS_SOLE").ok()?.parse().ok())
}

/// `CIVVIS_LUX=spare:gold:percent`: buy a missing Luxury until every city has
/// `spare` Amenities to spare, at `gold` a copy, closing `percent` of asks.
pub fn lux() -> Option<(i64, f64, u64)> {
    static ON: std::sync::OnceLock<Option<(i64, f64, u64)>> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let word = std::env::var("CIVVIS_LUX").ok()?;
        let mut bits = word.split(':');
        Some((
            bits.next()?.parse().ok()?,
            bits.next()?.parse().ok()?,
            bits.next()?.parse().ok()?,
        ))
    })
}

/// `CIVVIS_DOOM=from:gold:hurt`: sell a falling city from that turn.
pub fn doom() -> Option<(u32, f64, f64)> {
    static ON: std::sync::OnceLock<Option<(u32, f64, f64)>> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let word = std::env::var("CIVVIS_DOOM").ok()?;
        let mut bits = word.split(':');
        Some((
            bits.next()?.parse().ok()?,
            bits.next()?.parse().ok()?,
            bits.next()?.parse().ok()?,
        ))
    })
}

/// `CIVVIS_SPREAD=percent`: rival chairs' armies differ as live ones do, at
/// that percent of the spread read in 34 live games.
pub fn spread() -> Option<f64> {
    static ON: std::sync::OnceLock<Option<f64>> = std::sync::OnceLock::new();
    *ON.get_or_init(|| Some(std::env::var("CIVVIS_SPREAD").ok()?.parse::<f64>().ok()? / 100.0))
}

/// `CIVVIS_LATEWAR=from:percent`: the chairs' war rate from that turn, as a
/// percent of what it was.
pub fn late_war() -> Option<(u32, u32)> {
    static ON: std::sync::OnceLock<Option<(u32, u32)>> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let word = std::env::var("CIVVIS_LATEWAR").ok()?;
        let mut bits = word.split(':');
        Some((bits.next()?.parse().ok()?, bits.next()?.parse().ok()?))
    })
}

/// `CIVVIS_ANNEX=reach:turn+turn`: on each of those turns the nearest city-state
/// within `reach` tiles of a city of ours falls to us and is kept, for nothing.
pub fn annex() -> Option<&'static (i32, Vec<u32>)> {
    static ON: std::sync::OnceLock<Option<(i32, Vec<u32>)>> = std::sync::OnceLock::new();
    ON.get_or_init(|| {
        let word = std::env::var("CIVVIS_ANNEX").ok()?;
        let (reach, turns) = word.split_once(':')?;
        Some((
            reach.parse().ok()?,
            turns.split('+').filter_map(|t| t.parse().ok()).collect(),
        ))
    })
    .as_ref()
}

/// `CIVVIS_PAL=from:count:gold`: from that turn our seat has at least `count`
/// declared friends, the nearest majors at peace with it. `gold` for each new
/// one, over 30 turns; one we already had comes back for nothing.
pub fn pal() -> Option<(u32, usize, f64)> {
    static ON: std::sync::OnceLock<Option<(u32, usize, f64)>> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let word = std::env::var("CIVVIS_PAL").ok()?;
        let mut bits = word.split(':');
        Some((
            bits.next()?.parse().ok()?,
            bits.next()?.parse().ok()?,
            bits.next()?.parse().ok()?,
        ))
    })
}

/// Friends bought in the game on `seed`: the rival, Gold a turn, until when.
static PALS: Mutex<BTreeMap<u64, Vec<(usize, f64, u32)>>> = Mutex::new(BTreeMap::new());

pub fn pals(seed: u64) -> Vec<(usize, f64, u32)> {
    PALS.lock()
        .ok()
        .and_then(|all| all.get(&seed).cloned())
        .unwrap_or_default()
}

pub fn new_pal(seed: u64, pal: (usize, f64, u32)) {
    if let Ok(mut all) = PALS.lock() {
        all.entry(seed).or_default().push(pal);
    }
}

/// `CIVVIS_MEETPAL=from:percent`: a major first met on or after that turn is won
/// over at the meeting with that chance, and stays our declared friend.
pub fn meetpal() -> Option<(u32, u64)> {
    static ON: std::sync::OnceLock<Option<(u32, u64)>> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let word = std::env::var("CIVVIS_MEETPAL").ok()?;
        let (from, percent) = word.split_once(':')?;
        Some((from.parse().ok()?, percent.parse().ok()?))
    })
}

/// `CIVVIS_CAMP=from:count`: from that turn our seat's `count` cities nearest a
/// rival each get an Encampment for nothing, on the rival's side.
pub fn camp() -> Option<(u32, usize)> {
    static ON: std::sync::OnceLock<Option<(u32, usize)>> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let word = std::env::var("CIVVIS_CAMP").ok()?;
        let (from, count) = word.split_once(':')?;
        Some((from.parse().ok()?, count.parse().ok()?))
    })
}

/// `CIVVIS_VIC=paid|free:from`: Victor stands where the danger is. `paid`: he and
/// Garrison Commander take our seat's first two titles from that turn; `free`: he
/// comes for nothing on that turn, with Garrison Commander.
pub fn vic() -> Option<(bool, u32)> {
    static ON: std::sync::OnceLock<Option<(bool, u32)>> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let word = std::env::var("CIVVIS_VIC").ok()?;
        let (kind, from) = word.split_once(':')?;
        assert!(kind == "paid" || kind == "free", "CIVVIS_VIC");
        Some((kind == "free", from.parse().ok()?))
    })
}

/// `CIVVIS_RICH=percent`: our seat's cities make that much more Production all game.
pub fn rich() -> Option<f64> {
    static ON: std::sync::OnceLock<Option<f64>> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("CIVVIS_RICH").ok()?.parse().ok())
}

/// `CIVVIS_SETTLER=turn`: our seat gets one Settler for nothing in its capital then.
pub fn settler() -> Option<u32> {
    static ON: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("CIVVIS_SETTLER").ok()?.parse().ok())
}

/// `CIVVIS_WARLOG`: print every war front opened with Canada, and how.
pub fn warlog() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("CIVVIS_WARLOG").is_ok())
}

/// `CIVVIS_NOJOIN`: casts no vote on an Emergency that would put it at war. `even`
/// or `odd`: those seats, unless they are at war with the target already (self-play).
/// Any other word: our seat, always, as the live control mod does.
pub fn nojoin(pid: usize, ours: bool, at_war: bool) -> bool {
    static ON: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    match ON
        .get_or_init(|| std::env::var("CIVVIS_NOJOIN").ok())
        .as_deref()
    {
        None => false,
        Some("even") => pid % 2 == 0 && !at_war,
        Some("odd") => pid % 2 == 1 && !at_war,
        Some(_) => ours,
    }
}

/// `CIVVIS_ACTLOG`: print every order of our seat but its moves.
pub fn actlog() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("CIVVIS_ACTLOG").is_ok())
}

/// `CIVVIS_SITEPROBE=q,r` (axial): what each ranked Settler search makes of that plot, on stderr.
pub fn siteprobe() -> Option<(i32, i32)> {
    static READ: std::sync::OnceLock<Option<(i32, i32)>> = std::sync::OnceLock::new();
    *READ.get_or_init(|| {
        let text = std::env::var("CIVVIS_SITEPROBE").ok()?;
        let (q, r) = text.split_once(',')?;
        Some((q.parse().ok()?, r.parse().ok()?))
    })
}

/// `CIVVIS_CSBUF=n`: a Settler stays `n` tiles clear of a known city-state in place of six (3 = no more than the founding distance).
pub fn csbuf(rule: i32) -> i32 {
    static READ: std::sync::OnceLock<Option<i32>> = std::sync::OnceLock::new();
    READ.get_or_init(|| std::env::var("CIVVIS_CSBUF").ok()?.parse().ok())
        .unwrap_or(rule)
}

/// `CIVVIS_DECK=1`: our seat's measured policy cards keep their seats against the plan's names, as in a league game.
pub fn deck(g: &crate::game::Game, pid: usize) -> bool {
    static READ: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *READ.get_or_init(|| std::env::var("CIVVIS_DECK").is_ok()) && g.handicap_exempt.contains(&pid)
}

/// The gifts of the growth test, each in a quarter of the games.
pub const GIFTS: [&str; 10] = [
    "housing", "amenity", "improve", "food", "settler", "soldier", "district", "building", "walls",
    "all",
];
static GIVEN: Mutex<BTreeMap<u64, [f64; 10]>> = Mutex::new(BTreeMap::new());

/// Which gifts the game on `seed` pays: none unless `CIVVIS_GIFTS` is set.
pub fn gifts(seed: u64) -> [bool; 10] {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let mut out = [false; 10];
    if *ON.get_or_init(|| std::env::var_os("CIVVIS_GIFTS").is_some()) {
        for (i, on) in out.iter_mut().enumerate() {
            let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)
                ^ (i as u64 + 1).wrapping_mul(0xD6E8_FEB8_6659_FD93);
            x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            *on = (x ^ (x >> 31)) % 4 == 0;
        }
    }
    out
}

/// Count what a gift paid.
pub fn given(seed: u64, gift: usize, amount: f64) {
    if let Ok(mut all) = GIVEN.lock() {
        all.entry(seed).or_default()[gift] += amount;
    }
}

/// `CIVVIS_WIDE=more:until`: our seat may have that many more Settlers in hand until that turn.
pub fn wide() -> Option<(usize, u32)> {
    static ON: std::sync::OnceLock<Option<(usize, u32)>> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let set = std::env::var("CIVVIS_WIDE").ok()?;
        let (more, until) = set.split_once(':')?;
        Some((more.parse().ok()?, until.parse().ok()?))
    })
}

/// `CIVVIS_DENY=building:walls@1-60,army4@1-60`: builds and purchases our seat may not start in
/// those turns; `armyN` = no soldier while N stand.
fn deny_rules() -> &'static [(String, u32, u32)] {
    static ON: std::sync::OnceLock<Vec<(String, u32, u32)>> = std::sync::OnceLock::new();
    ON.get_or_init(|| {
        std::env::var("CIVVIS_DENY")
            .unwrap_or_default()
            .split(',')
            .filter_map(|p| {
                let (key, span) = p.split_once('@')?;
                let (from, to) = span.split_once('-')?;
                Some((key.to_string(), from.parse().ok()?, to.parse().ok()?))
            })
            .collect()
    })
}

/// Writes the seat's blocked builds and purchases for this turn.
pub fn deny(g: &mut crate::game::Game, pid: usize) {
    if g.turn <= 2 && std::env::var_os("CIVVIS_UNITS").is_some() {
        for u in g.units.values() {
            eprintln!(
                "UNITS t{} seen by {pid}: owner {} {} at {:?} hp {} moves {}",
                g.turn, u.owner, u.kind, u.pos, u.hp, u.moves_left
            );
        }
    }
    if deny_rules().is_empty() || !g.handicap_exempt.contains(&pid) {
        return;
    }
    let army = g
        .units
        .values()
        .filter(|u| u.owner == pid && g.rules.units[u.kind.as_str()].class == "military")
        .count() as u32;
    let mut keys: std::collections::BTreeSet<String> = deny_rules()
        .iter()
        .filter(|(_, from, to)| (*from..=*to).contains(&g.turn))
        .map(|(key, _, _)| key.clone())
        .collect();
    let full = keys
        .iter()
        .filter_map(|k| k.strip_prefix("army")?.parse::<u32>().ok())
        .any(|cap| army >= cap);
    if full {
        for (name, unit) in &g.rules.units {
            if unit.class == "military" {
                keys.insert(format!("unit:{name}"));
            }
        }
    }
    let blocked: std::collections::BTreeMap<u32, std::collections::BTreeSet<String>> =
        if keys.is_empty() {
            Default::default()
        } else {
            g.player_city_ids(pid)
                .into_iter()
                .map(|c| (c, keys.clone()))
                .collect()
        };
    g.replace_blocked_purchases(blocked.clone());
    g.replace_blocked_production(blocked);
}

/// `CIVVIS_AMEN=more:from:to`: that many Amenities for nothing in every city of our seat in those turns.
pub fn amen() -> Option<(i64, u32, u32)> {
    static ON: std::sync::OnceLock<Option<(i64, u32, u32)>> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let set = std::env::var("CIVVIS_AMEN").ok()?;
        let mut bits = set.split(':');
        Some((
            bits.next()?.parse().ok()?,
            bits.next()?.parse().ok()?,
            bits.next()?.parse().ok()?,
        ))
    })
}

/// `CIVVIS_FLOOR=cities:turn`: the early Settler floor of our seat.
pub fn floor() -> Option<(usize, u32)> {
    static ON: std::sync::OnceLock<Option<(usize, u32)>> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let set = std::env::var("CIVVIS_FLOOR").ok()?;
        let (cities, until) = set.split_once(':')?;
        Some((cities.parse().ok()?, until.parse().ok()?))
    })
}

/// SCRATCH: `CIVVIS_PRODL=1`: what our seat's Production is made of, one line of
/// `key=value` on the turns of the live reader (`prodlive.py`).
pub fn production_ledger(g: &crate::game::Game, pid: usize) {
    if std::env::var_os("CIVVIS_PRODL").is_none()
        || !g.handicap_exempt.contains(&pid)
        || !matches!(g.turn, 30 | 40 | 50 | 60 | 70 | 80 | 90 | 100 | 110 | 130)
    {
        return;
    }
    let mut n: std::collections::BTreeMap<String, f64> = Default::default();
    let mut add = |k: &str, v: f64| *n.entry(k.to_string()).or_default() += v;
    for cid in g.player_city_ids(pid) {
        let city = &g.cities[&cid];
        let l = g.city_yield_ledger(cid);
        add("cities", 1.0);
        add("pop", f64::from(city.pop));
        add("total", g.city_yields(cid).production);
        add("center", l.center.production);
        add(
            "specialists",
            l.specialists.iter().map(|s| s.1.production).sum(),
        );
        add("nspec", l.specialists.len() as f64);
        add(
            "districts",
            l.districts.iter().map(|d| d.2.production).sum(),
        );
        add(
            "buildings",
            city.buildings
                .iter()
                .filter_map(|b| g.rules.buildings.get(b.as_str()))
                .map(|b| b.yields.production)
                .sum(),
        );
        for (pos, y) in &l.tiles {
            let t = &g.map.tiles[pos];
            add("tiles", y.production);
            add("tilefood", y.food);
            add("ntiles", 1.0);
            let what = match &t.improvement {
                Some(i) => i.to_string(),
                None if t.wonder.is_some() || t.district.is_some() => "district".into(),
                None => "bare".into(),
            };
            add(&format!("n_{what}"), 1.0);
            add(&format!("p_{what}"), y.production);
            if t.hills {
                add("hills", 1.0);
            }
            if let Some(f) = &t.feature {
                add(&format!("f_{f}"), 1.0);
            }
            if t.resource.is_some() {
                add("resource", 1.0);
            }
        }
    }
    let line: Vec<String> = n.iter().map(|(k, v)| format!("{k}={v:.1}")).collect();
    eprintln!("PRODL t={} {}", g.turn, line.join(" "));
}

/// SCRATCH: `CIVVIS_LEAN=x`: our seat's citizens' lean on Production.
pub fn lean(g: &crate::game::Game, pid: usize) -> Option<f64> {
    static LEAN: std::sync::OnceLock<Option<f64>> = std::sync::OnceLock::new();
    let set = *LEAN.get_or_init(|| std::env::var("CIVVIS_LEAN").ok()?.parse().ok());
    set.filter(|_| g.handicap_exempt.contains(&pid))
}

/// SCRATCH: `CIVVIS_LEANALL=x`: added to our seat's citizens' weight of
/// Production to turn 120, whatever the seat's goal.
pub fn lean_all(g: &crate::game::Game, pid: usize) -> Option<f64> {
    static LEAN: std::sync::OnceLock<Option<f64>> = std::sync::OnceLock::new();
    let set = *LEAN.get_or_init(|| std::env::var("CIVVIS_LEANALL").ok()?.parse().ok());
    set.filter(|_| g.turn <= 120 && g.handicap_exempt.contains(&pid))
}

/// `CIVVIS_ONLUX=x`: our seat adds `x` to a city site whose own plot holds a Luxury kind it has
/// not connected: the City Center connects it at once, with no Builder and no technology.
fn onlux_set() -> Option<f64> {
    static ON: std::sync::OnceLock<Option<f64>> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("CIVVIS_ONLUX").ok()?.parse().ok())
}

fn luxury_at(g: &crate::game::Game, pos: crate::Pos) -> Option<crate::name::Name> {
    let resource = g.map.get(pos)?.resource?;
    (g.rules.resources.get(&resource)?.class == "luxury").then_some(resource)
}

pub fn onlux(g: &crate::game::Game, pid: usize, pos: crate::Pos) -> f64 {
    let Some(worth) = onlux_set() else {
        return 0.0;
    };
    if !g.handicap_exempt.contains(&pid) {
        return 0.0;
    }
    match luxury_at(g, pos) {
        Some(kind) if g.connected_resource_count(pid, kind.as_str()) == 0 => worth,
        _ => 0.0,
    }
}

/// With `CIVVIS_ONLUX` set (0 too): at turns 12, 30, 60 and 100, our cities and those on a Luxury.
pub fn onlux_note(g: &crate::game::Game, pid: usize) {
    if onlux_set().is_none()
        || !matches!(g.turn, 12 | 30 | 60 | 100)
        || !g.handicap_exempt.contains(&pid)
    {
        return;
    }
    let ids = g.player_city_ids(pid);
    let on: Vec<String> = ids
        .iter()
        .filter_map(|cid| luxury_at(g, g.cities[cid].pos))
        .map(|kind| kind.to_string())
        .collect();
    eprintln!(
        "ONLUX t={} cities={} on={} {}",
        g.turn,
        ids.len(),
        on.len(),
        on.join(",")
    );
}

/// The fork this thread's game plays: from turn `.0` on with dice `.1` and plan `.2`.
/// `CIVVIS_FORK=turn:first seed:maps:plans` plays game `first + k` on the map of
/// `first + k % maps`, with plan `k / maps % plans` and dice `k / maps / plans`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Fork {
    pub turn: u32,
    pub dice: u64,
    pub plan: usize,
}

thread_local! {
    static FORK: std::cell::Cell<Fork> = const { std::cell::Cell::new(Fork { turn: 0, dice: 0, plan: 0 }) };
}

/// This thread's fork, `turn` 0 when there is none.
pub fn fork() -> Fork {
    FORK.with(std::cell::Cell::get)
}

/// The game index and map seed a game is really played on; sets this thread's fork.
pub fn unfold(game: usize, seed: u64) -> (usize, u64) {
    static DIAL: std::sync::OnceLock<Option<[u64; 4]>> = std::sync::OnceLock::new();
    let dial = DIAL.get_or_init(|| {
        let word = std::env::var("CIVVIS_FORK").ok()?;
        let part: Vec<u64> = word.split(':').filter_map(|p| p.parse().ok()).collect();
        part.try_into().ok()
    });
    let Some([turn, first, maps, plans]) = *dial else {
        return (game, seed);
    };
    let k = seed - first;
    FORK.with(|cell| {
        cell.set(Fork {
            turn: turn as u32,
            dice: k / maps / plans,
            plan: (k / maps % plans) as usize,
        });
    });
    ((k % maps) as usize, first + k % maps)
}

/// `seed` with this fork's dice from its turn on.
pub fn reroll(seed: u64, turn: u32) -> u64 {
    let fork = fork();
    if fork.turn == 0 || turn < fork.turn {
        return seed;
    }
    seed ^ (fork.dice + 1).wrapping_mul(0xD1B5_4A32_D192_ED03)
}
