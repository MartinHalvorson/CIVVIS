# Upgrading the deployment chassis from `no-city-limit` to `no-city-limit-2`

2027-01-02. Across the newest 50,000 games of self-play (`python3 tools/codemap.py --gene no-city-limit`),
`no-city-limit` version 1 reads `-2.64` percentage points of per-seat win rate (`z = -26.3`)
because pre-target land-grab pricing and a fixed `0.78 * max_turns` payback horizon push
fair-play seats into late negative-payback cities. `no-city-limit-2` (#13775, #13801, #13816;
`src/ai/advanced/no_city_limit.rs`) replaces `no-city-limit` in `DEPLOYMENT_CHASSIS_GENES` and
`ForwardSettle` (`src/strategies.rs`), `SITE_EXPERIMENT_GENES`
(`src/ai/advanced/site_deployment.rs`), and `ROSTER_GENES` (`tools/civ6_solo.py`). This note
records the three hosted paired bundle confirmations behind the chassis upgrade.

## What `no-city-limit-2` changes relative to version 1

- **Fair-play seats (`seat_cheat_level < 2` or `None`):** expansion under `no-city-limit-2`
  activates strictly above `plan.desired_cities` and prices each candidate city from its origin
  city's actual Settler cost, mode- and rival-capped game horizons (`0.56 * max_turns` on Better
  Balanced Game or `8+` major tables, `0.65 * max_turns` on Standard 6-player tables, tightened
  further by rival space and tourism clocks), empire Amenity strain drag, and peaceful width caps
  (2 parallel Settlers without Ancestral Hall, 3 with Ancestral Hall). Extra expansion pauses
  during `Goal::Recovery` and outgunned major wars, and protects queues with heavy invested
  Production or active win-condition projects.
- **Emperor+ handicap-bonus seats (`seat_cheat_level >= 2`):** #13816 routes bonus-fueled seats
  through `v1_no_city_limit_for`, preserving version 1's wide expansion curve byte for byte.

## Hosted paired bundle confirmations (`DEPLOYMENT_GENOME + no-city-limit-2` vs `+ no-city-limit`)

All three evaluations compared the 462-gene deployment chassis directly (`--mode bundle --with
no-city-limit-2 --without no-city-limit`). Each shape stands on its own disjoint map sample;
deltas across shapes are not summed.

### 1. Ten-player simultaneous CPL stressor (`cpl-stressor-viable`, `2 x 150` maps)

Two disjoint 150-map blocks (`300` paired maps = `600` ten-player games = `6,000` seats, seeds
`20270105100000..20270105100149` and `20270105200000..20270105200149`):

- **Two-block status:** **`confirmed-helps`** (`2/2` blocks; Block 0 `Comp z = +0.82`, Block 1
  `Comp z = +1.44`, pooled `Comp z = +1.60`, `0` sign flips).

| Metric | `no-city-limit` (v1) | `no-city-limit-2` (v2) | Paired Δ (± SE) | z / detail |
| --- | ---: | ---: | ---: | --- |
| Win rate (per seat) | 5.3% | 10.3% | **+5.0 ± 1.3 pp** | `z = +3.97` (Block 0 `+4.3 pp` `z = +2.37`, Block 1 `+5.7 pp` `z = +3.26`; `+45/-15` discordant map wins, sign-test `p = 0.0001`) |
| Finish placement | 43.9% | 50.5% | **+6.6 ± 1.1 pp** | `z = +6.13` |
| Game Elo | 82 | 104 | **+22 ± 4** | `z = +5.51` |
| Turn margin | -89.3t | -79.1t | **+10.1 ± 2.5 t** | `z = +4.10` |
| Cities lost by turn 100 | 0.19 | 0.10 | **-0.10 ± 0.02** | `z = -4.33` |

### 2. Sequential Deity whole games (`rhai-5-live-whole`, `2 x 150` maps)

Two disjoint 150-map blocks (`300` paired maps = `600` games, seeds
`20270105500000..20270105500149` and `20270105600000..20270105600149`):

- **Two-block status:** **`confirmed-helps`** (`2/2` blocks; Block 0 `Comp z = +0.57`, Block 1
  `Comp z = +0.02`, pooled `Comp z = +0.43`, `0` sign flips).

| Metric | `no-city-limit` (v1) | `no-city-limit-2` (v2) | Paired Δ (± SE) | z / detail |
| --- | ---: | ---: | ---: | --- |
| Win rate | 1.0% | 1.3% | **+0.3 ± 0.7 pp** | `z = +0.45` (`+3/-2` discordant wins) |
| Cities lost by turn 100 | 1.32 | 1.17 | **-0.15 ± 0.08** | `z = -1.98` |
| Kill/death ratio | 1.24x | 1.36x | **+0.13 ± 0.05 x** | `z = +2.45` |
| Alive at turn 80 | 89.0% | 89.7% | **+0.7 ± 1.1 pp** | `z = +0.63` |

### 3. Deity Science with Emperor handicap bonus (`rhai-5-live-science`, `--seat-cheat-level 2`, `2 x 6` maps)

Two disjoint 6-map blocks at commit `f5736f500a80` (`12` paired maps = `24` games, seeds
`20270107600000..20270107600005` and `20270107700000..20270107700005`):

| Shape | Seat bonus | Paired maps (games) | Changed maps | Metric Δ | Verdict |
| --- | --- | ---: | ---: | ---: | --- |
| `rhai-5-live-science` | `--seat-cheat-level 2` (Emperor) | `2 x 6` (`24`) | **0/12 (0.0%)** | `+0.0 ± 0.0 pp` (`z = 0.00` on every metric) | `inert` |

Every whole-game shape where the chassis swap changes a game reads `confirmed-helps` (`2/2`).

## Deployment and live ledger scope

- **Sequential 6-player Deity ladder (`python3 tools/live_status.py`):** Live ladder seats
  (`Lv 8 Deity: 49/76 = 64%`) launch via `deploy/live-force-on.txt`, where both `no-city-limit`
  and `no-city-limit-2` remain off (since #9045). Zero live ladder games change from this
  chassis swap.
- **Deployment roster, `civvis.ai`, and Workshop companion:** Upgrading
  `DEPLOYMENT_CHASSIS_GENES`, `ForwardSettle`, `SITE_EXPERIMENT_GENES`, and `ROSTER_GENES` arms
  `no-city-limit-2` across every `ROSTER` deployment strategy (`JackOfAllTrades`, `SiegeTheDay`,
  `MoonshotFactory` / `MoonshotMaven`, `CultureShock`, `LeapOfFaith`, `SwingVote` /
  `DiploBackstab`, `RunUpTheScore` / `ScoreToSettle` / `ScoreSettler`, `ForwardSettle`, and
  `HammerTime`), `ffa`, `civvis.ai`'s house player, and Prince/King (`seat_cheat_level < 2`)
  Workshop companion seats (about 150 to 200 fair-play multi-seat games to observe the roughly
  5-percentage-point per-seat win lift). Emperor+ Workshop rival seats (`seat_cheat_level >= 2`)
  continue on version 1's wide expansion curve.

## Limitations

- The Steam Workshop mod subscription stays on its published archive until a coordinated
  Workshop release check (new-game setup, difficulty bonuses, computer turn, and published-build
  save reload per `docs/CIV6_WORKSHOP.md`) is run with the release owner.
- `DEPLOYMENT_GENOME` (`src/ai/advanced/genes.rs`) and `deploy/live-force-on.txt` remain
  unchanged, so sequential Deity ladder seats continue without either `no-city-limit` variant.
- Published `data/strategy_elo.json` ratings reflect games played before this swap until later
  self-play rating windows replace them.
