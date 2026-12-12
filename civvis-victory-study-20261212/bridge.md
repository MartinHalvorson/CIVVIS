## November reproduction

`replica/` contains the rosters from the November Science study. The
reported treatments of `before`, `after` and `add18` match across all
four configurations. Build each on a **fresh** disposable source tree.
Use the Cargo command above with the indicated profile and keep a copy
of its `science_race` executable for each case.

| Version | Source | Apply in order | Profile |
|---|---|---|---|
| `old` | `97a6dbd1acca1cc2eddc0295038c5f2c6dac1d64` | none | ci |
| `saved` | `342f7659d8` | observer, six, cross | ci |
| `pinned` | `342f7659d8` | observer, six | ci |
| `modern` | `342f7659d8` | observer | release |

Use `NAME-probe.diff` for each patch. The original executable prints
a count and hash. A separate manifest build printed the names with
`arm.treatments()`. To probe the booleans on that revision use
`arm.as_json()` in place of `arm.manifest()` in the generator.
The two diagnostic runners were linked directly against the December
CI profile library. `six` reapplies six field values after seat setup.
`cross` reads a saved world and has no effect on the setters or probe.
Both replays explicitly pass `--field oldguard`, `--rival-space-floor 62`
and `--rival-victory-pace 175`. The November executable otherwise
defaults to a different field.

```sh
python3 -B "$E/replay_games.py" replication science before --version old --race "$oldrace"
python3 -B "$E/replay_games.py" replication2 science after --version modern --race "$race"
python3 -B "$E/replay_games.py" replication science add18 --version pinned --race "$pinned"
```

### Recreate the starts

On **both** revisions, run `python3 "$E/terrain.py" src/bin/science_race.rs`
into a temporary file, then replace `src/bin/science_race.rs` with that
file in the disposable tree and build again. This uses the original
argument parser and world generator but stops before playing. Denote
the two executables by `$oldstart` and `$newstart`. Save into empty
directories. All paths below are absolute.

```sh
seeds=$(python3 -c 'print(",".join(str(s)for first,n in [(61129001,20),(121280000,48)] for s in range(first,first+n)))')
mkdir "$tmp/nov" "$tmp/dec" "$tmp/restored"
starts() {
  "$1" --victory science --field oldguard --rival-space-floor 62 \
    --rival-victory-pace 175 --seeds "$seeds"
}
TRIAL_WRITE_START="$tmp/nov" starts "$oldstart" > "$tmp/nov.jsonl"
TRIAL_WRITE_START="$tmp/dec" starts "$newstart" > "$tmp/dec.jsonl"
TRIAL_READ_START="$tmp/nov" TRIAL_WRITE_START="$tmp/restored" \
  starts "$newstart" > "$tmp/restored.jsonl"
cmp "$tmp/nov.jsonl" "$tmp/restored.jsonl"
python3 "$E/terrain.py" --check "$tmp/nov.jsonl" "$tmp/dec.jsonl" > "$tmp/terrain.csv"
python3 "$E/terrain.py" --saves "$tmp/nov" "$tmp/dec" "$tmp/restored" > "$tmp/saves.csv"
cmp "$E/terrain.csv" "$tmp/terrain.csv"
cmp "$E/saves.csv" "$tmp/saves.csv"
TRIAL_READ_START="$tmp/nov" python3 -B "$E/replay_games.py" replication science before \
  --version saved --race "$saved"
```

The saved comparison preserves the serialized state, including the
random stream and future tree. Each version supplies its own rules. For
the load check on seed 61129001, the diagnostic runners received
`--label untouched`, with the ordinary `before` and `after` inputs and
the December world. This skips the six setters. Compare full trajectory
hashes with `modern`, as in `replica/untouched.json`.

`replica.py` compares policies **within** each setup and differences
of those contrasts across setups. Compare `old` to `saved` for the
remaining change in game code, `saved` to `pinned` for a change in the
initial world and random stream, then `pinned` to `modern` for the six
settings. This decomposition follows one path. The size of each step
can depend on the other settings. On the December worlds, `without18`
and `deployed` test the same 18 additions on the deployed background.

### Short host list and enabled victories

`host_settings.py` uses the same 48 discovery maps for all settings.
The `allOpen` and `religiousOpen` directories are independent of the
selection step. They switch the enabled victories, with no change to
the rival policy. Reproduce them with the starting release, for example
`python3 -B "$E/replay_games.py" allOpen culture cohortRecover --race "$race"`.
The comparison of settings asserts identical arms and civilization
draws before comparing results. The comparison of lists holds the
victory settings fixed.

