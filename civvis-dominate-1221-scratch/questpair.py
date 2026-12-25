# questpair.py: each quest roll beside the quests the five recorded players got that turn
import re,collections,glob,json,os
G='/private/tmp/claude-501/s/585736061122/scratchpad/games/'; H=os.path.expanduser('~/civvis-civ6-runs/hotseat/')
KW={'class type for Recruit':'RECRUIT','district type for Zone':'ZONE','unit type for Train':'TRAIN'}
for g,run in(('races1','single-20261224T214233Z'),('races2','single-20261224T225040Z')):
    rolls=collections.defaultdict(list)
    for l in open(G+g+'/RandCalls.csv',errors='ignore'):
        c=l.rstrip('\n').split(', ')
        if len(c)>5:
            for a,k in KW.items():
                if a in c[5]: rolls[k,int(c[0])].append((int(c[1]),int(c[2])))
    got=collections.defaultdict(list)
    for p in range(1,6):
        old=None
        for f in glob.glob(H+f'{run}/{run}-p{p}/events.jsonl'):
            for l in open(f,errors='ignore'):
                if '"kind":"state"' not in l: continue
                e=json.loads(l,strict=False); now={}
                for m in e.get('minors',e.get('city_states',[])) or []:
                    for q in m.get('quests') or []: now[(m.get('player',m.get('id')),q.get('type'),q.get('target'))]=1
                if old is not None:
                    for k in now:
                        if k not in old: got[(k[1] or '')[6:].split('_')[0],e['turn']].append((p,re.sub('UNIT_|DISTRICT_|GREAT_PERSON_CLASS_','',str(k[2]))))
                old=now
    for k in ('RECRUIT','ZONE','TRAIN'):
        print('==',g,k)
        for t in sorted({t for q,t in rolls if q==k}): print('  t%d'%t,rolls[k,t],'->',got.get((k,t),[]),'next',got.get((k,t+1),[]))
