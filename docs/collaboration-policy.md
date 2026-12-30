# Collaboration policy

This is the contract the `collaboration-policy` CI check enforces on every pull
request. `tools/civvis_collab.py` is the only implementation; this document
explains it. If the two disagree, the code is right and this file is a bug.

## The short version

1. Start every task with the launcher. Do not hand-build a branch.
2. Change only the paths you claimed.
3. Before you mark a PR ready, merge current `origin/main` and tick every box.
4. You may edit the same file as another PR. You may not edit the same **lines**
   without saying so.

## Starting a task

```bash
python3 tools/civvis_collab.py start <task-slug> \
  --agent <agent-id> --path <path-or-glob>
```

This creates the worktree, the uniquely named branch, and the draft PR with a
correctly formatted ownership block. For a change to the root `README.md`,
add a line beginning `- Owner's README request:` to that block. Summarize the
specific edit the owner explicitly requested. The launcher leaves this to
the author. The check verifies that a request is recorded. The author is
responsible for confirming permission.

If another open PR already claims one of your paths, the launcher prints a note
and records that PR under `Coordinated with:` automatically. It does **not**
refuse to start. Shared files are normal in this repository.

## What the check actually enforces

| Rule | When it blocks | How to fix |
| --- | --- | --- |
| Branch name matches `agent/<machine>/<agent>/<task>-<stamp>-<nonce>` | always | start a new task with the launcher; never rename a branch |
| Ownership block fields are filled | always | the launcher fills them; do not delete lines from the PR body |
| Machine and agent IDs match the branch | always | do not edit those two lines |
| Every changed file is covered by `Claimed paths:` | always, and the push guard before it | revert the stray file, or `civvis_collab.py claim <path>` |
| The ownership block records the owner's README request | PRs that change the root `README.md` | record the specific request or drop the README edit |
| No `autosync:` commits | always | those commits are machine backups; never merge them into a task |
| Your edits do not collide with another open PR | **ready PRs only** | see below |
| Every validation checkbox is ticked | ready PRs only | run each check, then change `- [ ]` to `- [x]` |

Being behind `main` is **not** a policy failure. It is reported as a notice.
GitHub's branch protection runs with `strict = false` — a PR behind `main`
merges without updating first, and the push to `main` reruns the full gate on
the actual squash result. Do **not** chase the base: `ship` merges `main`
exactly once before going ready, and re-merging on every base move is the
churn that killed 58 of 133 cargo-test runs (44%) in a single day. Failing
the check as well only painted a red X on a PR whose author had done nothing
wrong and could not durably fix, because `main` moves again while CI runs.

Merging something that *was* behind `main` is still a hard error — the
post-merge auditor catches it. The rule is enforced where it can be satisfied,
not continuously against a moving target.

### A file you had not claimed

The pre-push guard asks the same question before anything leaves your machine,
and stops the push with the names. Revert what is not part of the task. Claim
the rest with one command, which edits the `Claimed paths:` line of this
branch's PR, then push again:

```bash
python3 tools/civvis_collab.py claim <path-or-glob> [<path-or-glob> ...]
```

If GitHub does not answer within 15 seconds, the push goes on and the check
decides.

### Recent work of another PR that you delete

A second required check, `overwrite-guard`, is red when a branch deletes 25 or
more lines that another PR merged in the last week, or 50 or more from several
PRs together, and the description does not name them. It is red on a draft
too, so the pre-push guard asks it before anything leaves your machine and
stops the push with each PR's number and title. If you did not mean to delete
those lines, put them back. If your work replaces them, say so with one
command, which adds a `Supersedes: #N` line above the checklist of this
branch's PR, then push again:

```bash
python3 tools/civvis_collab.py supersedes <number> [<number> ...]
```

## Overlap: files versus lines

Two PRs **share a file** whenever they both change it. That is expected and is
never an error. `web/index.html`, `src/game.rs`, and `src/ai.rs` are edited by
most tasks.

Two PRs **collide** when they rewrite the same lines, within three lines of
context — the amount Git needs to merge cleanly. Only a collision is a problem.

The check reports the difference explicitly:

- `::notice::PR #123 edits the same file(s) in different places, no action needed`
  Nothing to do. Git will merge both.
- `::notice::PR #123 edits the same lines of docs/GENE_RANKING_EVIDENCE.md, which ship rebuilds ...`
  Nothing to do. See "A document `ship` rebuilds" below.
- `::error::edits collide with PR #123 on the same lines of web/index.html`
  Real conflict. Resolve it.

While your PR is a **draft**, a collision is reported as a notice and does not
fail the run. It only blocks once you mark the PR ready.

A draft titled `Experiment` collides with nobody. It is made to measure
something and is closed, never merged (`docs/VERSION_CONTROL.md`, "An
experiment on a runner"), so no PR has to name it and it needs no note. Two of
them, open over 357 and 450 files, were named by at least 42 refused ships in
ten hours of 2026-12-26. Marked ready, or under another title, it is compared
like any other PR, and when it is the PR being checked it is compared with
every other one.

A document `ship` rebuilds collides with nobody either. The ranking and its
evidence table, and the evaluation manifest's outputs, are written by a tool
from sources in the tree (`REGENERATED_ON_MERGE` in `tools/civvis_collab.py`).
When two PRs change the same lines of one, `ship` runs the tool on the merged
sources for whichever merges second, so there is nothing to agree on and no
note to leave. Every PR that adds a rule adds a row to the same short table of
`docs/GENE_RANKING_EVIDENCE.md`; on 2026-12-26 one such ship was refused until
it had left a note on four PRs, each saying there was nothing to do by hand.
What those tools read (the ledger, the registry) and the list of armed rules
are compared as before, and a PR that collides there as well is refused for
that.

### Resolving a collision

Coordinate in the **older** PR — its author started first. Then either:

- change your approach so you no longer touch those lines, or
- add the other PR's number to the `Coordinated with:` line of your PR body,
  which records that both authors know and have agreed.

```
- Coordinated with: #123
```

`Coordinated with: none` is valid and is the normal state.

You do not need to list every PR that touches your files. You only need to list
the ones you genuinely collide with. That list stays short and does not go stale
when unrelated PRs open or merge.

If a file's diff cannot be read — binary content, or a diff GitHub truncated —
the check falls back to treating the whole file as a collision. That is
deliberate: the policy is strict exactly where it cannot see detail.

## Finishing

```bash
python3 tools/civvis_collab.py ship
```

Stay with it until it reports the squash merge. If it stops on a conflict, a
failed check, or a permission boundary, fix that specific blocker or report it.
Do not leave finished work sitting in a draft PR.

## Why it is built this way

An earlier version required each PR to name *every* other open PR that touched
any of its files. That list was a snapshot of a set that changed every time any
PR opened or merged, so a compliant PR became non-compliant without its author
doing anything, and older PRs were penalised hardest. With twelve open PRs on
one file it demanded 132 declarations that could never all be correct at once.

Line-level collision detection replaced it because it asks a question an author
can actually answer from their own diff, and the answer stays true until that
author changes something.
