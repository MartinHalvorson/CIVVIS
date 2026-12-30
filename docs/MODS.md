# Writing a mod

> **Looking for the Civilization VI Steam Workshop mod (`CIVVIS AI fix`)?** See [Battle CIVVIS AI in Civ 6](https://civvis.ai/battle-civvis-ai-in-civ-6/) or [CIV6_WORKSHOP.md](CIV6_WORKSHOP.md). This document is about JSON ruleset overlays for the standalone CIVVIS simulator.

A Civ VIS mod is a folder of JSON. There is no code, no build step, and no
plugin API: you write the same files the engine ships in `data/`, and the
engine merges yours onto them at load.

```bash
civvis simulate --mods path/to/my-mod
civvis play --mods path/to/my-mod,path/to/another
civvis validate --mods path/to/my-mod     # check it without playing
```

Mods apply in the order given, so a later mod wins where two disagree. Every
command takes `--mods`; the ruleset is installed once, before the first game
exists, and a save records which mods it was played under.

## The folder

```
my-mod/
  mod.json          # optional: {"name": ..., "description": ...}
  units.json        # any subset of the files in data/
  difficulties.json
```

Overlay files must be named exactly like the ones in `data/` — `units.json`,
`techs.json`, `civs.json`, `agendas.json`, `speeds.json`, `cheat_scale.json`
(the two steps of AI bonus past Deity, [CHEAT_SCALE.md](CHEAT_SCALE.md)),
`parameters.json` (constants of the game: the die of a blow, Amenity levels, how
long a treaty holds), `abilities.json` (what an ability is worth where its rule is
code, by the name of the game's modifier), and so on. A file with any other name is an error rather than a silent no-op, because a
misspelled `unit.json` that quietly does nothing is the worst possible
outcome.

## The three merge rules

Each ruleset file is an object keyed by entry id, and each key in your overlay
does one of three things.

**Add** — an id the base ruleset does not have is inserted whole:

```json
{
  "skirmisher": {
    "class": "military", "cost": 40, "moves": 3, "strength": 22,
    "promotion_class": "ranged", "tech": "archery"
  }
}
```

**Override** — an id it does have merges field by field, recursively, so you
only write what changes:

```json
{ "warrior": { "cost": 20, "moves": 3 } }
```

The Warrior keeps its Strength, its promotion class, its unlock and everything
else. This is the difference between a tweak and a rewrite, and it is why
overlays are merged rather than replaced.

**Remove** — an id mapped to `null` is deleted:

```json
{ "tlatoani": null }
```

The same rule applies one level down, so `{"Aztec": {"agenda": null}}` clears
one field rather than the whole civilization. That matters: removing an agenda
without also releasing the leader who held it leaves a dangling reference, and
the loader will tell you so.

## Validation is not optional

The merged ruleset runs through the same checker as `civvis validate` before it
is installed, and a mod with an error is refused:

```
$ civvis simulate --mods ./bad-mod
the modded ruleset does not validate:
error   units/warrior: tech names "phlogiston", which is not a known technology
```

That is deliberate. A dangling reference used to surface as a panic partway
into a game, or as a rule that silently never fired; now it surfaces as one
line naming the file and the entry. Warnings do not block anything — run
`civvis validate --mods ./my-mod` to read them.

## What you can change today

Everything the ruleset holds: terrain, features, resources, improvements,
units, districts, buildings, wonders, Great People, governors, projects, the
technology and civic trees and their effects, governments, policies,
promotions, beliefs, civilizations, leader agendas, difficulty levels, game
speeds, goody huts and eras.

What you cannot change is behaviour that has no data behind it. An effect key
on a building does something because the engine has a handler for that key, so
a mod can move existing effects around freely and cannot invent a new kind of
effect. Lifting that ceiling is what
[FIDELITY.md](FIDELITY.md)'s modifier interpreter is for; see
[UNCIV_LESSONS.md](UNCIV_LESSONS.md) for why we think it is the right shape.

## Example

`mods/swift-legions/` in this repository is a complete mod — `mod.json` plus
its `units.json` and `speeds.json` overlays — and the tests in `crates/civvis-rules/src/mods.rs`
are the specification for everything above.

`mods/better-balanced-game/` is the largest one: the numbers of the rules mod
the Civilization Players League plays on, its policy cards and what many abilities are worth, written by
`tools/civ6_bbg_overlay.py` and not by hand. It runs the mod's own SQL on a copy
of the game's database and writes what changed. The engine embeds the same
folder as a lobby setting, `--ruleset bbg`. See
[COMPETITIVE.md](COMPETITIVE.md#better-balanced-game).

`mods/rise-and-fall/` and `mods/standard-rules/` turn Gathering Storm's rules
back into those of Civilization VI's two older rule sets.
`tools/civ6_older_rules_overlay.py` writes them from an installed game, and
`--check` compares them with it. The Steam mod's opponents need them in a game
started under either set. A rule the older game did not have is `null`, so
nothing plans with it: without a resolution to vote on the World Congress never
meets, and nobody wins by its votes. What the engine does without a table of its
own is a switch in `parameters.json`: `loyalty`, `emergencies` and
`strategic_resources_are_sources`.

`mods/modified-future-era/` is another mod the engine also ships as a lobby
setting. Its two overlay files put ore on the Moon and add the
mass driver that throws it down, and the same folder is both what
`--mods mods/modified-future-era` loads off disk and what the Future Era
setting embeds. It is what a mod looks like when the effect keys it needs — a
lunar deposit, a driver — had to be built into the engine first, which is the
ceiling described above seen from the other side. See
[MODIFIED_FUTURE_ERA.md](MODIFIED_FUTURE_ERA.md).
