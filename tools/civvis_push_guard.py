#!/usr/bin/env python3
"""Fail-closed pre-push policy for CIVVIS development clones.

Three rules, checked on every update git is about to send:

* where it may go: never ``main``, the run ledger only forward, and a branch
  only as a fast-forward of ``agent/<machine>/<agent>/<task>-<UTC>-<nonce>``
  (``validate_push_update``);
* who it credits, on EVERY ref, branches, tags and the ``refs/civvis/`` rescue
  namespace alike (``identity_errors``);
* whether its pull request claims the files it changes, and names the recent
  work of others it deletes (``unclaimed_error``).
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from typing import Callable, Iterable, List, Mapping, Optional, Sequence, Set, Tuple


PUSH_GUARD_MARKER = "CIVVIS managed pre-push guard v1"
BRANCH_RE = re.compile(
    r"^agent/(?P<machine>[a-z0-9][a-z0-9-]{0,31})/"
    r"(?P<agent>[a-z0-9][a-z0-9-]{0,31})/"
    r"(?P<task>[a-z0-9][a-z0-9-]{0,47})-"
    r"(?P<stamp>\d{8}T\d{6}Z)-(?P<nonce>[a-f0-9]{4,12})$"
)
MAIN_REF = "refs/heads/main"
#: The one non-task branch a clone may push: the append-only run ledger that
#: `civ6_ladder.py publish-run` writes from a finishing live game. It is
#: allowed exactly as far as its contract — created once, then fast-forwarded,
#: never deleted and never rewritten — so the guard that keeps a task branch
#: honest keeps the ledger append-only too.
LEDGER_REF = "refs/heads/ledger"
HEAD_PREFIX = "refs/heads/"


def is_zero_sha(value: str) -> bool:
    return bool(value) and not value.strip("0")


#: What a push is told when it would put a person's name in a new branch's name.
NAMED_BRANCH = (
    "a branch name is public and permanent, and this new one spells a name that "
    "tools/test_no_personal_information.py refuses; start the task with "
    "`python3 tools/civvis_collab.py start` from a current checkout (it writes "
    "neutral IDs), or rename the branch with `git branch -m <new-name>`"
)


def names_somebody(text: str) -> bool:
    """Does the check on tracked files refuse `text`?

    This hook is a copy in `.git/hooks`, so it reads the rules from the
    worktree the push comes from (`tools/test_no_personal_information.py`).
    A worktree cut before the rules existed has none, and then nothing is
    refused here: the hook must never stop a push because it could not look.
    """
    try:
        top = subprocess.run(["git", "rev-parse", "--show-toplevel"],
                             capture_output=True, text=True).stdout.strip()
        tools = os.path.join(top, "tools")
        if not top or not os.path.isfile(os.path.join(tools, "test_no_personal_information.py")):
            return False
        if tools not in sys.path:
            sys.path.insert(0, tools)
        import test_no_personal_information as rules

        return any(True for _ in rules.findings(text.encode("utf-8")))
    except Exception:  # noqa: BLE001 - see the docstring
        return False


# The two sessions in #11665 opened 258 experimental drafts. Hold new
# experiments only while the session still has drafts from that batch.
# Bound both ends so that later work can never renew the pause.
EXPERIMENT_BATCHES = {
    ("mbp-m4-max-128-1", "antigravity-mastery"): (10798, 11387),
    ("mbp-m4-max-128-1", "antigravity-dominate"): (10768, 11604),
}
REGISTRY = "src/ai/advanced/genes.rs"


def experiment_pause(machine: str, agent: str, pulls: Iterable[dict]) -> Optional[str]:
    """Point a paused session back to its existing experiments."""
    bounds = EXPERIMENT_BATCHES.get((machine, agent))
    if not bounds:
        return None
    prefix = f"agent/{machine}/{agent}/"
    pending = sorted(p["number"] for p in pulls
                     if p.get("isDraft") and not p.get("isCrossRepository")
                     and p["headRefName"].startswith(prefix)
                     and bounds[0] <= p["number"] <= bounds[1])
    if not pending:
        return None
    examples = ", ".join(f"#{n}" for n in pending[:3])
    return (f"New experiments for {agent} are paused. Drafts awaiting review: "
            f"{len(pending)}, starting with {examples}. Validate the existing "
            "branches with matched games, commit evidence and run "
            "'python3 tools/gene_fires.py --max 0'. See #11665.")


def new_experiment_error(branch: str, tip: str) -> Optional[str]:
    """Also cover manual first pushes of a completed experiment."""
    match = BRANCH_RE.fullmatch(branch)
    if not match or match.group("machine", "agent") not in EXPERIMENT_BATCHES:
        return None
    machine, agent = match.group("machine", "agent")

    def output(*args: str) -> str:
        return subprocess.run(args, capture_output=True, text=True, check=True, timeout=30).stdout

    def opt_ins(revision: str) -> Set[str]:
        registry = output("git", "show", f"{revision}:{REGISTRY}")
        return set(re.findall(r'\bGene\s*\{\s*tag:\s*"([^"]+)"[^}]*\bkind:\s*Kind::OptIn\b', registry))

    try:
        base = output("git", "merge-base", "origin/main", tip).strip()
        added = opt_ins(tip) - opt_ins(base)
        if not added:
            return None
        rows = output("gh", "pr", "list", "--state", "open", "--limit", "1000",
                      "--search", f"is:draft head:agent/{machine}/{agent}/",
                      "--json", "number,headRefName,headRefOid,isDraft,isCrossRepository")
        pulls = json.loads(rows)
        pause = experiment_pause(machine, agent, pulls)
        # Hosted games build one evaluation branch combining several open
        # drafts. Allow a batch only if the rules are already on those branches.
        if pause and "eval" in match.group("task").split("-"):
            heads = [p["headRefOid"] for p in pulls if not p["isCrossRepository"]
                     and p["headRefName"].startswith(f"agent/{machine}/{agent}/")]
            patterns = [arg for tag in sorted(added) for arg in ("-e", f'tag: "{tag}"')]
            found = subprocess.run(
                ("git", "grep", "--threads=1", "-h", "-F", *patterns, *heads, "--", REGISTRY),
                capture_output=True, text=True, timeout=30)
            if found.returncode == 0 and added <= set(re.findall(r'tag: "([^"]+)"', found.stdout)):
                return None
        return pause
    except (OSError, subprocess.SubprocessError, ValueError, TypeError, KeyError):
        return f"Cannot verify the experiment pause for {agent}. Refresh origin/main and check GitHub access."


def validate_push_update(
    local_ref: str,
    local_sha: str,
    remote_ref: str,
    remote_sha: str,
    is_ancestor: Callable[[str, str], bool],
) -> Optional[str]:
    """Return a policy violation for one pre-push update, if any."""
    if remote_ref == MAIN_REF:
        return "direct pushes and deletions of main are forbidden; merge a green PR"
    if not remote_ref.startswith(HEAD_PREFIX):
        return None
    if remote_ref == LEDGER_REF:
        if is_zero_sha(local_sha):
            return "the run ledger is append-only; deleting it is forbidden"
        if is_zero_sha(remote_sha) or is_ancestor(remote_sha, local_sha):
            return None
        return "the run ledger is append-only; rewriting it is forbidden"

    # Permit cleanup of legacy task branches. Main deletion was rejected above.
    if is_zero_sha(local_sha):
        return None

    branch = remote_ref.removeprefix(HEAD_PREFIX)
    if not BRANCH_RE.fullmatch(branch):
        return (
            "development branch must match "
            "agent/<machine>/<agent>/<task>-<YYYYMMDDTHHMMSSZ>-<nonce>"
        )

    if is_zero_sha(remote_sha):
        # Only a NEW name is refused. A branch that is already on the remote
        # under such a name has an open pull request to finish.
        return NAMED_BRANCH if names_somebody(branch) else new_experiment_error(branch, local_sha)
    if not is_ancestor(remote_sha, local_sha):
        return "non-fast-forward task-branch pushes are forbidden; never force-push"
    return None


def git_is_ancestor(older: str, newer: str) -> bool:
    result = subprocess.run(
        ("git", "merge-base", "--is-ancestor", older, newer),
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        check=False,
    )
    return result.returncode == 0


# ── who a pushed commit credits ──────────────────────────────────────────────
#
# GitHub credits a commit to whoever owns each address on it: the author, the
# committer and every `Co-authored-by:` trailer. `collaboration-policy` checks
# that on pull requests (`tools/commit_identity.py`), but a pull request is not
# the only way onto GitHub. On 2026-11-05 a combo worktree committed as
# `combo <x@x>`, `civvis_worktree_audit.py --rescue` pushed its HEAD to
# `refs/civvis/wip/` as-is, and no pull request ever saw it; `x@x` belongs to
# an unrelated GitHub account, which GitHub then showed as those commits'
# author (found and re-credited to martbot-1 on 2026-12-03). Every route onto
# GitHub passes through a push, so the identity check sits here, before
# anything leaves the machine.
#
# This hook runs as a COPY in the clone's hooks directory and cannot import
# `commit_identity`; `test_civvis_push_guard.py` keeps these two equal to its.

#: Addresses GitHub resolves to martbot-1 or claude wherever they appear
#: (`commit_identity.ACCOUNT_NOREPLY`).
ACCOUNT_NOREPLY = frozenset({
    "285244636+martbot-1@users.noreply.github.com",
    "noreply@anthropic.com",
})
#: The repository owner's account, by GitHub's number for it and not by its
#: name, which is a person's (`commit_identity.ALLOWED_ACCOUNT_IDS`); and the
#: shape of the noreply address that number leads.
ALLOWED_ACCOUNT_IDS = (12651154,)
ID_NOREPLY_RE = re.compile(r"^(?P<id>[0-9]+)\+[a-z0-9-]+@users\.noreply\.github\.com$")
TRAILER_RE = re.compile(
    r"^[ \t]*co-authored-by:[ \t]*(?P<name>[^<\n]*?)[ \t]*<(?P<email>[^<>\n]*)>[ \t]*$",
    re.IGNORECASE | re.MULTILINE,
)
#: A personal mailbox. A commit's addresses are public for good once it is on
#: GitHub, and 6,800 commits on main carry one (found 2026-12-11; the operator:
#: "absolutely no personal information in all of civvis"). Every account has a
#: noreply address that credits it just the same, so a clone still committing
#: as a mailbox is told how to stop (`personal_mailbox_notes`).
PERSONAL_MAILBOX_RE = re.compile(
    r"@(?:gmail|googlemail|icloud|yahoo|outlook|hotmail|live|proton|protonmail)\.(?:com|me)$",
    re.IGNORECASE,
)
PERSONAL_MAILBOX_FIX = (
    "note: a commit's name and addresses are public for good once pushed, and this "
    "clone commits under one that names somebody (a personal mailbox, or an account "
    "named after a person, whose noreply address spells the name too). Commit as the "
    "fleet account instead: `python3 tools/civvis_collab.py start` does this for a "
    "clone that needs it, and by hand it is `git config user.name` and `git config "
    "user.email` set to FLEET_IDENTITY in tools/commit_identity.py; then "
    "re-author what is not pushed yet: `git commit --amend --no-edit "
    "--reset-author` for the last commit, `git rebase -r --exec 'git commit "
    "--amend --no-edit --reset-author' <base>` for several."
)
#: GitHub's own committer for web merges and edits. Never an author.
WEB_FLOW_EMAIL = "noreply@github.com"
#: An address this machine vouches for beyond its own `user.email`, such as an
#: owner's personal address on a cherry-picked commit:
#: `git config --global --add civvis.allowedEmail ADDRESS`. Personal addresses
#: are deliberately not written into this public file.
ALLOWED_EMAIL_KEY = "civvis.allowedEmail"
#: When `collaboration-policy` began refusing every identity outside the fleet
#: (#5919, then main rewritten without `d@d`). Every commit main has gained
#: since passed that check against GitHub's own resolution, so an address on
#: one is a proven fleet address, each owner's personal address included. That
#: matters in a shallow clone: git there cannot prove that an older main
#: commit a branch carries is on GitHub, and on 2026-12-03 nine of this Air's
#: worktrees would otherwise have been refused for martbot-1's own squash
#: merges. Committer dates, so main's commits rebuilt by the rewrite (which
#: kept their 11-24..26 dates) stay outside.
POLICY_SINCE = "2026-11-27T00:15:00Z"
#: The ref whose post-policy commits vouch for their addresses.
MAIN_TRACKING_REF = "refs/remotes/origin/main"
#: How `git -c key=value push` hands its overrides to this hook. They are
#: dropped before reading the configured identity, so a placeholder address
#: handed to the push through `git -c` cannot vouch for itself.
COMMAND_LINE_CONFIG = ("GIT_CONFIG_PARAMETERS", "GIT_CONFIG_COUNT")
COMMAND_LINE_CONFIG_PREFIXES = ("GIT_CONFIG_KEY_", "GIT_CONFIG_VALUE_")

IDENTITY_FIX = (
    "GitHub credits every author, committer and Co-authored-by address to "
    "whoever owns it, on any ref, and #5753 made a stranger a public CIVVIS "
    "contributor that way: only martbot-1, the repository owner and claude may "
    "appear. Never commit under a made-up identity (`-c user.email=...`, "
    "`GIT_AUTHOR_EMAIL=...`); a tool that needs a fallback uses "
    "`commit_identity.FLEET_IDENTITY`. These commits are not on GitHub yet, so "
    "re-author them before pushing: `git commit --amend --no-edit "
    "--reset-author` for the last one, `git rebase -r --exec 'git commit "
    "--amend --no-edit --reset-author' <base>` for several (<base> = the "
    "branch's pushed tip, or origin/main for a new branch), and delete any "
    "Co-authored-by line for someone else. If an address really is yours, "
    "vouch for it on this machine: `git config --global --add "
    "civvis.allowedEmail <address>`."
)

#: One pushed commit: (sha, author name, author email, committer name,
#: committer email, message).
Commit = Tuple[str, str, str, str, str, str]


def config_environment(environ: Mapping[str, str]) -> dict:
    """`environ` without the overrides a `git -c ...` push passes down."""
    return {
        key: value
        for key, value in environ.items()
        if key not in COMMAND_LINE_CONFIG
        and not key.startswith(COMMAND_LINE_CONFIG_PREFIXES)
    }


def configured_addresses(environ: Optional[Mapping[str, str]] = None) -> Set[str]:
    """This clone's own `user.email` and every `civvis.allowedEmail`."""
    env = config_environment(os.environ if environ is None else environ)
    found: Set[str] = set()
    for key in ("user.email", ALLOWED_EMAIL_KEY):
        result = subprocess.run(
            ("git", "config", "--get-all", key),
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        found.update(
            line.strip().lower() for line in result.stdout.splitlines() if line.strip()
        )
    return found


def main_credited_addresses() -> Set[str]:
    """Author and co-author addresses on main's commits since `POLICY_SINCE`.

    Not committers: main's committer is GitHub's own, which may commit but
    never author. Empty when this clone has no `origin/main`.
    """
    field, record = "\x1f", "\x1e"
    result = subprocess.run(
        ("git", "log", "--no-show-signature", f"--since={POLICY_SINCE}",
         f"--format=%ae{field}%B{record}", MAIN_TRACKING_REF, "--"),
        capture_output=True,
        text=True,
        check=False,
    )
    found: Set[str] = set()
    if result.returncode != 0:
        return found
    for chunk in result.stdout.split(record):
        author, _, message = chunk.lstrip("\n").partition(field)
        if author.strip():
            found.add(author.strip().lower())
        found.update(m.group("email").strip().lower() for m in TRAILER_RE.finditer(message))
    return found


def identity_errors(commits: Iterable[Commit], allowed: Iterable[str]) -> List[str]:
    """Why GitHub could credit someone outside the fleet for these commits."""
    allowed_set = {address.lower() for address in allowed}

    def known(email: str, also: Iterable[str] = ()) -> bool:
        address = email.lower()
        if address in allowed_set or address in also:
            return True
        numbered = ID_NOREPLY_RE.match(address)
        return bool(numbered) and int(numbered.group("id")) in ALLOWED_ACCOUNT_IDS

    errors: List[str] = []
    for sha, author, author_email, committer, committer_email, message in commits:
        subject = message.strip().split("\n", 1)[0][:60]
        where = f"commit {sha[:9]} ({subject!r})"
        if not known(author_email):
            errors.append(f"{where} is authored by '{author} <{author_email}>'")
        if not known(committer_email, (WEB_FLOW_EMAIL,)):
            errors.append(f"{where} is committed by '{committer} <{committer_email}>'")
        for match in TRAILER_RE.finditer(message):
            email = match.group("email").strip()
            if not known(email):
                name = match.group("name").strip()
                errors.append(f"{where} has 'Co-authored-by: {name} <{email}>'")
    return errors


def personal_mailbox_notes(commits: Iterable[Commit], mine: Iterable[str]) -> List[str]:
    """Commits this clone made under its own configured address, where that
    address is a personal mailbox or spells a name the check refuses (an
    account named after a person has a noreply address that does).

    A note, not a refusal. Only this clone's own address is looked for, because
    a shallow clone can list main's older commits as unpushed, thousands of
    which carry a mailbox, and refusing those would stop every push from it.
    """
    mailboxes = {address.lower() for address in mine
                 if PERSONAL_MAILBOX_RE.search(address) or names_somebody(address)}
    if not mailboxes:
        return []
    return [
        f"commit {sha[:9]} ({message.strip().split(chr(10), 1)[0][:60]!r})"
        for sha, _, author_email, _, committer_email, message in commits
        if author_email.lower() in mailboxes or committer_email.lower() in mailboxes
    ]


#: Who knows what the gate will refuse, and what to ask it: the layout of the
#: Rust being pushed, and a new rule without the record that it ever fires.
ADVISERS = (("rust_quality", "layout_advice"), ("gene_fires", "record_advice"))


def unclaimed_error(remote_ref: str, local_sha: str) -> str:
    """What `collaboration-policy` will refuse of this push over the paths its
    pull request claims (`civvis_collab.claim_refusal`), or `overwrite-guard`
    over recent work it deletes without a word (`overwrite_refusal`); empty
    when nothing, or when it cannot be told.

    A refusal, unlike the notes below: those checks block a draft over this as
    well, so there is no push they would let through.
    """
    branch = remote_ref.removeprefix(HEAD_PREFIX)
    if not remote_ref.startswith(HEAD_PREFIX) or not BRANCH_RE.fullmatch(branch):
        return ""
    return (gate_note("civvis_collab", "claim_refusal", branch, local_sha)
            or gate_note("civvis_collab", "overwrite_refusal", branch, local_sha))


def gate_note(tool: str, question: str, *about: str) -> str:
    """What the gate will refuse in this push, as `tools/<tool>.py` tells it.

    For `ADVISERS` a note, not a refusal: work that is not finished may go to
    its draft. It is asked of the tool in the worktree the push comes from,
    like the names above, and says nothing where it cannot look.
    """
    try:
        import importlib.util
        from pathlib import Path

        top = subprocess.run(("git", "rev-parse", "--show-toplevel"),
                             capture_output=True, text=True, check=True).stdout.strip()
        spec = importlib.util.spec_from_file_location(
            f"civvis_{tool}", Path(top) / "tools" / f"{tool}.py")
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        return getattr(module, question)(Path(top), *about)
    except (Exception, SystemExit):  # noqa: BLE001 - a hook must not stop a push over a note
        return ""


def commit_exists(sha: str) -> bool:
    result = subprocess.run(
        ("git", "cat-file", "-e", f"{sha}^{{commit}}"),
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        check=False,
    )
    return result.returncode == 0


def pushed_commits(local_sha: str, remote_sha: str) -> Optional[List[Commit]]:
    """The commits this update would give GitHub that it may not have yet.

    Everything reachable from `local_sha` except what a remote-tracking ref or
    the ref's own current remote tip already holds: a new branch has no remote
    tip, and its base on main is on GitHub already. Mirrors under this clone's
    `refs/civvis/` are deliberately NOT excluded. They only record what a
    rescue pushed, and commits a rescue pushed before this check existed are
    exactly the ones that must not go out again. None when git cannot list
    them; the caller refuses rather than guess.
    """
    field, record = "\x1f", "\x1e"
    args = [
        "git", "log", "--no-show-signature",
        f"--format=%H{field}%an{field}%ae{field}%cn{field}%ce{field}%B{record}",
        local_sha, "--not", "--remotes",
    ]
    if not is_zero_sha(remote_sha) and commit_exists(remote_sha):
        args.append(remote_sha)
    result = subprocess.run(args, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        return None
    commits: List[Commit] = []
    for chunk in result.stdout.split(record):
        parts = chunk.lstrip("\n").split(field, 5)
        if len(parts) == 6:
            commits.append(tuple(parts))  # type: ignore[arg-type]
    return commits


def main(argv: Optional[Sequence[str]] = None) -> int:
    del argv  # Git supplies remote name/URL as hook arguments; stdin owns updates.
    violations = []
    identity_violations = []
    mailbox_commits: List[str] = []
    allowed: Optional[Set[str]] = None
    seen: Set[str] = set()
    for line_number, raw in enumerate(sys.stdin, start=1):
        fields = raw.split()
        if len(fields) != 4:
            violations.append(f"malformed pre-push update on stdin line {line_number}")
            continue
        local_ref, local_sha, remote_ref, remote_sha = fields
        violation = validate_push_update(
            local_ref,
            local_sha,
            remote_ref,
            remote_sha,
            git_is_ancestor,
        )
        if not violation and not is_zero_sha(local_sha):
            violation = unclaimed_error(remote_ref, local_sha)
        if violation:
            violations.append(f"{remote_ref}: {violation}")
        if is_zero_sha(local_sha):
            continue  # a deletion sends no commits
        commits = pushed_commits(local_sha, remote_sha)
        if commits is None:
            identity_violations.append(
                f"{remote_ref}: could not list the commits this push sends, so "
                "could not check who they credit"
            )
            continue
        fresh = [commit for commit in commits if commit[0] not in seen]
        seen.update(commit[0] for commit in fresh)
        if allowed is None:
            allowed = (set(ACCOUNT_NOREPLY) | configured_addresses()
                       | main_credited_addresses())
        identity_violations.extend(
            f"{remote_ref}: {error}" for error in identity_errors(fresh, allowed)
        )
        mailbox_commits.extend(personal_mailbox_notes(fresh, configured_addresses()))

    if mailbox_commits:
        print(PERSONAL_MAILBOX_FIX, file=sys.stderr)
        print(f"({len(mailbox_commits)} commit(s) in this push, the first: {mailbox_commits[0]})",
              file=sys.stderr)
    for violation in violations + identity_violations:
        print(f"CIVVIS PUSH REJECTED: {violation}", file=sys.stderr)
    if identity_violations:
        print(IDENTITY_FIX, file=sys.stderr)
    if violations:
        print("Use tools/civvis_collab.py start for a claimed task branch.", file=sys.stderr)
    if violations or identity_violations:
        print("Do not bypass this guard with --no-verify.", file=sys.stderr)
        return 1
    for tool, question in ADVISERS if seen else ():
        if note := gate_note(tool, question):
            print(f"NOTE, the push goes on: {note}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
