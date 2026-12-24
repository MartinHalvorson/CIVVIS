# turns 15-60 with a recorded district order: which districts does each goal order on the same boards, and by which step?
import json,os,subprocess,shutil,collections,re,sys,time
SC=os.getcwd()+'/'; H=os.path.expanduser('~/civvis-civ6-runs/hotseat/'); B=SC+'orders_hg2'
force=[t for l in open('/Users/civvis/CIVVIS/deploy/live-force-on.txt') for t in l.split('#')[0].replace(',',' ').split()]
rows=[]; own=[]; used=collections.defaultdict(set)
fam=lambda v:{'DISTRICT_SEOWON':'CAMPUS','DISTRICT_OBSERVATORY':'CAMPUS','DISTRICT_SUGUBA':'COMMERCIAL_HUB','DISTRICT_HANSA':'INDUSTRIAL_ZONE','DISTRICT_ACROPOLIS':'THEATER','DISTRICT_LAVRA':'HOLY_SITE','DISTRICT_HIPPODROME':'ENTERTAINMENT_COMPLEX','DISTRICT_STREET_CARNIVAL':'ENTERTAINMENT_COMPLEX','DISTRICT_ROYAL_NAVY_DOCKYARD':'HARBOR','DISTRICT_COTHON':'HARBOR','DISTRICT_OPPIDUM':'INDUSTRIAL_ZONE','DISTRICT_IKANDA':'ENCAMPMENT','DISTRICT_THANH':'ENCAMPMENT'}.get(v,v[9:])
for r in('124449','165033'):
    for s in('p1','p3','p5'):
        d=H+'single-20261224T%sZ/single-20261224T%sZ-%s/'%(r,r,s); want={}
        for l in open(d+'decisions.jsonl',errors='ignore'):
            if 'DISTRICT_' not in l: continue
            try: e=json.loads(l)
            except Exception: continue
            D=e.get('decision') or {}; t=e.get('turn') or D.get('turn'); fr=D.get('frame') or e.get('frame') or 0
            if not 15<=t<=60 or fr: continue
            for o in e.get('orders') or D.get('orders') or []:
                if o.get('kind')=='produce' and str(o.get('verb')).startswith('DISTRICT_'): want.setdefault(t,{})[o['subject']]=fam(o['verb'])
        for t in sorted(want):
            q=SC+'wg'; shutil.rmtree(q,ignore_errors=True); os.makedirs(q); st=None
            for n in os.listdir(d):
                if n!='events.jsonl': os.symlink(d+n,q+'/'+n)
            with open(q+'/events.jsonl','w') as w:
                for l in open(d+'events.jsonl',errors='ignore'):
                    w.write(l)
                    if '"kind":"state"' in l:
                        e=json.loads(l)
                        if e['turn']==t and not e.get('frame'): st=e; break
            if st is None: continue
            got={}
            for g in('civvis','diplomatic','science'):
                cmd=['nice','-n','15',B,'--mirror',q,'--turn',str(t),'--players','6','--explain']+['--victory',g]
                for x in force: cmd+=['--with',x]
                used[g].add(cmd[cmd.index('--victory')+1])
                p=subprocess.run(cmd,capture_output=True,text=True,timeout=300)
                try: o=json.loads([l for l in p.stdout.splitlines() if l.startswith('{')][-1])['orders']
                except Exception as x: print('failed',r,s,t,g,p.stderr[-150:]); continue
                got[g]={x['subject']:(fam(x['verb']) if str(x['verb']).startswith('DISTRICT_') else str(x['verb']).split('_')[0].lower()+':'+'_'.join(str(x['verb']).split('_')[1:])) for x in o if x.get('kind')=='produce'}
            C={c['id']:c for c in st['cities']}
            for c,v in want[t].items():
                k=C.get(c) or {}; rows.append((r[:4]+s,t,c,v,got.get('diplomatic',{}).get(c,'(none)'),got.get('science',{}).get(c,'(none)'),got.get('civvis',{}).get(c,'(none)'),{a:b for a,b in k.items() if 'amen' in a.lower()},k.get('pop') or k.get('population'),[x for x in (k.get('districts') or [])]))
            own.append((r[:4]+s,t,got))
            shutil.rmtree(q,ignore_errors=True)
json.dump([rows,own],open('goal4.json','w'))
print(len(rows),'recorded district orders')
for name,i in(('civvis, as launched',6),('diplomatic replay',4),('science replay',5)):
    M=collections.defaultdict(collections.Counter)
    for x in rows: M[x[3]][x[i]]+=1
    print('==',name,'gives the recorded city the recorded district:',sum(x[3]==x[i] for x in rows),'of',len(rows))
    for k in('COMMERCIAL_HUB','ENTERTAINMENT_COMPLEX','CAMPUS','INDUSTRIAL_ZONE'): print('   recorded',k,sum(M[k].values()),'->',M[k].most_common(7))
for g in('civvis','diplomatic','science'):
    F=collections.defaultdict(set); first={}
    for se,t,got in own:
        for c,v in got.get(g,{}).items():
            if ':' not in v: F[v].add((se,c)); first.setdefault((se,c),(t,v))
    print(g,'distinct cities asking for',{k:len(v) for k,v in sorted(F.items(),key=lambda z:-len(z[1]))}); print('   first district asked for by each city',collections.Counter(v for t,v in first.values()).most_common())
print(rows[0][:7])

print('goals really passed',dict(used))
same=sum(g['civvis']==g['science'] for _,_,g in own if len(g)==3); print('turns where civvis and science give identical builds',same,'of',len(own))
