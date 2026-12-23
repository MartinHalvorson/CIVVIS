import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
# minor type from the game's own tables
import sqlite3,os
db=os.path.expanduser("~/Library/Application Support/Sid Meier's Civilization VI/Firaxis Games/Sid Meier's Civilization VI/Cache/DebugGameplay.sqlite")
q=sqlite3.connect('file:'+db+'?mode=ro',uri=True)
ty={a:b for a,b in q.execute("select CivilizationType, l.InheritFrom from CivilizationLeaders c join Leaders l using(LeaderType) where l.InheritFrom like 'LEADER_MINOR_CIV%'")}
T1={'LEADER_MINOR_CIV_SCIENTIFIC':'UNIVERSITY','LEADER_MINOR_CIV_CULTURAL':'MUSEUM_ART MUSEUM_ARTIFACT','LEADER_MINOR_CIV_RELIGIOUS':'TEMPLE','LEADER_MINOR_CIV_TRADE':'BANK SHIPYARD','LEADER_MINOR_CIV_INDUSTRIAL':'FACTORY','LEADER_MINOR_CIV_MILITARISTIC':'ARMORY'}
T2={'LEADER_MINOR_CIV_SCIENTIFIC':'RESEARCH_LAB','LEADER_MINOR_CIV_CULTURAL':'BROADCAST_CENTER','LEADER_MINOR_CIV_RELIGIOUS':'CATHEDRAL GURDWARA MEETING_HOUSE MOSQUE PAGODA SYNAGOGUE WAT STUPA DAR_E_MEHR','LEADER_MINOR_CIV_TRADE':'STOCK_EXCHANGE SEAPORT','LEADER_MINOR_CIV_INDUSTRIAL':'COAL_POWER_PLANT FOSSIL_FUEL_POWER_PLANT POWER_PLANT','LEADER_MINOR_CIV_MILITARISTIC':'MILITARY_ACADEMY'}
c=collections.Counter(); ex=[]; per=collections.Counter()
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    r=f.split('/')[-2][-22:]; rows={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l: e=json.loads(l); rows[e['turn']]=e
    for t,e in sorted(rows.items()):
        free=e.get('envoys_free') or 0
        if not free: continue
        B=collections.Counter(b[9:] for ci in e['cities'] for b in ci['buildings']); hit=set()
        for m in e.get('minors') or []:
            if not m.get('can_send_envoy') or m.get('at_war'): continue
            mine=m.get('envoys') or 0; k=ty.get(m['civ']); 
            if mine==0: hit.add('first'); ex.append((r,t,free,m['civ'][13:],'first'))
            elif mine<3<=mine+free:
                n=sum(B[b] for b in T1.get(k,'').split()); hit.add('three, pays' if n else 'three, no building')
                if n: ex.append((r,t,free,m['civ'][13:],'three',mine,n))
            elif 3<=mine<6<=mine+free:
                n=sum(B[b] for b in T2.get(k,'').split()); hit.add('six, pays' if n else 'six, no building')
                if n: ex.append((r,t,free,m['civ'][13:],'six',mine,n))
        for h in hit: c[h]+=1
        if any('pays' in h or h=='first' for h in hit): per[r]+=1
print(len(ty),dict(c)); print(sum(per.values()),len(per),per.most_common(12)); [print(*x) for x in ex[::max(1,len(ex)//26)]]
