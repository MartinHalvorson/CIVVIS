# what cities hold: real computer seats against simulated ones. have.py SIMLOG RUN,RUN…
import json,glob,os,sys,collections,statistics as st
H=os.path.expanduser('~/civvis-civ6-runs/hotseat/'); T=(20,40,60,80,100)
L=collections.defaultdict(list); S=collections.defaultdict(list)
def norm(k):
    k=k.lower()
    for a in ('building_','district_','policy_','government_','greatworkobject_'):
        if k.startswith(a): k=k[len(a):]
    return {'campus':'campus','theater':'theater_square','amphitheater':'amphitheater','museum_art':'art_museum','museum_artifact':'archaeological_museum','holy_site':'holy_site','entertainment_complex':'entertainment_complex','water_entertainment_complex':'water_park','castle':'medieval_walls','star_fort':'renaissance_walls','walls':'walls','broadcast_center':'broadcast_center','diplomatic_quarter':'diplomatic_quarter','government':'government_plaza'}.get(k,k)
for run in sys.argv[2].split(','):
    for f in sorted(glob.glob(H+run+'/*-p*/events.jsonl')):
        if os.path.getsize(f)<5e6: continue
        done=set()
        for l in open(f,errors='ignore'):
            if '"kind":"state"' not in l or not any('"turn":%d,'%t in l for t in T if t not in done): continue
            e=json.loads(l,strict=False); t=e['turn']
            if e.get('frame') or t not in T or t in done or not e.get('cities'): continue
            done.add(t); h=collections.Counter()
            for c in e['cities']:
                for b in c['buildings']: h['b:'+norm(b)]+=1
                for d in c['districts']:
                    if d.get('complete'): h['d:'+norm(d['type'])]+=1
                for w in c.get('wonders') or []: h['w:'+norm(w['type'])]+=1; h['b:'+norm(w['type'])]-=1
                for g in c.get('great_works') or []: h['g:works']+=1
            y=lambda k:sum(c['yields'].get(k,0) for c in e['cities'])
            L[t].append(dict(cities=len(e['cities']),pop=sum(c['pop'] for c in e['cities']),culture=y('culture'),have=h,policies=[norm(p) for p in e['policies']],government=norm(str(e['government']))))
for l in open(sys.argv[1],errors='ignore'):
    if l.startswith('HAVE '):
        e=json.loads(l[5:]); h=collections.Counter(e['have']); h['g:works']=sum(v for k,v in h.items() if k.startswith('g:')); e['have']=h; e['policies']=[norm(p) for p in e['policies']]; S[e['turn']].append(e)
for t in (int(x) for x in (sys.argv[3] if len(sys.argv)>3 else '60,80').split(',')):
    A,B=L[t],S[t]; print('== t%d live %d seats, simulated %d; cities %.1f / %.1f, people %.1f / %.1f, culture %.0f / %.0f'%(t,len(A),len(B),*[st.mean(x[k] for x in X) for k in ('cities','pop','culture') for X in (A,B)]))
    ks=set(k for x in A+B for k in x['have']); ca,cb=sum(x['cities'] for x in A),sum(x['cities'] for x in B)
    R=[(k,sum(x['have'][k] for x in A)/ca,sum(x['have'][k] for x in B)/cb) for k in ks]
    for p,n in (('d:','districts'),('b:','buildings'),('g:works','works')):
        print('  %s a city, live / sim:'%n,', '.join('%s %.2f/%.2f'%(k[2:],a,b) for k,a,b in sorted(R,key=lambda r:-max(r[1:])) if k.startswith(p) and max(a,b)>=0.06))
    print('  wonders a seat:',', '.join('%s %.1f/%.1f'%(k[2:],a*ca/len(A),b*cb/len(B)) for k,a,b in sorted(R,key=lambda r:-max(r[1:])) if k.startswith('w:'))[:700])
    pol=collections.Counter(p for x in A for p in x['policies']); qol=collections.Counter(p for x in B for p in x['policies'])
    print('  policies, share of seats:',', '.join('%s %.0f/%.0f'%(p,100*pol[p]/len(A),100*qol[p]/len(B)) for p in sorted(set(pol)|set(qol),key=lambda p:-max(pol[p]/len(A),qol[p]/len(B))) if max(pol[p]/len(A),qol[p]/len(B))>=.2))
    print('  governments',{k:round(v/len(A),2) for k,v in collections.Counter(x['government'] for x in A).items()},{k:round(v/len(B),2) for k,v in collections.Counter(str(x['government']) for x in B).items()})
