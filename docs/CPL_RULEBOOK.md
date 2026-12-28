# Check the Premier rulebook

The [Civ Premier League Season 6 rulebook](https://docs.google.com/document/d/1G4CEnAM3qLMDKWBM_rNCj13OM_JgxmLDoYFZbcNdoVM/)
is the reference for this 4v4 practice format. The reviewed revision is
October 2, 2026. Check it before a new series and again before reporting
results. A match here covers the public written rules in that document.
Later organizer decisions, the running mod versions, game behavior and
other CPL formats still need separate checks.

```sh
python3 tools/civ6_cpl_reference.py current
```

For a repeatable offline review, keep the public document's plain-text
export alongside the private trial records. Supply its path in place of
`current`. Add `--rulebook current` or `--rulebook /path/to/premier.txt`
to the [qualification command](CPL_QUALIFICATION.md). The receipt records
the source, revision and exact export hash. An omitted check reports
`checked: false`. A local copy cannot show whether CPL has since updated
the document.

Only `current` fetches the public document. The checker never sends match
files. It compares all 18 sections in order, ignoring the byte-order mark,
Unicode composition and whitespace layout. A timeout, an unexpected title,
a changed heading or changed wording stops the requested check. Changed
wording names the sections to review.

## Review changes

1. Verify the season and document with CPL. Check the flagged sections in
   context, including cross-references and attached mod requirements.
2. Update [the comparison](COMPETITIVE.md), affected settings, conduct
   checks and tests. Keep the previous reference with past trial receipts.
3. Inspect the normalized section digests from
   [the checker](../tools/civ6_cpl_reference.py) with `summarize`.
   If headings changed, check their order before computing the new digests.
   Change the reviewed revision and digests together in the reviewed patch.
4. Rerun the check on both the archived export and the current document.
   Requalify the private stack before beginning a new comparison.
