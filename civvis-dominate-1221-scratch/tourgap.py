import json,glob,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
BIN=sys.argv[1]; R=sys.argv[2:]
def run(r):
    f=glob.glob(S+'logs/*%s/events.jsonl'%r)[0]
    d=json.loads(subprocess.run([S+BIN,f],capture_output=True,text=True).stdout)
    P={q['turn']:(q['live'],q['sim']) for q in d['subsystems']['tourism']['pairs']}
    st={}; seen=-1
    for l in open(f):
        if '"favor_sources"' in l:
            e=json.loads(l)
            if e['turn']==seen: continue
            seen=e['turn']; D=[x['type'][9:] for c in e['cities'] for x in c['districts'] if x['complete']]
            adj=sum((x.get('culture_adjacency') or 0) for c in e['cities'] for x in c['districts'])
            st[seen]=(len(e['cities']),len(D),sum(1 for x in D if x not in('CITY_CENTER','AQUEDUCT','NEIGHBORHOOD','CANAL','DAM','SPACEPORT','BATH','WONDER')),D.count('THEATER')+D.count('ACROPOLIS'),D.count('CAMPUS'),D.count('INDUSTRIAL_ZONE'),sum(len(c.get('wonders') or []) for c in e['cities']),'TECH_FLIGHT' in e['techs'],'TECH_CASTLES' in e['techs'],adj)
    return r,P,st
with ThreadPoolExecutor(4) as ex:
    for r,P,st in ex.map(run,R):
        print('==',r,'(turn live sim gap | cities districts specialty theater campus iz wonders flight castles)')
        last=None
        for t in sorted(P):
            l,s=P[t]; g=round(l-s,1)
            if g!=last and (l or s): print(t,l,round(s,1),g,'|',*st.get(t,()))
            last=g
