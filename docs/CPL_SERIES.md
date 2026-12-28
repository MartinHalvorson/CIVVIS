# A private Premier round against RHAI

Use a series when several hosts can run the [same private match](CPL_MATCHES.md).
Pick the number of starts, participating hosts, gold policy and prior round
history before seeing a map. A fixture is an entire matched pair on one
machine. Each machine needs its own installed Civ VI, RHAI, the verified
league stack, the same source revision and a free disposable lab home.

The plan pins a digest of the host scripts and observer. Each machine
checks that digest locally before play. Each new game records it again
in the staged inputs and in the first-turn game log. A script change
during play or a missing or different digest blocks verification. Keep
the runner checkout fixed through the round. These checks detect drift,
without authenticating a machine or its operator.

The [Mac rendering exception](CPL_ART.md) varies with the actual draft.
The verifier checks the required registration count on both sides of
each pair before grouping different drafts in a round. Older plans
without a runner profile retain their historical checks. They cannot
supply the missing readbacks for a new plan.

## Record the draw

On the coordinating machine, with a fresh directory outside the repository,
run the following once.

```sh
folder="$HOME/civvis-civ6-lab/rounds/PracticeA"
python3 tools/civ6_cpl_series.py plan "$folder" --name PracticeA --pairs 4 --shares 2
```

Record the printed fingerprint apart from the plan. Distribute that value and
the plan directory privately to the other hosts. The plan includes the drafts,
turn-one seeds, expected settings, controller build, RHAI release, local
observer scripts and four pinned league mods. It contains no game saves.
Use `--history prior-rounds.json` for the next round's [automatic exclusions](CPL_DRAFT.md).

The default policy allows solvent recurring gold deals and audits them.
`--immediate-gold` is a stricter private variant. Choose it at planning time
to allow only immediate payments in both games. Keep the two policies in
separate series.

Ordinary rounds allow Amani in city-states and audit her returns.
For a separate [domestic Amani experiment](CPL_GOVERNOR_POLICY.md),
add `--domestic-amani` to the plan command. The restriction applies to
both teams throughout the round. It changes the plan and settings
fingerprints while preserving the draw and seeds. Each review names
both policies. Keep the restricted results out of ordinary Premier
comparisons.

## Play a fixture

Read the assigned share and index in `series.json`. With two shares, one host
takes 1 and 3, the other takes 2 and 4. Set `expected` to the original
fingerprint. Replace the example home number with a free lab home.

```sh
python3 tools/civ6_cpl_series.py play "$folder" --expect "$expected" --index 1 --home 733
```

The command checks the draft, controller and local files and invokes the normal
private runner once with `--pair`. It retains the host's CPU and game locks.
The host plays both games on bonus-free Prince with the shared RHAI rules.
In the first game, CIVVIS also controls seats 1, 2, 4 and 7, numbered from
zero. In the second game, RHAI plays every seat. This measures the effect
of adding the controller to a fixed team. The game still schedules AI seats
itself. A simultaneous lobby setting alone cannot prove overlapping play.

Keep a failed start or a conduct hold with its assigned index. A host with an
existing fixture directory will refuse to run it again. Keep any separately
authorized technical remap with its own identity and the original evidence.

## Reconcile the private archives

Use each host's complete `out/cpl` directory as a separate root. Work on
private copies, preserving subdirectories and permissions. Keep maps,
turn saves and game logs off the repository.

```sh
python3 tools/civ6_cpl_series.py review "$folder" --expect "$expected" \
  --root "$first_archive" --root "$second_archive"
```

The report includes every index. A missing game, duplicate submission,
different controller, changed observation or damaged turn archive cannot
pass. The verifier replays lobby and handover checks, reconstructs the BBM
grid, checks the recorded outcome, verifies turn saves and reruns
[conduct review](CPL_CONDUCT.md). Flagged pairs have no reportable outcome.
A series with mixed host conditions or missing evidence returns a nonzero
status. A completed series verifies the recorded checks only. It cannot
certify compliance with rules that require a referee or prove a win-rate
improvement. These are private trials. Scripts are prohibited in competition.

A win can cause the game to write a save at the following turn boundary.
The reviewer accepts at most one such save with an unbroken sequence and
checks its hash too. The victory log determines the result and turn count.
A gap, duplicate, later save or mismatch with the final observed turn stops
verification.
