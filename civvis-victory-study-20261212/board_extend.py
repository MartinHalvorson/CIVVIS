from package_study import *
p=d/'boards.py'
text=p.read_text()
assert len(list((d/'boards').glob('*.json')))==73 and all(read(f)[-1].get('done') for f in (d/'boards').glob('*.json'))
both='ranked noRanked rotation no_campus-claims-the-free-slot-2 swap_campus-claims-the-free-slot no_deterrence-trusts-a-friend'
science='no_engineering-for-capped-fresh-water plus_boost-unlock-research+one-capped-city-calls-engineering+first-launch-keeps-research boost-unlock-research one-capped-city-calls-engineering plus_boost-unlock-research+one-capped-city-calls-engineering spaceport-surplus-veto every-pad-holds-its-queue city-target-meets-the-map chase-every-boost science-multiplier-payoff no_campus-before-the-army-2+campus-claims-the-free-slot-2'
culture='swap_parity-upgrades-before-it-buys-3 legacyArts culturePair lane-culture-spending'
extension=''
for lane,x in [('science',science),('culture',culture)]:
 combo=both+' '+x
 for name in combo.split():assert(d/'arms'/lane/name/'arm.json').exists(),(lane,name)
 extension+=f"groups['{lane}'].extend('{combo}'.split())\n"
if extension not in text:
 assert text.count('sha_cache=None')==1
 p.write_text(text.replace('sha_cache=None',extension+'sha_cache=None'))
from boards import get_profiles
for l in ('science','culture'):
 names=get_profiles(l)
 assert len(names)==len(set(names))
 print('board lists',l,len(names))
