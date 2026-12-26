#!/usr/bin/env python3
"""Census the shipped Civilization VI ``Modifiers`` tables.

Nearly all Civ VI *content* is data, not code. A leader ability, a belief, a
policy card and a governor promotion are all the same thing: rows in
``Modifiers`` naming a ``ModifierType``, which ``DynamicModifiers`` resolves to
an ``EffectType`` (what happens) and a ``CollectionType`` (who it happens to),
plus ``ModifierArguments`` and an optional ``RequirementSet``.

CIVVIS hardcodes those effects one at a time in Rust. That is a defensible
choice, but it leaves one question unanswered: *how much is left?* This tool
answers it by frequency. It ranks every *active* ``EffectType`` by how many
modifier rows reference it, cross-references ``tools/modifier_coverage.json``
for what CIVVIS does with it, and reports the unmodelled rows as a single
number that should only ever go down.

Usage::

    python tools/civ6_modifiers.py                    # markdown report
    python tools/civ6_modifiers.py --json out.json    # machine-readable
    python tools/civ6_modifiers.py --max-unmodelled N # CI ratchet
    python tools/civ6_modifiers.py --effect ADJUST_PLOT_YIELD   # drill in

It reads the game files and never writes them. Only the report is an artifact,
so the audit is reproducible without redistributing Firaxis data.
"""

from __future__ import annotations

import argparse
import collections
import json
import re
import sys
import unicodedata
import xml.etree.ElementTree as ET
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from civ6_fidelity import (  # noqa: E402
    CROSS_EXPANSION,
    FEATURE_ALIASES,
    LOAD_ORDER,
    PACK_EXCLUDE,
    REMOVE_DATA,
    REPO,
    find_cache_database,
    find_install,
    slug,
    truthy,
    written,
)

# Every gameplay file can carry modifiers, so unlike the rules-data audit there
# is no useful filename filter; a full parse of the three load-order
# directories is a couple of seconds.
MODIFIER_TABLES = {"Modifiers", "DynamicModifiers", "ModifierArguments"}

COVERAGE = Path(__file__).resolve().parent / "modifier_coverage.json"

# What a coverage entry can claim. Anything absent from the coverage file
# counts as unmodelled, so new game content shows up rather than hiding.
STATUSES = ("implemented", "partial", "unmodelled", "out-of-scope")


def fields(node) -> dict:
    """Columns of a row-ish node, in both spellings the XML uses."""
    out = dict(node.attrib)
    for child in node:
        out[child.tag] = (child.text or "").strip()
    return out


class Modifiers:
    def __init__(self) -> None:
        self.dynamic: dict[str, dict] = {}
        self.rows: dict[str, dict] = {}
        self.arguments: dict[str, dict[str, str]] = collections.defaultdict(dict)
        self.attachments: dict[str, list[str]] = collections.defaultdict(list)
        self.owners: dict[str, list[str]] = collections.defaultdict(list)
        self.requirements: dict[str, dict] = {}
        self.requirement_arguments: dict[str, dict[str, str]] = collections.defaultdict(dict)
        self.requirement_sets: dict[str, list[str]] = collections.defaultdict(list)
        self.set_kinds: dict[str, str] = {}
        self.civ_traits: dict[str, set[str]] = collections.defaultdict(set)
        self.leader_traits: dict[str, set[str]] = collections.defaultdict(set)
        self.type_tags: dict[str, list[str]] = collections.defaultdict(list)
        self.inactive_abilities: set[str] = set()

    def detach(self, modifier_id: str, table: str, owner: str = "") -> None:
        """Remove matching direct owner bindings from an overlay ``Delete``.

        The same modifier can be granted from more than one owner table.  A
        ``PolicyModifiers`` delete must not silently detach a separate trait
        binding, and a delete containing an owner names only that one binding.
        """
        pairs = zip(
            self.attachments.get(modifier_id, []),
            self.owners.get(modifier_id, []),
        )
        retained = [
            (attached_table, attached_owner)
            for attached_table, attached_owner in pairs
            if attached_table != table or (owner and attached_owner != owner)
        ]
        if retained:
            self.attachments[modifier_id] = [attached_table for attached_table, _ in retained]
            self.owners[modifier_id] = [attached_owner for _, attached_owner in retained]
        else:
            self.attachments.pop(modifier_id, None)
            self.owners.pop(modifier_id, None)

    def active_modifier_ids(self) -> set[str]:
        """Return modifiers reachable from a live owner attachment.

        Expansion overlays often leave a retired row in ``Modifiers`` after
        deleting its owner binding.  It cannot execute.  Conversely,
        ``ATTACH_MODIFIER`` rows point at a child through their ``ModifierId``
        argument, so a direct-attachment-only filter would lose live nested
        effects.  Start with real owner bindings and take that graph closure.
        """
        # A separate table can retain an inert reference after the expansion
        # deletes the modifier row itself.  It is not a runnable root.
        active = {modifier_id for modifier_id in self.attachments if modifier_id in self.rows}
        pending = list(active)
        while pending:
            modifier_id = pending.pop()
            child = self.arguments.get(modifier_id, {}).get("ModifierId")
            if child in self.rows and child not in active:
                active.add(child)
                pending.append(child)
        return active

    @staticmethod
    def _where_set(node) -> tuple[dict, dict]:
        """The match and assignment halves of an `<Update>` element."""
        where, updates = node.find("Where"), node.find("Set")
        return (
            fields(where) if where is not None else {},
            fields(updates) if updates is not None else {},
        )

    @staticmethod
    def _matches(row: dict, where: dict) -> bool:
        return all(row.get(column) == value for column, value in where.items())

    def _update_rows(self, store: dict, key_column: str, where: dict, sets: dict) -> None:
        """Apply one `<Update>` to a store keyed by one column."""
        for key in list(store):
            row = store[key]
            if not self._matches(row, where):
                continue
            row.update(sets)
            renamed = row.get(key_column, key)
            if renamed != key:
                store[renamed] = store.pop(key)

    def _update_pairs(
        self, store: dict, owner_column: str, where: dict, sets: dict, table: str
    ) -> None:
        """Apply one `<Update>` to an (owner -> {Name: Value}) store.

        The store keeps only what the census reads, so an update is matched
        against the row it reconstructs. Anything the shape cannot express is
        reported rather than silently ignored -- an unapplied rebalance is
        exactly the failure this method exists to fix.
        """
        unhandled = set(sets) - {"Name", "Value"}
        if unhandled:
            print(
                f"warning: {table} update sets {sorted(unhandled)}, which this "
                "census does not model",
                file=sys.stderr,
            )
        for owner, entries in store.items():
            for name in list(entries):
                row = {owner_column: owner, "Name": name, "Value": entries[name]}
                if not self._matches(row, where):
                    continue
                renamed = sets.get("Name", name)
                value = sets.get("Value", entries[name])
                if renamed != name:
                    del entries[name]
                entries[renamed] = value

    def apply_file(self, path: Path) -> None:
        try:
            root = ET.parse(path).getroot()
        except ET.ParseError:
            return
        if root.tag != "GameInfo":
            return
        for table in root:
            if table.tag == "DynamicModifiers":
                for node in table:
                    if node.tag == "Update":
                        self._update_rows(self.dynamic, "ModifierType", *self._where_set(node))
                        continue
                    row = fields(node)
                    if node.tag == "Delete":
                        self.dynamic.pop(row.get("ModifierType", ""), None)
                    elif "ModifierType" in row:
                        self.dynamic[row["ModifierType"]] = row
            elif table.tag == "Modifiers":
                for node in table:
                    if node.tag == "Update":
                        self._update_rows(self.rows, "ModifierId", *self._where_set(node))
                        continue
                    row = fields(node)
                    modifier_id = row.get("ModifierId")
                    if node.tag == "Delete" and modifier_id:
                        self.rows.pop(modifier_id, None)
                        self.arguments.pop(modifier_id, None)
                        self.attachments.pop(modifier_id, None)
                        self.owners.pop(modifier_id, None)
                    elif modifier_id:
                        self.rows.setdefault(row["ModifierId"], {}).update(row)
            elif table.tag == "ModifierArguments":
                for node in table:
                    # ⚠ THE EXPANSIONS REBALANCE BY `<Update>`, NOT BY A NEW ROW.
                    # Gathering Storm leaves the base `COMPUTERS_BOOST_ALL_TOURISM`
                    # row in place and updates its Amount from 100 to 25, and does
                    # the same to the Airport and Hangar air slots (2 to 1).
                    # Ignoring `<Update>` here made the install walk report the
                    # base-game numbers while the compiled cache -- which the game
                    # built for itself -- reported the shipped ones.
                    if node.tag == "Update":
                        self._update_pairs(
                            self.arguments,
                            "ModifierId",
                            *self._where_set(node),
                            table="ModifierArguments",
                        )
                        continue
                    row = fields(node)
                    modifier_id = row.get("ModifierId")
                    name = row.get("Name")
                    if node.tag == "Delete" and modifier_id and name:
                        arguments = self.arguments.get(modifier_id)
                        if arguments is not None:
                            arguments.pop(name, None)
                            if not arguments:
                                self.arguments.pop(modifier_id, None)
                    elif modifier_id and name:
                        self.arguments[row["ModifierId"]][row["Name"]] = row.get("Value", "")
            elif table.tag == "Requirements":
                for node in table:
                    if node.tag == "Update":
                        self._update_rows(
                            self.requirements, "RequirementId", *self._where_set(node)
                        )
                        continue
                    row = fields(node)
                    if "RequirementId" in row:
                        self.requirements.setdefault(row["RequirementId"], {}).update(row)
            elif table.tag == "RequirementArguments":
                for node in table:
                    if node.tag == "Update":
                        self._update_pairs(
                            self.requirement_arguments,
                            "RequirementId",
                            *self._where_set(node),
                            table="RequirementArguments",
                        )
                        continue
                    row = fields(node)
                    if "RequirementId" in row and "Name" in row:
                        self.requirement_arguments[row["RequirementId"]][row["Name"]] = row.get(
                            "Value", ""
                        )
            elif table.tag == "RequirementSets":
                for node in table:
                    if node.tag == "Update":
                        where, sets = self._where_set(node)
                        for set_id in list(self.set_kinds):
                            row = {
                                "RequirementSetId": set_id,
                                "RequirementSetType": self.set_kinds[set_id],
                            }
                            if self._matches(row, where):
                                row.update(sets)
                                self.set_kinds.pop(set_id)
                                self.set_kinds[row["RequirementSetId"]] = row[
                                    "RequirementSetType"
                                ]
                        continue
                    row = fields(node)
                    if "RequirementSetId" in row:
                        self.set_kinds[row["RequirementSetId"]] = row.get("RequirementSetType", "")
            elif table.tag == "RequirementSetRequirements":
                for node in table:
                    row = fields(node)
                    if "RequirementSetId" in row and "RequirementId" in row:
                        # Overlays restate the same membership row, so keep
                        # the set a set rather than reporting each condition
                        # twice.
                        members = self.requirement_sets[row["RequirementSetId"]]
                        if row["RequirementId"] not in members:
                            members.append(row["RequirementId"])
            elif table.tag == "CivilizationTraits":
                for node in table:
                    row = fields(node)
                    civ = row.get("CivilizationType")
                    trait = row.get("TraitType")
                    if node.tag == "Delete":
                        if trait and civ:
                            self.civ_traits.get(trait, set()).discard(civ)
                        elif trait:
                            self.civ_traits.pop(trait, None)
                    elif civ and trait:
                        self.civ_traits[trait].add(civ)
            elif table.tag == "LeaderTraits":
                for node in table:
                    row = fields(node)
                    leader = row.get("LeaderType")
                    trait = row.get("TraitType")
                    if node.tag == "Delete":
                        if trait and leader:
                            self.leader_traits.get(trait, set()).discard(leader)
                        elif trait:
                            self.leader_traits.pop(trait, None)
                    elif leader and trait:
                        self.leader_traits[trait].add(leader)
            elif table.tag == "UnitAbilities":
                for node in table:
                    if node.tag == "Update":
                        where, sets = self._where_set(node)
                        ability = where.get("UnitAbilityType")
                        if ability and "Inactive" in sets:
                            if truthy(sets["Inactive"]):
                                self.inactive_abilities.add(ability)
                            else:
                                self.inactive_abilities.discard(ability)
                        continue
                    row = fields(node)
                    ability = row.get("UnitAbilityType")
                    if node.tag == "Delete":
                        if ability:
                            self.inactive_abilities.discard(ability)
                    elif ability:
                        if truthy(row.get("Inactive")):
                            self.inactive_abilities.add(ability)
                        else:
                            self.inactive_abilities.discard(ability)
            elif table.tag == "TypeTags":
                for node in table:
                    row = fields(node)
                    kind = row.get("Type")
                    tag = row.get("Tag")
                    if node.tag == "Delete":
                        if kind and tag and tag in self.type_tags.get(kind, []):
                            self.type_tags[kind].remove(tag)
                        elif kind and not tag:
                            self.type_tags.pop(kind, None)
                    elif kind and tag and tag not in self.type_tags[kind]:
                        self.type_tags[kind].append(tag)
            elif table.tag.endswith("Modifiers"):
                # An expansion can detach a modifier it no longer wants. Not
                # honouring that reports rules the shipped ruleset removed.
                for node in table:
                    if node.tag != "Delete":
                        continue
                    where = fields(node)
                    doomed = where.get("ModifierId")
                    if doomed:
                        owner = next(
                            (
                                value
                                for key, value in where.items()
                                if key not in ("ModifierId", "Name", "Id")
                            ),
                            "",
                        )
                        self.detach(doomed, table.tag, owner)
                # BuildingModifiers, TraitModifiers, BeliefModifiers, ... —
                # the tables that bind a modifier to the object that owns it.
                for node in table:
                    # ``Delete ModifierId=...`` has the same identifier shape
                    # as a binding row.  It was previously removed above and
                    # then accidentally appended again as an ownerless binding.
                    if node.tag == "Delete":
                        continue
                    row = fields(node)
                    if "ModifierId" not in row:
                        continue
                    # The other column names the object that owns the modifier
                    # -- PolicyType, BuildingType, BeliefType and so on.
                    # Without it a drill can say "some policy does this" but
                    # cannot say which, which is the whole job.
                    owner = next(
                        (
                            value
                            for key, value in row.items()
                            if key not in ("ModifierId", "Name", "Id")
                        ),
                        "",
                    )
                    bindings = zip(
                        self.attachments[row["ModifierId"]],
                        self.owners[row["ModifierId"]],
                    )
                    # Compatibility overlays sometimes restate an identical
                    # binding.  It remains one executable modifier, not two
                    # owners in the audit report.
                    if (table.tag, owner) not in bindings:
                        self.attachments[row["ModifierId"]].append(table.tag)
                        self.owners[row["ModifierId"]].append(owner)

    def condition(self, modifier_id: str) -> str:
        """The requirement set on a modifier, spelled out.

        A modifier row is only half a rule; the other half is the condition
        under which it fires. Reading the amount without the condition is how
        a base-game row gets mistaken for the shipped one.
        """
        row = self.rows.get(modifier_id, {})
        set_id = row.get("SubjectRequirementSetId") or row.get("OwnerRequirementSetId")
        if not set_id:
            return ""
        parts = []
        for requirement_id in self.requirement_sets.get(set_id, []):
            requirement = self.requirements.get(requirement_id, {})
            kind = requirement.get("RequirementType", requirement_id)
            arguments = self.requirement_arguments.get(requirement_id, {})
            negated = "NOT " if truthy(requirement.get("Inverse")) else ""
            rendered = kind.replace("REQUIREMENT_", "")
            if arguments:
                rendered += "(" + ", ".join(f"{k}={v}" for k, v in arguments.items()) + ")"
            parts.append(negated + rendered)
        joiner = " OR " if self.set_kinds.get(set_id) == "REQUIREMENTSET_TEST_ANY" else " AND "
        return f"{set_id}: " + (joiner.join(parts) if parts else "(no requirements)")

    def resolve(self, modifier_id: str) -> tuple[str, str]:
        """The (EffectType, CollectionType) a modifier row resolves to.

        A row names a ``ModifierType``; ``DynamicModifiers`` maps that to the
        pair. Rows whose type is not declared there use an effect the engine
        defines natively, which the census reports as ``UNDECLARED`` rather
        than dropping.
        """
        row = self.rows[modifier_id]
        dynamic = self.dynamic.get(row.get("ModifierType", ""))
        if dynamic is None:
            return ("UNDECLARED", "UNDECLARED")
        return (
            dynamic.get("EffectType", "UNDECLARED"),
            dynamic.get("CollectionType", "UNDECLARED"),
        )


def load(install: Path) -> Modifiers:
    modifiers = Modifiers()
    deferred: list[Path] = []
    for relative in LOAD_ORDER:
        directory = install / relative
        if not directory.is_dir():
            print(f"warning: missing load-order directory {relative}", file=sys.stderr)
            continue
        paths = sorted(directory.rglob("*.xml"))
        core = relative in LOAD_ORDER[:3]
        # The expansion manifests assign RemoveData priority 1: those deletes
        # happen before the expansion re-declares its replacement rows.  A
        # lexical walk instead applies them late and makes an old policy
        # modifier look live just because a compatibility XML was read after
        # it.  Keep this in lockstep with civ6_fidelity.load_database().
        if core:
            for path in paths:
                if REMOVE_DATA.match(path.name):
                    modifiers.apply_file(path)
        for path in paths:
            # Match the rules audit's baseline: optional game modes and
            # non-rules pack files are out of scope, so their modifiers are
            # not backlog.
            if core and REMOVE_DATA.match(path.name):
                continue
            if core and CROSS_EXPANSION.search(path.name):
                deferred.append(path)
            elif not core and PACK_EXCLUDE.search(path.name):
                continue
            else:
                modifiers.apply_file(path)
    # Rise and Fall's Gathering Storm compatibility overlay must run after the
    # two ordinary expansion passes, just as the game does.
    for path in deferred:
        modifiers.apply_file(path)
    return modifiers


# The compiled gameplay database the game leaves behind carries the same
# modifier tables the XML load order builds, so the census can run on a machine
# where Civilization VI is no longer installed — the same route
# ``civ6_fidelity.py --cache`` takes. The two are not guaranteed identical: the
# XML route reconstructs a chosen content set in a chosen order, the cache is
# whatever the game last compiled for itself. Where they disagree, that
# disagreement is itself a finding.
# The owner tables bind a modifier to the object that grants it. Reading them is
# what lets a drill say *which* policy or belief does something rather than
# "some policy does".
OWNER_TABLES = (
    "BuildingModifiers", "TraitModifiers", "BeliefModifiers", "PolicyModifiers",
    "UnitPromotionModifiers", "GovernmentModifiers", "DistrictModifiers",
    "ImprovementModifiers", "FeatureModifiers", "GreatPersonIndividualActionModifiers",
    "GreatPersonIndividualBirthModifiers", "UnitAbilityModifiers", "CivicModifiers",
    "TechnologyModifiers", "ProjectModifiers", "ResourceModifiers", "WonderModifiers",
    "GovernorPromotionModifiers", "LeaderTraitModifiers", "CityStateModifiers",
    "GameModifiers",
)


def find_cache(explicit: str | None) -> Path:
    if explicit:
        path = Path(explicit).expanduser()
        if not path.is_file():
            raise SystemExit(f"no compiled gameplay database at {path}")
        return path
    if path := find_cache_database():
        return path
    raise SystemExit("no compiled gameplay database found; pass --cache <path>")


def load_cache(path: Path) -> Modifiers:
    import sqlite3
    import urllib.parse

    uri = "file:" + urllib.parse.quote(str(path)) + "?mode=ro&immutable=1"
    connection = sqlite3.connect(uri, uri=True)
    connection.row_factory = sqlite3.Row
    present = {
        row[0]
        for row in connection.execute(
            "select name from sqlite_master where type = 'table'"
        )
    }

    def rows(table: str) -> list[dict]:
        if table not in present:
            return []
        return [
            {k: ("" if v is None else str(v)) for k, v in dict(row).items()}
            for row in connection.execute(f"select * from {table}")
        ]

    modifiers = Modifiers()
    for row in rows("DynamicModifiers"):
        if row.get("ModifierType"):
            modifiers.dynamic[row["ModifierType"]] = row
    for row in rows("Modifiers"):
        if row.get("ModifierId"):
            modifiers.rows.setdefault(row["ModifierId"], {}).update(row)
    for row in rows("ModifierArguments"):
        if row.get("ModifierId") and row.get("Name"):
            modifiers.arguments[row["ModifierId"]][row["Name"]] = row.get("Value", "")
    for row in rows("Requirements"):
        if row.get("RequirementId"):
            modifiers.requirements.setdefault(row["RequirementId"], {}).update(row)
    for row in rows("RequirementArguments"):
        if row.get("RequirementId") and row.get("Name"):
            modifiers.requirement_arguments[row["RequirementId"]][row["Name"]] = row.get(
                "Value", ""
            )
    for row in rows("RequirementSets"):
        if row.get("RequirementSetId"):
            modifiers.set_kinds[row["RequirementSetId"]] = row.get("RequirementSetType", "")
    for row in rows("RequirementSetRequirements"):
        set_id, requirement = row.get("RequirementSetId"), row.get("RequirementId")
        if set_id and requirement:
            members = modifiers.requirement_sets[set_id]
            if requirement not in members:
                members.append(requirement)
    for row in rows("CivilizationTraits"):
        civ, trait = row.get("CivilizationType"), row.get("TraitType")
        if civ and trait:
            modifiers.civ_traits[trait].add(civ)
    for row in rows("LeaderTraits"):
        leader, trait = row.get("LeaderType"), row.get("TraitType")
        if leader and trait:
            modifiers.leader_traits[trait].add(leader)
    for row in rows("UnitAbilities"):
        ability = row.get("UnitAbilityType")
        if ability and truthy(row.get("Inactive")):
            modifiers.inactive_abilities.add(ability)
    for row in rows("TypeTags"):
        kind, tag = row.get("Type"), row.get("Tag")
        if kind and tag and tag not in modifiers.type_tags[kind]:
            modifiers.type_tags[kind].append(tag)
    for table in OWNER_TABLES:
        for row in rows(table):
            if not row.get("ModifierId"):
                continue
            owner = next(
                (
                    value
                    for key, value in row.items()
                    if key not in ("ModifierId", "Name", "Id")
                ),
                "",
            )
            modifiers.attachments[row["ModifierId"]].append(table)
            modifiers.owners[row["ModifierId"]].append(owner)
    return modifiers


def shipped_text(install: Path, tag_fragment: str) -> list[tuple[str, str]]:
    """Localised descriptions matching a tag fragment, Gathering Storm first.

    The rules tables cannot always say which of two rows a ruleset actually
    uses: Gathering Storm restates a belief or a promotion without deleting the
    base row. The text the game shows the player can. Gathering Storm ships its
    replacements as ``_EXPANSION2_DESCRIPTION`` tags, so a description carrying
    that suffix is the live wording and the plain tag is superseded.
    """
    import xml.etree.ElementTree as Tree

    out: list[tuple[str, str]] = []
    for path in sorted(install.rglob("en_US/*.xml")):
        try:
            root = Tree.parse(path).getroot()
        except Tree.ParseError:
            continue
        for node in root.iter():
            tag = node.attrib.get("Tag", "")
            if tag_fragment.upper() not in tag.upper():
                continue
            text = "".join(node.itertext()).strip()
            if text:
                out.append((tag, " ".join(text.split())))
    # Gathering Storm wording first, then the base game's.
    out.sort(key=lambda row: ("EXPANSION2" not in row[0], row[0]))
    return out


def load_coverage() -> dict[str, dict]:
    if not COVERAGE.exists():
        return {}
    entries = json.loads(COVERAGE.read_text(encoding="utf-8"))["effects"]
    for name, entry in entries.items():
        if entry.get("status") not in STATUSES:
            raise SystemExit(f"{name}: status must be one of {STATUSES}")
    return entries


def short(effect: str) -> str:
    return effect[len("EFFECT_"):] if effect.startswith("EFFECT_") else effect


def census(modifiers: Modifiers) -> list[dict]:
    counts: collections.Counter = collections.Counter()
    owners: dict[str, collections.Counter] = collections.defaultdict(collections.Counter)
    collections_by_effect: dict[str, collections.Counter] = collections.defaultdict(
        collections.Counter
    )
    for modifier_id in sorted(modifiers.active_modifier_ids()):
        effect, collection = modifiers.resolve(modifier_id)
        counts[effect] += 1
        collections_by_effect[effect][collection] += 1
        for table in modifiers.attachments.get(modifier_id) or ["(nested modifier)"]:
            owners[effect][table] += 1
    coverage = load_coverage()
    out = []
    for effect, rows in counts.most_common():
        entry = coverage.get(short(effect), {})
        out.append(
            {
                "effect": short(effect),
                "rows": rows,
                "status": entry.get("status", "unmodelled"),
                "note": entry.get("note", ""),
                "verified": bool(entry.get("verified")),
                "collections": dict(collections_by_effect[effect].most_common()),
                "owners": dict(owners[effect].most_common(4)),
            }
        )
    return out


def report(entries: list[dict], modifiers: Modifiers, install: Path, limit: int) -> str:
    total = sum(entry["rows"] for entry in entries)
    by_status: collections.Counter = collections.Counter()
    for entry in entries:
        by_status[entry["status"]] += entry["rows"]
    lines = [
        "# Modifier census",
        "",
        f"Reference: `{install}`{written(install)} (Gathering Storm load order).",
        "",
        f"{total} active modifier rows across {len(entries)} distinct effects, "
        f"rooted at {sum(modifier_id in modifiers.rows for modifier_id in modifiers.attachments)} "
        "direct attachments.",
        "",
        "| Status | Effects | Rows | Share |",
        "|---|---:|---:|---:|",
    ]
    for status in STATUSES:
        effects = sum(1 for entry in entries if entry["status"] == status)
        rows = by_status[status]
        lines.append(f"| {status} | {effects} | {rows} | {rows * 100 // max(total, 1)}% |")
    # How concentrated the work is decides the strategy. If a handful of
    # effects covered most rows, hardcoding them would finish the job; if the
    # tail is long, only an interpreter reaches the end of it.
    ranked = sorted((entry["rows"] for entry in entries), reverse=True)
    verified = sum(entry["rows"] for entry in entries if entry["verified"])
    claimed = by_status["implemented"] + by_status["partial"]
    lines += [
        "",
        f"Of the {claimed} covered rows, {verified} are verified row by row "
        "against the shipped modifiers; the rest are inspection judgements.",
        "",
        "| Share of rows | Effects needed |",
        "|---|---:|",
    ]
    for share in (50, 80, 95, 100):
        running = 0
        needed = 0
        for rows in ranked:
            if running * 100 >= share * total:
                break
            running += rows
            needed += 1
        lines.append(f"| {share}% | {needed} |")
    lines += [
        "",
        "## Largest unmodelled effects",
        "",
        "| Rows | Effect | Mostly attached to |",
        "|---:|---|---|",
    ]
    shown = 0
    for entry in entries:
        if entry["status"] not in ("unmodelled", "partial"):
            continue
        owners = ", ".join(f"{table} x{count}" for table, count in entry["owners"].items())
        lines.append(f"| {entry['rows']} | {entry['effect']} | {owners} |")
        shown += 1
        if shown >= limit:
            break
    return "\n".join(lines)


# --------------------------------------------------------------- catalog import
#
# The census counts what CIVVIS cannot express. This half emits what it can:
# every shipped modifier row of a declared effect becomes a named
# ``ModifierSpec`` bundle in ``data/modifiers.json``, and the CIVVIS rules
# object that the game says owns the row carries a ``modifiers: ["<bundle>"]``
# reference to it. The engine's loader flattens that reference into the object's
# ordinary effect map, so an imported row executes through the same consumer a
# hand-written number used to, with one difference that is the whole point: the
# number is the game's own.
#
# Three rules keep the import from inventing rules the game does not have.
#
# 1. AN EFFECT IS IMPORTED ONLY WHEN THIS FILE DECLARES A TRANSLATION. Anything
#    else is left out and stays in the census as unmodelled. A row emitted with
#    a key no consumer reads would be inert data counted as fidelity.
# 2. A ROW CARRYING A REQUIREMENT SET IS REFUSED. `ModifierRequirement` covers
#    player facts only, and the Diplomatic Quarter's Envoy row is conditional on
#    plot adjacency. Emitting it unconditionally would hand every Diplomatic
#    Quarter an Envoy it has not earned -- exactly the silent, everywhere wrong
#    answer that is worse than no answer.
# 3. ONLY `COLLECTION_OWNER` AND `COLLECTION_PLAYER` ARE FLATTENED. Those are
#    the rows whose scope is the owning object's own; a `PLAYER_CITIES` or
#    `PLAYER_UNITS` row means something the static fold cannot say, and the
#    engine's `expand_modifier_attachments` rejects it rather than guessing.
#
# `--emit-catalog` writes the file and prints the wiring. `--check-catalog`
# re-derives both from the database and fails on any drift, so the committed
# catalog cannot quietly stop matching the shipped tables.

# Which CIVVIS ruleset file each owner table names, and the prefix its rows
# carry. `slug()` (shared with the rules audit) resolves the game's identifier
# to CIVVIS' own spelling, aliases included.
OWNER_FILES: dict[str, tuple[tuple[str, str], ...]] = {
    "BuildingModifiers": (("buildings", "BUILDING_"), ("wonders", "BUILDING_")),
    "WonderModifiers": (("wonders", "BUILDING_"),),
    "DistrictModifiers": (("districts", "DISTRICT_"),),
    "PolicyModifiers": (("policies", "POLICY_"),),
    "CivicModifiers": (("civics", "CIVIC_"),),
    "TechnologyModifiers": (("techs", "TECH_"),),
    "GovernmentModifiers": (("governments", "GOVERNMENT_"),),
    "UnitPromotionModifiers": (("promotions", "PROMOTION_"),),
    "GreatPersonIndividualActionModifiers": (
        ("great_people", "GREAT_PERSON_INDIVIDUAL_"),
    ),
}

FLATTENABLE_COLLECTIONS = ("COLLECTION_OWNER", "COLLECTION_PLAYER")
CONTEXTUAL_OWNER_FILES = ("civs", "features", "techs", "wonders")
PROMOTION_ALIASES = {
    # Lahore's Nihang promotion tree names its tier-1 Faith-on-kill promotion
    # `PROMOTION_NIHANG_FAITH_FOR_VICTORIES` in the database and Trehsool Mukh
    # in Civilopedia / CIVVIS `data/promotions.json`.
    "nihang_faith_for_victories": "trehsool_mukh",
}
POST_COMBAT_YIELDS = {
    "YIELD_GOLD": "gold",
    "YIELD_FAITH": "faith",
    "YIELD_CULTURE": "culture",
    "YIELD_SCIENCE": "science",
}

SELECTOR_FIELDS = (
    "building_yields",
    "unit_purchase_discount_pct",
    "rock_band_level_district",
    "tourism_bomb_district",
    "rock_band_level_improvement",
    "tourism_bomb_improvement",
)


def _norm_name(text: str) -> str:
    folded = unicodedata.normalize("NFKD", text).encode("ascii", "ignore").decode("ascii")
    return re.sub(r"[^a-z0-9]+", "_", folded.lower()).strip("_")


def _amount(arguments: dict[str, str], name: str = "Amount") -> int:
    """A modifier argument as an integer.

    Civ VI's own values are integers, and `docs/FIDELITY.md` requires rules
    arithmetic to stay integral, so a non-integral argument is a translation
    this table does not understand rather than something to round.
    """
    raw = arguments[name]
    value = float(raw)
    if value != int(value):
        raise ValueError(f"{name}={raw} is not an integer")
    return int(value)


def _influence_token(arguments: dict[str, str], family: str) -> dict | None:
    # One shipped effect, two CIVVIS consumers: a tree node grants its Envoys
    # from `free_envoys` when the node first completes, while a wonder,
    # district or Great Person grants them from `envoys` at its own completion.
    # The amount is the row's either way.
    if family in ("techs", "civics"):
        return {"effects": {"free_envoys": _amount(arguments)}}
    if family in ("wonders", "districts", "buildings", "great_people"):
        return {"effects": {"envoys": _amount(arguments)}}
    return None


def _rock_band_district(field: str):
    def translate(arguments: dict[str, str], family: str) -> dict | None:
        if family != "promotions":
            return None
        district = slug(arguments["DistrictType"], "DISTRICT_")
        return {field: {district: _amount(arguments)}}

    return translate


def _rock_band_improvement(field: str):
    def translate(arguments: dict[str, str], family: str) -> dict | None:
        if family != "promotions":
            return None
        improvement = slug(arguments["ImprovementType"], "IMPROVEMENT_")
        return {field: {improvement: _amount(arguments)}}

    return translate


def _grant_promotion(arguments: dict[str, str], family: str) -> dict | None:
    if family not in ("techs", "wonders"):
        return None
    promotion = slug(arguments["PromotionType"], "PROMOTION_")
    return {"promotions": [promotion]}


def _ignore_terrain_cost(arguments: dict[str, str], family: str) -> dict | None:
    if family not in ("promotions", "units") or not truthy(arguments.get("Ignore")):
        return None
    terrain_kind = (arguments.get("Type") or "").upper()
    key = {
        "HILLS": "hills_move_cost",
        "FOREST": "woods_move_cost",
        "ALL": "ignore_terrain_cost",
    }.get(terrain_kind)
    if key is None:
        return None
    return {"effects": {key: 1}}


# effect name -> (arguments, CIVVIS owner file) -> bundle payload dict
# (`{"effects": ...}` or typed selector dict), or None when this effect does
# not translate for that owner family.
TRANSLATIONS: dict = {
    # Diplomatic Victory Points, awarded once by a wonder or a tree node.
    "ADJUST_PLAYER_DIPLOMATIC_VICTORY_POINTS": lambda arguments, family: (
        {"effects": {"diplomatic_victory_points": _amount(arguments)}}
        if family in ("wonders", "buildings", "techs", "civics")
        else None
    ),
    "GRANT_INFLUENCE_TOKEN": _influence_token,
    # Spy capacity granted by technologies, civics, the Intelligence Agency,
    # and Catherine de Medici's Castles-gated Flying Squadron leader trait.
    "GRANT_SPY": lambda arguments, family: (
        {"effects": {"spy_capacity": _amount(arguments)}}
        if family in ("techs", "civics", "buildings", "wonders", "civs")
        else None
    ),
    # Movement added to an embarked unit. CIVVIS reads it off the trees; the
    # Great Lighthouse row is carried by that wonder's naval movement, which
    # its own consumer already applies to embarked units.
    "ADJUST_PLAYER_EMBARKED_UNIT_MOVEMENT": lambda arguments, family: (
        {"effects": {"embarked_movement": _amount(arguments)}}
        if family in ("techs", "civics")
        else None
    ),
    # Percentage added to every Tourism source the empire produces.
    "ADJUST_PLAYER_TOURISM": lambda arguments, family: (
        {"effects": {"tourism_pct": _amount(arguments)}}
        if family in ("techs", "civics", "governments")
        else None
    ),
    # Air unit capacity: a promotion adds slots to its own unit, a building
    # adds them to the district it sits in.
    "GRANT_AIR_SLOTS": lambda arguments, family: (
        {"effects": {"aircraft_slots": _amount(arguments)}} if family == "promotions" else None
    ),
    "ADJUST_PLAYER_DISTRICT_AIR_SLOTS": lambda arguments, family: (
        {"effects": {"air_slots": _amount(arguments)}}
        if family in ("buildings", "wonders")
        else None
    ),
    # Per-unit combat and vision promotions plus unit-ability sight modifiers.
    "ADJUST_UNIT_SIGHT": lambda arguments, family: (
        {"effects": {"sight": _amount(arguments)}} if family in ("promotions", "civs") else None
    ),
    "ADJUST_UNIT_ATTACK_RANGE": lambda arguments, family: (
        {"effects": {"range": _amount(arguments)}} if family == "promotions" else None
    ),
    "ADJUST_UNIT_NUM_ATTACKS": lambda arguments, family: (
        {"effects": {"extra_attacks": _amount(arguments)}} if family == "promotions" else None
    ),
    "ADJUST_UNIT_ATTACK_AND_MOVE": lambda arguments, family: (
        {"effects": {"move_after_attack": 1}}
        if family == "promotions" and truthy(arguments.get("CanMove"))
        else None
    ),
    # Rock Band venue performance levels and Tourism Bomb bonuses.
    "ADJUST_UNIT_ROCK_BAND_LEVEL_DISTRICT": _rock_band_district("rock_band_level_district"),
    "ADJUST_UNIT_TOURISM_BOMB_DISTRICT": _rock_band_district("tourism_bomb_district"),
    "ADJUST_UNIT_ROCK_BAND_LEVEL_IMPROVEMENT": _rock_band_improvement(
        "rock_band_level_improvement"
    ),
    "ADJUST_UNIT_TOURISM_BOMB_IMPROVEMENT": _rock_band_improvement(
        "tourism_bomb_improvement"
    ),
    # Technology and wonder promotion grants (GDR upgrades and Mont St. Michel).
    "GRANT_PROMOTION": _grant_promotion,
    # Terrain, river, and embark/disembark shore movement cost waivers.
    "ADJUST_UNIT_IGNORE_TERRAIN_COST": _ignore_terrain_cost,
    "ADJUST_UNIT_IGNORE_SHORES": lambda arguments, family: (
        {"effects": {"ignore_shores": 1}}
        if family in ("promotions", "units", "civs") and truthy(arguments.get("Ignore"))
        else None
    ),
    "ADJUST_UNIT_IGNORE_RIVERS": lambda arguments, family: (
        {"effects": {"ignore_rivers": 1}}
        if family in ("promotions", "units") and truthy(arguments.get("Ignore"))
        else None
    ),
    # Post-combat defeat yields (`PercentDefeatedStrength` of base CS).
    # Condition-gated rows (Boarding vs naval, Rough Rider on home continent,
    # Native Conquest vs earlier era) are validated before this callback runs.
    "ADJUST_UNIT_POST_COMBAT_YIELD": lambda arguments, family: _post_combat_yield(
        arguments, family, "unconditional"
    ),
}


def _post_combat_condition(modifiers: Modifiers, modifier_id: str) -> tuple[str | None, str | None]:
    """Classify the RequirementSet on an `ADJUST_UNIT_POST_COMBAT_YIELD` row."""
    row = modifiers.rows.get(modifier_id, {})
    subject_set = row.get("SubjectRequirementSetId")
    owner_set = row.get("OwnerRequirementSetId")
    if not subject_set and not owner_set:
        return "unconditional", None
    if subject_set and owner_set:
        return (
            None,
            f"carries both {owner_set} and {subject_set}, which the importer does not combine",
        )
    set_id = subject_set or owner_set
    member_ids = modifiers.requirement_sets.get(set_id, [])
    if not member_ids:
        return (
            None,
            f"carries {set_id}, which has no resolved requirements in the loaded database",
        )
    if (
        len(member_ids) == 1
        and modifiers.set_kinds.get(set_id, "REQUIREMENTSET_TEST_ALL")
        != "REQUIREMENTSET_TEST_ANY"
    ):
        req_id = member_ids[0]
        req = modifiers.requirements.get(req_id, {})
        if not truthy(req.get("Inverse")):
            kind = req.get("RequirementType", req_id)
            args = modifiers.requirement_arguments.get(req_id, {})
            if (
                kind == "REQUIREMENT_OPPONENT_UNIT_DOMAIN_MATCHES"
                and args.get("UnitDomain") == "DOMAIN_SEA"
            ):
                return "naval_opponent", None
            if kind == "REQUIREMENT_UNIT_ON_HOME_CONTINENT":
                return "home_continent", None
    return (
        None,
        f"carries {set_id}, which the post-combat yield importer does not model",
    )


def _post_combat_yield(
    arguments: dict[str, str], family: str, condition: str
) -> dict | None:
    yield_name = POST_COMBAT_YIELDS.get(arguments.get("YieldType", ""))
    if yield_name is None or "PercentDefeatedStrength" not in arguments:
        return None
    pct = _amount(arguments, "PercentDefeatedStrength")
    earlier_era = truthy(arguments.get("OnlyWhenDefeatedEarlierEraUnit"))
    if condition == "unconditional":
        if earlier_era:
            if family == "policies" and yield_name == "gold":
                return {"effects": {"earlier_era_kill_gold_pct": pct}}
            return None
        if family in ("promotions", "units", "civs"):
            return {"effects": {f"{yield_name}_on_kill_strength_pct": pct}}
        return None
    if condition == "naval_opponent":
        if family == "promotions" and yield_name == "gold" and not earlier_era:
            return {"effects": {"gold_from_naval_kill_pct": pct}}
        return None
    if condition == "home_continent":
        if family == "units" and yield_name == "culture" and not earlier_era:
            return {"effects": {"culture_on_home_continent_kill_strength_pct": pct}}
        return None
    return None


def _translate_single_requirement(
    kind: str, arguments: dict[str, str]
) -> dict[str, object] | None:
    if kind == "REQUIREMENT_UNIT_EMBARKED":
        return {"unit_embarked": True}
    if kind == "REQUIREMENT_UNIT_TAG_MATCHES" and arguments.get("Tag"):
        return {"unit_tag": arguments["Tag"].lower()}
    if kind == "REQUIREMENT_UNIT_TYPE_MATCHES" and arguments.get("UnitType"):
        return {"unit_kind": slug(arguments["UnitType"], "UNIT_")}
    if kind == "REQUIREMENT_UNIT_DOMAIN_MATCHES" and arguments.get("UnitDomain"):
        return {"unit_domain": slug(arguments["UnitDomain"], "DOMAIN_")}
    if kind == "REQUIREMENT_UNIT_PROMOTION_CLASS_MATCHES" and arguments.get(
        "UnitPromotionClass"
    ):
        return {
            "unit_promotion_class": slug(
                arguments["UnitPromotionClass"], "PROMOTION_CLASS_"
            )
        }
    if kind == "REQUIREMENT_PLOT_ADJACENT_FEATURE_TYPE_MATCHES" and arguments.get(
        "FeatureType"
    ):
        feature = slug(arguments["FeatureType"], "FEATURE_")
        return {"plot_adjacent_feature": FEATURE_ALIASES.get(feature, feature)}
    if kind == "REQUIREMENT_PLOT_IS_HILLS":
        return {"plot_is_hills": True}
    if kind == "REQUIREMENT_PLAYER_HAS_TECHNOLOGY" and arguments.get("TechnologyType"):
        return {"technology": slug(arguments["TechnologyType"], "TECH_")}
    if kind == "REQUIREMENT_PLAYER_HAS_CIVIC" and arguments.get("CivicType"):
        return {"civic": slug(arguments["CivicType"], "CIVIC_")}
    if kind == "REQUIREMENT_PLAYER_HAS_GOVERNMENT" and arguments.get("GovernmentType"):
        return {"government": slug(arguments["GovernmentType"], "GOVERNMENT_")}
    if kind == "REQUIREMENT_PLAYER_HAS_GOLDEN_AGE":
        return {"age": "golden"}
    if kind == "REQUIREMENT_PLAYER_HAS_DARK_AGE":
        return {"age": "dark"}
    return None


def _translate_requirement_set(
    modifiers: Modifiers, set_id: str
) -> tuple[dict[str, list[dict[str, object]]] | None, str | None]:
    member_ids = modifiers.requirement_sets.get(set_id, [])
    if not member_ids:
        return (
            None,
            f"carries {set_id}, which has no resolved requirements in the loaded database",
        )
    set_kind = modifiers.set_kinds.get(set_id, "REQUIREMENTSET_TEST_ALL")
    positives: list[dict[str, object]] = []
    negatives: list[dict[str, object]] = []
    for req_id in member_ids:
        req = modifiers.requirements.get(req_id, {})
        kind = req.get("RequirementType", req_id)
        translated = _translate_single_requirement(
            kind, modifiers.requirement_arguments.get(req_id, {})
        )
        if translated is None:
            return (
                None,
                f"carries {set_id} ({kind}), which the runtime requirement set cannot express",
            )
        if truthy(req.get("Inverse")):
            negatives.append(translated)
        else:
            positives.append(translated)
    if set_kind == "REQUIREMENTSET_TEST_ANY":
        if negatives:
            return (
                None,
                f"carries negated TEST_ANY {set_id}, which the runtime requirement set cannot express",
            )
        return {"any": positives}, None
    out: dict[str, list[dict[str, object]]] = {}
    if positives:
        out["all"] = positives
    if negatives:
        out["none"] = negatives
    return out, None


def translate_requirements(
    modifiers: Modifiers, modifier_id: str
) -> tuple[dict[str, list[dict[str, object]]] | None, str | None]:
    """Translate a modifier's RequirementSet into CIVVIS `ModifierRequirements`.

    Returns ``(requirements, refusal_reason)``. Unconditional rows return
    ``(None, None)``. Any unsupported requirement type returns ``(None, reason)``
    so the import refuses the row instead of emitting it unconditionally.
    """
    row = modifiers.rows.get(modifier_id, {})
    subject_set = row.get("SubjectRequirementSetId")
    owner_set = row.get("OwnerRequirementSetId")
    if not subject_set and not owner_set:
        return None, None
    if subject_set and owner_set:
        return (
            None,
            f"carries both {owner_set} and {subject_set}, which the importer does not combine",
        )
    return _translate_requirement_set(modifiers, subject_set or owner_set)


def _is_contextual_bundle(spec: dict) -> bool:
    return bool(spec.get("requirements")) or (
        spec.get("collection") not in (None, "player")
    )


def _innate_ability_unit_owners(
    modifiers: Modifiers, units: dict[str, dict]
) -> dict[str, list[str]]:
    """Map innate (non-Inactive) UnitAbilityType -> modelled CIVVIS unit names.

    Civ VI binds innate unit abilities such as ``ABILITY_GEORGIAN_KHEVSURETI``,
    ``ABILITY_REDCOAT`` and ``ABILITY_IGNORE_TERRAIN_COST`` (Helicopter) by
    sharing a ``TypeTags`` class tag with their ``UNIT_*`` row while leaving
    ``UnitAbilities.Inactive`` false. Inactive abilities require an explicit
    ``GRANT_ABILITY`` modifier (traits, beliefs, Natural Wonders) and are never
    attached statically to ``data/units.json``.
    """
    units_by_tag: dict[str, set[str]] = collections.defaultdict(set)
    for kind, tags in modifiers.type_tags.items():
        if not kind.startswith("UNIT_"):
            continue
        unit_name = slug(kind, "UNIT_")
        if unit_name not in units:
            continue
        for tag in tags:
            units_by_tag[tag].add(unit_name)
    out: dict[str, list[str]] = {}
    for ability, tags in modifiers.type_tags.items():
        if not ability.startswith("ABILITY_") or ability in modifiers.inactive_abilities:
            continue
        matched = sorted({unit for tag in tags for unit in units_by_tag.get(tag, ())})
        if matched:
            out[ability] = matched
    return out


def _civ_trait_owners(
    modifiers: Modifiers, civs: dict[str, dict]
) -> dict[str, list[str]]:
    """Map Civ VI TraitType -> modelled CIVVIS civ names in ``data/civs.json``.

    Matches CivilizationTraits against the civ name and LeaderTraits ONLY
    against the leader that CIVVIS actually configures on that civ, so an
    unmodelled alternate leader (e.g. Wu Zetian on China) never attaches to
    another leader's civilization.
    """
    civ_by_slug = {_norm_name(name): name for name in civs}
    civ_by_leader = {
        _norm_name(spec["leader"]): name
        for name, spec in civs.items()
        if isinstance(spec, dict) and spec.get("leader")
    }
    trait_owners: dict[str, set[str]] = collections.defaultdict(set)
    for trait, civ_types in modifiers.civ_traits.items():
        for civ_type in civ_types:
            key = _norm_name(slug(civ_type, "CIVILIZATION_"))
            if key in civ_by_slug:
                trait_owners[trait].add(civ_by_slug[key])
    for trait, leader_types in modifiers.leader_traits.items():
        for leader_type in leader_types:
            key = _norm_name(slug(leader_type, "LEADER_"))
            if key in civ_by_leader:
                trait_owners[trait].add(civ_by_leader[key])
    return {trait: sorted(names) for trait, names in trait_owners.items()}


def _ability_civ_owners(
    modifiers: Modifiers, trait_owners: dict[str, list[str]]
) -> dict[str, list[tuple[str, list[str]]]]:
    """Map UnitAbilityType -> [(civ_name, tags)] granted by modelled civ traits."""
    granted: dict[str, dict[str, list[str]]] = collections.defaultdict(dict)
    for modifier_id in sorted(modifiers.active_modifier_ids()):
        effect, collection = modifiers.resolve(modifier_id)
        if effect != "EFFECT_GRANT_ABILITY" or collection != "COLLECTION_PLAYER_UNITS":
            continue
        if modifiers.condition(modifier_id):
            continue
        ability = modifiers.arguments.get(modifier_id, {}).get("AbilityType")
        if not ability:
            continue
        tags = modifiers.type_tags.get(ability, [])
        if not tags:
            continue
        for table, owner in zip(
            modifiers.attachments.get(modifier_id, []),
            modifiers.owners.get(modifier_id, []),
        ):
            if table != "TraitModifiers":
                continue
            for civ_name in trait_owners.get(owner, ()):
                granted[ability][civ_name] = list(tags)
    return {
        ability: sorted(civ_map.items()) for ability, civ_map in granted.items()
    }


def _wonder_proximity_abilities(
    modifiers: Modifiers, features: dict[str, dict]
) -> tuple[dict[str, tuple[str, dict]], dict[str, tuple[str, str]]]:
    """Discover GameModifiers that grant permanent Natural Wonder proximity abilities.

    Returns ``(grant_bundles, ability_owners)`` where:
    - ``grant_bundles`` maps ``modifier_id -> (feature_name, bundle_spec)`` for
      ``EFFECT_GRANT_ABILITY`` + ``COLLECTION_ALL_UNITS`` rows gated on
      ``PLOT_ADJACENT_FEATURE_TYPE_MATCHES`` (Matterhorn, Mount Everest,
      Giant's Causeway).
    - ``ability_owners`` maps ``UnitAbilityType -> (feature_name, ability_slug)``
      so the ability's child ``UnitAbilityModifiers`` rows wire onto the same
      feature in ``data/features.json``.
    """
    grant_bundles: dict[str, tuple[str, dict]] = {}
    ability_owners: dict[str, tuple[str, str]] = {}
    for modifier_id in sorted(modifiers.active_modifier_ids()):
        if "GameModifiers" not in modifiers.attachments.get(modifier_id, ()):
            continue
        effect, collection = modifiers.resolve(modifier_id)
        if effect != "EFFECT_GRANT_ABILITY" or collection != "COLLECTION_ALL_UNITS":
            continue
        row = modifiers.rows.get(modifier_id, {})
        subject_set = row.get("SubjectRequirementSetId")
        owner_set = row.get("OwnerRequirementSetId")
        if not subject_set:
            continue
        owner_feature: str | None = None
        if owner_set:
            owner_members = modifiers.requirement_sets.get(owner_set, [])
            if (
                len(owner_members) != 1
                or modifiers.set_kinds.get(owner_set, "REQUIREMENTSET_TEST_ALL")
                == "REQUIREMENTSET_TEST_ANY"
            ):
                continue
            req = modifiers.requirements.get(owner_members[0], {})
            if truthy(req.get("Inverse")) or req.get("RequirementType") != "REQUIREMENT_MAP_HAS_FEATURE":
                continue
            feat_arg = modifiers.requirement_arguments.get(owner_members[0], {}).get("FeatureType")
            if not feat_arg:
                continue
            raw_feat = slug(feat_arg, "FEATURE_")
            owner_feature = FEATURE_ALIASES.get(raw_feat, raw_feat)
        requirements, refusal = _translate_requirement_set(modifiers, subject_set)
        if refusal is not None or not requirements:
            continue
        feature_names = [
            str(item["plot_adjacent_feature"])
            for item in requirements.get("all", ())
            if "plot_adjacent_feature" in item
        ]
        if len(feature_names) != 1 or feature_names[0] not in features:
            continue
        feature_name = feature_names[0]
        if owner_feature is not None and owner_feature != feature_name:
            continue
        ability = modifiers.arguments.get(modifier_id, {}).get("AbilityType")
        if not ability:
            continue
        tags = modifiers.type_tags.get(ability, [])
        if not tags:
            continue
        bundle_reqs: dict[str, list[dict[str, object]]] = {
            group: list(items) for group, items in requirements.items()
        }
        if len(tags) == 1:
            bundle_reqs.setdefault("all", []).append({"unit_tag": tags[0].lower()})
        else:
            if "any" in bundle_reqs:
                continue
            bundle_reqs["any"] = [{"unit_tag": tag.lower()} for tag in sorted(tags)]
        ability_slug = slug(ability, "ABILITY_")
        bundle = {
            "collection": "all_units",
            "abilities": [ability_slug],
            "requirements": bundle_reqs,
        }
        grant_bundles[modifier_id] = (feature_name, bundle)
        ability_owners[ability] = (feature_name, ability_slug)
    return grant_bundles, ability_owners


def catalog_name(modifier_id: str) -> str:
    return modifier_id.lower()


def build_catalog(modifiers: Modifiers, data: Path) -> tuple[dict, dict, list[str]]:
    """Translate the shipped rows into bundles plus the wiring they imply.

    Returns ``(catalog, wiring, skipped)``. ``wiring`` maps a CIVVIS ruleset
    file to the bundle names each of its objects must reference (in
    ``modifiers`` for static unconditional bundles and ``contextual_modifiers``
    for bundles carrying requirements or unit-scoped collections); ``skipped``
    records every row of a declared effect that was deliberately not emitted,
    with the reason, so the refusals are visible rather than silent.
    """
    owned: dict[str, dict] = {}
    for name in sorted(
        {file for tables in OWNER_FILES.values() for file, _ in tables}
        | {"civs", "features", "units"}
    ):
        owned[name] = json.loads((data / f"{name}.json").read_text(encoding="utf-8"))

    trait_owners = _civ_trait_owners(modifiers, owned["civs"])
    ability_owners = _ability_civ_owners(modifiers, trait_owners)
    innate_unit_owners = _innate_ability_unit_owners(modifiers, owned["units"])
    wonder_grants, wonder_abilities = _wonder_proximity_abilities(
        modifiers, owned["features"]
    )

    catalog: dict[str, dict] = {}
    wiring: dict[str, dict[str, set[str]]] = collections.defaultdict(
        lambda: collections.defaultdict(set)
    )
    skipped: list[str] = []

    for modifier_id, (feature_name, bundle) in sorted(wonder_grants.items()):
        name = catalog_name(modifier_id)
        catalog[name] = bundle
        wiring["features"][feature_name].add(name)

    for modifier_id in sorted(modifiers.active_modifier_ids()):
        effect, collection = modifiers.resolve(modifier_id)
        effect_short = short(effect)
        # Child UnitAbilityModifiers owned by GameModifiers Natural Wonder
        # proximity grants (`ABILITY_ALPINE_TRAINING`, `ABILITY_ALTITUDE_TRAINING`,
        # `ABILITY_SPEAR_OF_FIONN`) emit as `all_units` contextual bundles on
        # `data/features.json` gated by `unit_ability`.
        if effect_short == "ADJUST_PLAYER_STRENGTH_MODIFIER" and collection == "COLLECTION_UNIT_COMBAT":
            wonder_targets = [
                wonder_abilities[owner]
                for table, owner in zip(
                    modifiers.attachments.get(modifier_id, []),
                    modifiers.owners.get(modifier_id, []),
                )
                if table == "UnitAbilityModifiers" and owner in wonder_abilities
            ]
            if not wonder_targets:
                continue
            requirements, refusal = translate_requirements(modifiers, modifier_id)
            if refusal is not None:
                skipped.append(f"{modifier_id}: {refusal}")
                continue
            arguments = modifiers.arguments.get(modifier_id, {})
            if "Amount" not in arguments:
                continue
            amount = _amount(arguments)
            has_hills_req = bool(
                requirements
                and requirements.get("all") == [{"plot_is_hills": True}]
                and not requirements.get("any")
                and not requirements.get("none")
            )
            if requirements and not has_hills_req:
                skipped.append(f"{modifier_id}: unsupported wonder strength requirement")
                continue
            effect_key = "hills_combat_strength" if has_hills_req else "combat_strength"
            for feature_name, ability_slug in wonder_targets:
                reqs: dict[str, list[dict[str, object]]] = {
                    group: list(items) for group, items in (requirements or {}).items()
                }
                reqs.setdefault("all", []).append({"unit_ability": ability_slug})
                name = catalog_name(modifier_id)
                catalog[name] = {
                    "collection": "all_units",
                    "effects": {effect_key: amount},
                    "requirements": reqs,
                }
                wiring["features"][feature_name].add(name)
            continue

        translate = TRANSLATIONS.get(effect_short)
        if translate is None:
            continue
        post_combat_cond: str | None = None
        if effect_short == "ADJUST_UNIT_POST_COMBAT_YIELD":
            if collection not in ("COLLECTION_UNIT_COMBAT", "COLLECTION_PLAYER_COMBAT"):
                skipped.append(f"{modifier_id}: {collection} is not a flattenable collection")
                continue
            post_combat_cond, refusal = _post_combat_condition(modifiers, modifier_id)
            if refusal is not None or post_combat_cond is None:
                skipped.append(f"{modifier_id}: {refusal}")
                continue
            requirements = None
            translate = lambda arguments, family, cond=post_combat_cond: _post_combat_yield(
                arguments, family, cond
            )
        else:
            if collection not in FLATTENABLE_COLLECTIONS and collection != "COLLECTION_PLAYER_UNITS":
                skipped.append(f"{modifier_id}: {collection} is not a flattenable collection")
                continue
            requirements, refusal = translate_requirements(modifiers, modifier_id)
            if refusal is not None:
                skipped.append(f"{modifier_id}: {refusal}")
                continue
        arguments = modifiers.arguments.get(modifier_id, {})
        # Group this row's modelled owners by the exact bundle payload they
        # need. One row usually needs one bundle; the Envoy award is attached
        # to both civics and a district, whose consumers read different keys,
        # so it becomes two bundles rather than one bundle carrying a key its
        # owner never reads.
        by_bundle: dict[str, list[tuple[str, str]]] = collections.defaultdict(list)
        unmodelled = 0
        for table, owner in zip(
            modifiers.attachments.get(modifier_id, []),
            modifiers.owners.get(modifier_id, []),
        ):
            if table == "TraitModifiers":
                for civ_name in trait_owners.get(owner, ()):
                    try:
                        payload = translate(arguments, "civs")
                    except (KeyError, ValueError) as error:
                        skipped.append(f"{modifier_id}: {error}")
                        payload = None
                    if payload is None:
                        unmodelled += 1
                        continue
                    bundle = dict(payload)
                    if collection == "COLLECTION_PLAYER_UNITS":
                        bundle["collection"] = "player_units"
                    if requirements:
                        bundle["requirements"] = requirements
                    by_bundle[json.dumps(bundle, sort_keys=True)].append(
                        ("civs", civ_name)
                    )
                continue
            if table == "UnitAbilityModifiers":
                if owner in wonder_abilities and not requirements:
                    feature_name, ability_slug = wonder_abilities[owner]
                    try:
                        payload = translate(arguments, "units")
                    except (KeyError, ValueError) as error:
                        skipped.append(f"{modifier_id}: {error}")
                        payload = None
                    if payload is not None:
                        bundle = dict(payload)
                        bundle["collection"] = "all_units"
                        bundle["requirements"] = {
                            "all": [{"unit_ability": ability_slug}]
                        }
                        by_bundle[json.dumps(bundle, sort_keys=True)].append(
                            ("features", feature_name)
                        )
                for civ_name, tags in ability_owners.get(owner, ()):
                    try:
                        payload = translate(arguments, "civs")
                    except (KeyError, ValueError) as error:
                        skipped.append(f"{modifier_id}: {error}")
                        payload = None
                    if payload is None:
                        unmodelled += 1
                        continue
                    # Multiple tags on one ability mean any matching tag; a
                    # single tag joins `all` directly.
                    bundle_reqs: dict[str, list[dict[str, object]]] = {
                        group: list(items)
                        for group, items in (requirements or {}).items()
                    }
                    if len(tags) == 1:
                        bundle_reqs.setdefault("all", []).append(
                            {"unit_tag": tags[0].lower()}
                        )
                    elif len(tags) > 1:
                        if "any" in bundle_reqs:
                            skipped.append(
                                f"{modifier_id}: multiple ability tags cannot combine with TEST_ANY"
                            )
                            continue
                        bundle_reqs["any"] = [
                            {"unit_tag": tag.lower()} for tag in tags
                        ]
                    bundle = dict(payload)
                    bundle["collection"] = "player_units"
                    if bundle_reqs:
                        bundle["requirements"] = bundle_reqs
                    by_bundle[json.dumps(bundle, sort_keys=True)].append(
                        ("civs", civ_name)
                    )
                if (
                    collection in FLATTENABLE_COLLECTIONS
                    or (
                        effect_short == "ADJUST_UNIT_POST_COMBAT_YIELD"
                        and collection == "COLLECTION_UNIT_COMBAT"
                    )
                ) and not requirements:
                    for unit_name in innate_unit_owners.get(owner, ()):
                        try:
                            payload = translate(arguments, "units")
                        except (KeyError, ValueError) as error:
                            skipped.append(f"{modifier_id}: {error}")
                            payload = None
                        if payload is None:
                            unmodelled += 1
                            continue
                        by_bundle[json.dumps(payload, sort_keys=True)].append(
                            ("units", unit_name)
                        )
                continue
            for file, prefix in OWNER_FILES.get(table, ()):
                name = slug(owner, prefix)
                if file == "promotions":
                    name = PROMOTION_ALIASES.get(name, name)
                if name not in owned[file]:
                    continue
                if collection == "COLLECTION_PLAYER_UNITS" and file not in CONTEXTUAL_OWNER_FILES:
                    skipped.append(
                        f"{modifier_id}: {collection} is not a flattenable collection"
                    )
                    continue
                if requirements and file not in CONTEXTUAL_OWNER_FILES:
                    skipped.append(
                        f"{modifier_id}: {file}.{name} carries a requirement set "
                        "that static rules objects cannot evaluate"
                    )
                    continue
                try:
                    payload = translate(arguments, file)
                except (KeyError, ValueError) as error:
                    skipped.append(f"{modifier_id}: {error}")
                    payload = None
                if payload is None:
                    unmodelled += 1
                    continue
                bundle = dict(payload)
                if collection == "COLLECTION_PLAYER_UNITS":
                    bundle["collection"] = "player_units"
                if requirements:
                    bundle["requirements"] = requirements
                by_bundle[json.dumps(bundle, sort_keys=True)].append((file, name))
        if not by_bundle:
            if unmodelled:
                skipped.append(
                    f"{modifier_id}: no modelled owner whose family this effect translates for"
                )
            continue
        suffixed = len(by_bundle) > 1
        for encoded, owners in sorted(by_bundle.items()):
            bundle = json.loads(encoded)
            name = catalog_name(modifier_id)
            if suffixed:
                key_parts = sorted(bundle.get("effects", {}).keys())
                name = f"{name}__{'_'.join(key_parts)}"
            catalog[name] = bundle
            for file, obj in owners:
                wiring[file][obj].add(name)

    return (
        catalog,
        {file: {obj: sorted(names) for obj, names in sorted(objs.items())}
         for file, objs in sorted(wiring.items())},
        skipped,
    )


# Bundles written by hand for the opponent mod our live games run
# (`docs/CHEAT_SCALE.md`). No shipped row grants them, so the import neither
# checks them nor drops them.
HAND_WRITTEN = "rhai5"


def hand_written(data: Path) -> dict:
    """The committed bundles the import does not own, exactly as committed."""
    committed = json.loads((data / "modifiers.json").read_text(encoding="utf-8"))
    return {name: spec for name, spec in committed.items() if name.startswith(HAND_WRITTEN)}


def catalog_json(catalog: dict, kept: dict | None = None) -> str:
    """The catalog as the repository stores it: sorted, integral, newline-ended.

    Byte stability matters twice over. `Rules::from_values` fingerprints the
    ruleset source, and `--check-catalog` compares this text with the committed
    file, so a re-import that reorders keys would read as drift.
    """
    def plain(value):
        if isinstance(value, bool):
            return value
        if isinstance(value, (int, float)):
            return int(value) if float(value) == int(value) else value
        return value

    def canonical_spec(spec: dict) -> dict:
        out: dict = {}
        if spec.get("collection") and spec["collection"] != "player":
            out["collection"] = spec["collection"]
        if spec.get("effects"):
            out["effects"] = {
                key: plain(value) for key, value in sorted(spec["effects"].items())
            }
        for selector in SELECTOR_FIELDS:
            if spec.get(selector):
                out[selector] = {
                    key: plain(value) for key, value in sorted(spec[selector].items())
                }
        if spec.get("abilities"):
            out["abilities"] = sorted(str(item) for item in spec["abilities"])
        if spec.get("promotions"):
            out["promotions"] = sorted(str(item) for item in spec["promotions"])
        if spec.get("requirements"):
            reqs = {}
            for group in ("all", "any", "none"):
                if spec["requirements"].get(group):
                    reqs[group] = [
                        {k: plain(v) for k, v in sorted(item.items())}
                        for item in spec["requirements"][group]
                    ]
            if reqs:
                out["requirements"] = reqs
        return out

    ordered = {name: canonical_spec(spec) for name, spec in sorted(catalog.items())}
    return json.dumps({**ordered, **(kept or {})}, indent=2) + "\n"


def check_wiring(wiring: dict, data: Path, catalog: dict | None = None) -> list[str]:
    """Every imported bundle is referenced by exactly the objects the game says own it."""
    problems: list[str] = []
    declared_static: dict[str, set[str]] = collections.defaultdict(set)
    declared_contextual: dict[str, set[str]] = collections.defaultdict(set)
    files = sorted(
        {file for tables in OWNER_FILES.values() for file, _ in tables}
        | {"civs", "features", "units"}
    )
    for file in files:
        entries = json.loads((data / f"{file}.json").read_text(encoding="utf-8"))
        for name, spec in entries.items():
            if not isinstance(spec, dict):
                continue
            if spec.get("modifiers"):
                declared_static[file] |= {f"{name}\t{bundle}" for bundle in spec["modifiers"]}
            if spec.get("contextual_modifiers"):
                declared_contextual[file] |= {
                    f"{name}\t{bundle}" for bundle in spec["contextual_modifiers"]
                }
    expected_static: dict[str, set[str]] = collections.defaultdict(set)
    expected_contextual: dict[str, set[str]] = collections.defaultdict(set)
    for file, objects in wiring.items():
        for obj, names in objects.items():
            for bundle in names:
                if catalog is not None and _is_contextual_bundle(catalog.get(bundle, {})):
                    expected_contextual[file].add(f"{obj}\t{bundle}")
                else:
                    expected_static[file].add(f"{obj}\t{bundle}")
    for field, expected_map, declared_map in (
        ("modifiers", expected_static, declared_static),
        ("contextual_modifiers", expected_contextual, declared_contextual),
    ):
        for file in files:
            expected = expected_map.get(file, set())
            declared = declared_map.get(file, set())
            for missing in sorted(expected - declared):
                obj, bundle = missing.split("\t")
                problems.append(f"{file}.json: {obj} does not attach {bundle} in {field}")
            for extra in sorted(declared - expected):
                obj, bundle = extra.split("\t")
                problems.append(
                    f"{file}.json: {obj} attaches {bundle} in {field}, which no shipped row grants it"
                )
    return problems


def check_tree_effects_structural(data: Path) -> list[str]:
    """Hermetic checks on ``data/tree_effects.json`` (no game database needed).

    Guards against orphaned node keys, double-counted effects already folded
    from ``data/modifiers.json``, and non-repeatable civics that carry both
    ``civics.json:governor_title`` and ``tree_effects.json:governor_titles``.
    """
    problems: list[str] = []
    tree = json.loads((data / "tree_effects.json").read_text(encoding="utf-8"))
    catalog = json.loads((data / "modifiers.json").read_text(encoding="utf-8"))
    for section, filename in (("techs", "techs.json"), ("civics", "civics.json")):
        nodes = json.loads((data / filename).read_text(encoding="utf-8"))
        for node, effects in sorted(tree.get(section, {}).items()):
            spec = nodes.get(node)
            if spec is None:
                problems.append(f"tree_effects.json.{section}.{node}: missing from {filename}")
                continue
            folded: set[str] = set()
            for bundle_name in spec.get("modifiers", ()):
                bundle = catalog.get(bundle_name, {})
                folded.update(bundle.get("effects", {}).keys())
            for key in sorted(set(effects) & folded):
                problems.append(
                    f"tree_effects.json.{section}.{node}.{key}: duplicates imported modifier on {filename}"
                )
            if (
                section == "civics"
                and not spec.get("repeatable")
                and spec.get("governor_title", 0) > 0
                and "governor_titles" in effects
            ):
                problems.append(
                    f"tree_effects.json.civics.{node}.governor_titles: duplicates governor_title in civics.json"
                )
    return problems


def check_tree_effects_database(modifiers: Modifiers, data: Path) -> list[str]:
    """Verify modifier-backed entries of ``data/tree_effects.json`` against Civ VI."""
    problems = check_tree_effects_structural(data)
    tree = json.loads((data / "tree_effects.json").read_text(encoding="utf-8"))
    active = modifiers.active_modifier_ids()

    def expect_value(
        section: str,
        node: str,
        effect_key: str,
        modifier_id: str,
        arg_name: str,
        transform=lambda value: value,
    ) -> None:
        if modifier_id not in active:
            problems.append(f"tree_effects audit: expected active modifier {modifier_id} is missing")
            return
        expected = transform(_amount(modifiers.arguments.get(modifier_id, {}), arg_name))
        actual = tree.get(section, {}).get(node, {}).get(effect_key)
        if actual != expected:
            problems.append(
                f"tree_effects.json.{section}.{node}.{effect_key}: expected {expected} "
                f"from {modifier_id}.{arg_name}, found {actual!r}"
            )

    expect_value("techs", "mathematics", "naval_movement", "MATHEMATICS_ADJUST_SEA_MOVEMENT", "Amount")
    expect_value("techs", "printing", "diplomatic_visibility", "PRINTING_ADD_DIPLO_VISIBILITY", "Amount")
    expect_value(
        "techs",
        "printing",
        "writing_tourism_pct",
        "PRINTING_BOOST_WRITING_TOURISM",
        "ScalingFactor",
        lambda v: v - 100,
    )
    expect_value("techs", "advanced_power_cells", "unit_co2_reduction_pct", "UNIT_CO2_REDUCTION", "Amount")
    expect_value(
        "techs",
        "future_tech",
        "project_production_pct_per_completion",
        "FUTURE_TECH_PROJECT_PRODUCTION",
        "Amount",
    )
    expect_value("civics", "foreign_trade", "trade_route_capacity", "CIVIC_GRANT_ONE_TRADE_ROUTE", "Amount")
    expect_value(
        "civics",
        "the_enlightenment",
        "incoming_religious_tourism_pct",
        "CIVIC_REDUCE_RELIGIOUS_TOURISM",
        "Modifier",
        lambda v: -v,
    )
    expect_value(
        "civics",
        "future_civic",
        "governor_titles_per_completion",
        "CIVIC_GRANT_PLAYER_GOVERNOR_POINTS",
        "Delta",
    )
    expect_value(
        "civics",
        "future_civic",
        "diplomatic_favor_per_completion",
        "CIVIC_GRANT_FAVOR",
        "Amount",
    )
    for tech, effect_key, modifier_id in (
        ("advanced_ai", "gdr_anti_air_strength", "GDR_AA_DEFENSE_UPGRADE"),
        ("advanced_power_cells", "gdr_ranged_vs_district", "GDR_SIEGE_LASER_UPGRADE"),
        ("cybernetics", "gdr_movement", "GDR_BONUS_MOVEMENT_UPGRADE"),
        ("smart_materials", "gdr_armor", "GDR_ARMOR_UPGRADE"),
    ):
        owners = modifiers.owners.get(modifier_id, [])
        expected_tech = f"TECH_{tech.upper()}"
        if modifier_id not in active or expected_tech not in owners:
            problems.append(
                f"tree_effects audit: {modifier_id} is not attached to {expected_tech}"
            )
        elif effect_key not in tree.get("techs", {}).get(tech, {}):
            problems.append(
                f"tree_effects.json.techs.{tech}.{effect_key}: missing for {modifier_id}"
            )
    return problems


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--civ6", help="path to the Civilization VI install")
    parser.add_argument(
        "--cache",
        nargs="?",
        const=True,
        help="read the compiled gameplay database the game leaves in its Cache "
        "directory instead of an install; give a path or let it be found",
    )
    parser.add_argument("--json", help="write the full census here")
    parser.add_argument("--out", help="write the markdown report here instead of stdout")
    parser.add_argument("--limit", type=int, default=40, help="rows in the backlog table")
    parser.add_argument("--effect", help="print every modifier using this effect and stop")
    parser.add_argument(
        "--sweep",
        help="print every entry of a data file beside the game's own wording",
    )
    parser.add_argument(
        "--describe",
        help="print the shipped descriptions matching this tag fragment, "
        "Gathering Storm wording first, and stop",
    )
    parser.add_argument(
        "--emit-catalog",
        nargs="?",
        const=str(REPO / "data" / "modifiers.json"),
        help="translate every shipped row of a declared effect into "
        "data/modifiers.json and print the wiring it implies",
    )
    parser.add_argument(
        "--check-catalog",
        action="store_true",
        help="re-derive the catalog and its wiring from the database and fail "
        "on any drift from the committed ruleset",
    )
    parser.add_argument(
        "--max-unmodelled",
        type=int,
        default=None,
        help="exit 1 when unmodelled+partial rows exceed this ratchet",
    )
    args = parser.parse_args()

    if args.cache:
        install = find_cache(None if args.cache is True else args.cache)
        modifiers = load_cache(install)
    else:
        install = find_install(args.civ6)
        modifiers = load(install)

    if args.sweep:
        if args.cache:
            raise SystemExit(
                "--sweep needs an install: it prints the game's own wording "
                "beside each entry, and the cache has no localised text"
            )
        # Every entry of one CIVVIS data file beside the wording the game
        # shows for it. Descriptions state clauses the effect rows only imply,
        # which is how the Lumber Mill's Mercantilism gate and four wrong
        # policy cards turned up; the rows remain the authority on magnitude.
        prefixes = {
            "improvements": "LOC_IMPROVEMENT_",
            "buildings": "LOC_BUILDING_",
            "policies": "LOC_POLICY_",
            "districts": "LOC_DISTRICT_",
            "units": "LOC_UNIT_",
            "wonders": "LOC_BUILDING_",
        }
        prefix = prefixes.get(args.sweep)
        if prefix is None:
            print(f"unknown sweep {args.sweep}; try {sorted(prefixes)}", file=sys.stderr)
            return 1
        ours = json.loads(
            (REPO / "data" / f"{args.sweep}.json").read_text(encoding="utf-8")
        )
        described = {tag: text for tag, text in shipped_text(install, prefix)}
        for name in sorted(ours):
            tag = f"{prefix}{name.upper()}"
            text = described.get(f"{tag}_EXPANSION2_DESCRIPTION") or described.get(
                f"{tag}_DESCRIPTION"
            )
            if not text:
                continue
            text = re.sub(r"\[ICON_\w+\]", "", text).replace("[NEWLINE]", " ")
            print(f"### {name}")
            print(f"    {' '.join(text.split())}")
            print(f"    civvis: {json.dumps(ours[name])[:300]}")
        return 0

    if args.describe:
        if args.cache:
            # The compiled gameplay database carries the rules tables and not
            # the localised text, which lives in a separate localization
            # database. Say so rather than printing nothing and reading as
            # "no descriptions match".
            raise SystemExit(
                "--describe needs an install: the compiled gameplay database "
                "has no localised text"
            )
        for tag, text in shipped_text(install, args.describe):
            marker = "GS  " if "EXPANSION2" in tag else "base"
            print(f"{marker} {tag}")
            print(f"     {text}")
        return 0

    if args.emit_catalog or args.check_catalog:
        data = REPO / "data"
        catalog, wiring, skipped = build_catalog(modifiers, data)
        text = catalog_json(catalog, hand_written(data))
        problems = check_wiring(wiring, data, catalog=catalog)
        if args.check_catalog:
            committed = (data / "modifiers.json").read_text(encoding="utf-8")
            if committed != text:
                problems.insert(
                    0,
                    "data/modifiers.json differs from the database; "
                    "rerun --emit-catalog",
                )
            problems.extend(check_tree_effects_database(modifiers, data))
            for problem in problems:
                print(f"FAIL: {problem}", file=sys.stderr)
            imported_effects = {
                modifiers.resolve(name.split("__", 1)[0].upper())[0]
                for name in catalog
                if name.split("__", 1)[0].upper() in modifiers.rows
            }
            print(
                f"{len(catalog)} bundles over {len(imported_effects)} effects, "
                f"{sum(len(objects) for objects in wiring.values())} wired objects",
                file=sys.stderr,
            )
            return 1 if problems else 0
        Path(args.emit_catalog).write_text(text, encoding="utf-8")
        print(f"# {len(catalog)} bundles written to {args.emit_catalog}")
        print("#\n# wiring: each object below needs this `modifiers` list")
        for file, objects in wiring.items():
            for obj, names in objects.items():
                print(f"{file}.json  {obj}  {json.dumps(names)}")
        if skipped:
            print("#\n# refused rows of declared effects:")
            for reason in skipped:
                print(f"#   {reason}")
        for problem in problems:
            print(f"# WIRING TODO: {problem}")
        return 0

    if args.effect:
        wanted = args.effect if args.effect.startswith("EFFECT_") else f"EFFECT_{args.effect}"
        for modifier_id in sorted(modifiers.active_modifier_ids()):
            effect, collection = modifiers.resolve(modifier_id)
            if effect != wanted:
                continue
            arguments = modifiers.arguments.get(modifier_id, {})
            attached = modifiers.attachments.get(modifier_id) or ["(nested modifier)"]
            objects = list(modifiers.owners.get(modifier_id) or [])
            objects += [""] * (len(attached) - len(objects))
            owners = ", ".join(
                f"{table}:{obj}" if obj else table
                for table, obj in dict.fromkeys(zip(attached, objects))
            )
            print(f"{modifier_id}\n    {collection}  {owners}\n    {arguments}")
            if condition := modifiers.condition(modifier_id):
                print(f"    when {condition}")
        return 0

    entries = census(modifiers)
    text = report(entries, modifiers, install, args.limit)
    if args.out:
        Path(args.out).write_text(text + "\n", encoding="utf-8")
    else:
        print(text)
    if args.json:
        Path(args.json).write_text(json.dumps(entries, indent=2), encoding="utf-8")

    open_rows = sum(
        entry["rows"] for entry in entries if entry["status"] in ("unmodelled", "partial")
    )
    print(f"\n{open_rows} modifier rows unmodelled or partial", file=sys.stderr)
    if args.max_unmodelled is not None and open_rows > args.max_unmodelled:
        print(
            f"FAIL: {open_rows} exceeds the ratchet of {args.max_unmodelled}",
            file=sys.stderr,
        )
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
