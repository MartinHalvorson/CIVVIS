# what happened to each soldier a real computer seat lost: last state seen, orders to it that turn, events naming it. whylost.py RUN,RUN [N examples]
import json,glob,os,re,sys,collections
H=os.path.expanduser('~/civvis-civ6-runs/hotseat/')
CIV={'SETTLER','BUILDER','TRADER','SPY','ARCHAEOLOGIST','NATURALIST','ROCK_BAND','MISSIONARY','APOSTLE','INQUISITOR','GURU','WARRIOR_MONK'}
why=collections.Counter(); hpb=collections.Counter(); ex=[]; near=collections.Counter(); N=int(sys.argv[2]) if len(sys.argv)>2 else 8
for run in sys.argv[1].split(','):
    for f in sorted(glob.glob(H+run+'/*-p*/events.jsonl')):
        if os.path.getsize(f)<5e6: continue
        last={}; recent=collections.deque(maxlen=400); warnow=[]
        for l in open(f,errors='ignore'):
            if '"kind":"state"' in l:
                try: e=json.loads(l,strict=False)
                except Exception: continue
                if e.get('kind')!='state' or e.get('frame'): continue
                for u in e.get('units') or []: last[u['id']]=(e['turn'],u)
                warnow=[r.get('player') for r in e.get('rivals') or [] if r.get('at_war')]
                continue
            if '"kind":"unit_lost"' in l:
                e=json.loads(l,strict=False); k=(e.get('unit_kind') or '?').replace('UNIT_','')
                if e['turn']>100 or k in CIV or k.startswith('GREAT_'): continue
                uid=e['unit']; s=last.get(uid); hp=s[1]['hp'] if s else None
                hpb['unseen' if hp is None else 'full' if hp>=100 else '60-99' if hp>=60 else '<60']+=1
                names=[]
                for r in recent:
                    if str(uid) in r:
                        m=re.search(r'"kind":"([a-z_]+)"',r); o=re.search(r'"(?:op|order|operation|command|action|verb)":"([A-Za-z_ ]+)"',r)
                        names.append((m.group(1) if m else '?')+(':'+o.group(1) if o else ''))
                sig=','.join(sorted(set(names)))[:140]; why[sig]+=1
                ex.append((os.path.basename(os.path.dirname(f))[-12:],e['turn'],k,uid,hp,warnow,[r[:260] for r in recent if str(uid) in r][-3:]))
                continue
            recent.append(l)
print('last hp',dict(hpb)); 
for k,v in why.most_common(25): print(v,k)
import random; random.seed(3)
for x in random.sample([e for e in ex if e[1]>60],N): print(x[:6]); [print('     ',r) for r in x[6]]
