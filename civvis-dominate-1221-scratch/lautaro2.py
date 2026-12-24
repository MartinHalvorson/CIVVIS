import json,glob
d=glob.glob('logs/*20261222T130308*')[0]; last=None
for l in open(d+'/events.jsonl',errors='replace'):
    if '"favor_sources"' not in l: continue
    e=json.loads(l)
    if e.get('frame') or e['turn']==last: continue
    last=t=e['turn']
    if t in(31,32,67,68,69,70):
        print(t,[(c['name'],c['pop'],c.get('loyalty'),c.get('loyalty_per_turn'),c.get('amenities'),c.get('amenities_needed'),c.get('is_capital')) for c in e['cities']], 'gold age',e['golden_age'],e['dark_age'],'policies',e.get('policies'))
