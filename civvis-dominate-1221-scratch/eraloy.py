# are Loyalty misses the turns whose forecast opened a false era?
import json,glob,subprocess,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
T=collections.defaultdict(list)
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    cd={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l: e=json.loads(l); cd[e['turn']]=(e.get('era_countdown'),e['world_era'])
    d=json.loads(subprocess.run([S+'live_divergence-rw',f],capture_output=True,text=True).stdout)
    for k in('city_loyalty','city_culture','city_science','city_production','city_gold','city_faith','favor','tourism'):
        for q in (d['subsystems'].get(k) or {}).get('pairs',[]):
            c=cd.get(q['turn']-1)
            if c is None: continue
            T[(k,'false era' if q['turn']>=31 and (c[0] is None or c[0]<0) and c[1]<8 else 'other')].append(abs(q['sim']-q['live']))
for k,v in sorted(T.items()): print(k,len(v),'mean miss',round(sum(v)/len(v),3),'exact',round(sum(x<.05 for x in v)/len(v),3))
