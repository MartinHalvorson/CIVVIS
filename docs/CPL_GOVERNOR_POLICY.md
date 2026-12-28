# A stricter Amani rule for private AI practice

The [Premier rule](CPL_GOVERNORS.md) allows Amani to serve in a
city-state. Leaving voluntarily and losing suzerainty as a result
blocks a return for five turns. Ordinary [RHAI practice](CPL_MATCHES.md)
keeps that rule and reports possible violations. The game can complete an
AI assignment before the observer sees it.

For a separate experiment, both teams can agree to post Amani only in
their own cities. This removes otherwise legal diplomatic options,
including the two Envoys she would supply. It can affect leaders and
strategies differently. Keep these games in their own results. They
cannot establish performance with ordinary Premier rules.

To play a private pair in an available [lab profile](CIV6_LAB.md), use
a fresh fixture name and your reserved profile number.

```sh
python3 tools/civ6_cpl_match.py ExampleDomestic01 --home "$LAB_HOME" \
  --pair --domestic-amani --immediate-gold
```

Only `--domestic-amani` changes governor placement. It disables
`Governors.AssignCityState` for the Ambassador in the isolated match
database. Both games and all eight seats get the same change.
Ibrahim and Fire Is Born retain city-state eligibility.
Omitting this option keeps Amani eligible too. The separate
`--immediate-gold` option limits both teams to lump sums.

Check `requested.DomesticAmani`, `observed.amani_city_states` and
`inputs.database.amani_policy` in each restricted arm. The expected
values are `true`, `"0"` and `"domestic"`. The pair also carries
`amani_policy`. An assignment callback or turn snapshot showing
Amani serving elsewhere under this restriction requires review.
Keep every other [conduct check](CPL_CONDUCT.md), including the
ordinary Amani return check.
