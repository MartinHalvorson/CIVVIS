from runner import *
assert (d/'equivalence.ok').read_text().strip()==sha()
groups={'science':'ranked no_campus-claims-the-free-slot-2 noRanked city-target-meets-the-map no_campus-before-the-army-2+campus-claims-the-free-slot-2 chase-every-boost rotation science-multiplier-payoff no_chemistry-before-the-rocket no_rocketry-before-the-landing seat_policy-deck-hysteresis'.split(),
        'culture':'ranked culture-cold-war-window noRanked no_campus-claims-the-free-slot-2 legacyArts rotation culturePair lane-culture-spending culture-denial-heist seat_culture-seat-monuments-2 band-plays-the-stage-at-hand seat_policy-deck-hysteresis'.split()}
for i in range(0,48,12):
 seq=sorted(((idx,l,t) for l,arms in groups.items()for idx,t in enumerate(arms)))
 if i:random.Random(4543123+i).shuffle(seq)
 for idx,l,t in seq:simulate(l,t,'pilot',121288000+i,12,int((d/'focused.jobs').read_text()))
