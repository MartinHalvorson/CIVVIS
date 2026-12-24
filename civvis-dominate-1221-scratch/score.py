# score.py LOGDIR RUNDIR: the host's score log beside readings of each seat's state
import json,glob,csv,collections,sys
G,R=sys.argv[1:3]; P={}
for r in csv.reader(open(G+'/Game_PlayerScores.csv',errors='ignore')):
    r=[x.strip() for x in r]
    if r[0].isdigit() and int(r[1])<6: P[int(r[0]),int(r[1])]=[int(x) for x in r[2:9]]+[int(r[-1])]
import itertools
rel=collections.Counter(); emp=collections.Counter(); first=True; gp=collections.Counter(); D=[]
for p in '12345':
    f=glob.glob(R+'/*-p%s/events.jsonl'%p)[0]; seen=set(); prev=None
    for l in open(f,errors='ignore'):
        if '"kind":"state"' not in l: continue
        try: s=json.loads(l,strict=False)
        except: continue
        t=s['turn']
        if s.get('frame') or t in seen or (t,int(p)) not in P: continue
        seen.add(t); h=P[t,int(p)]; c=s['cities']
        if first and t>45:
            first=False; print(json.dumps(c[0].get('districts'))[:700]); print(json.dumps(c[0].get('buildings'))[:500]); print([k for k in c[0] if 'dist' in k or 'build' in k or 'wonder' in k])
        b=len(s.get('religion_beliefs') or []) if s.get('founded_religion') else 0
        own=sum(x.get('religion')==s.get('founded_religion') for x in c) if b else 0; foreign=(s.get('cities_following_religion') or 0)-own
        if b: rel[h[4]-(5*b+2*foreign)]+=1
        elif h[4]: rel['score without a religion',h[4]]+=1
        D.append((p,t,h[2],c))
print('religion score minus (5 x beliefs + 2 x foreign cities):',rel.most_common(12))
json.dump(D,open('/private/tmp/claude-501/s/719078241382/scratchpad/scoreD.json','w'))
