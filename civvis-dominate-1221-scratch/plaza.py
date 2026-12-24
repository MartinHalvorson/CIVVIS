import json,glob,os,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
rows=[]
for d in sorted(glob.glob(S+'civvis-*')):
    g=os.path.basename(d)[7:]; last=None; p=d+'/decisions.jsonl'; o1=None; s=json.load(open(d+'/summary.json')); f=None; have=None; n=0; b=collections.OrderedDict(); ncity={}
    if os.path.exists(p):
        for l in open(p,errors='replace'):
            if 'DISTRICT_GOVERNMENT' not in l: continue
            e=json.loads(l)
            if o1 is None and any(o['kind'].startswith('produce') and str(o['verb']).startswith('DISTRICT_GOVERNMENT') for o in e['orders']): o1=int(e['decision']['turn'])
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last: continue
        last=t=e['turn']; ncity[t]=len(e['cities'])
        for c in e['cities']:
            if any(x['t']=='DISTRICT_GOVERNMENT' for x in c.get('buildable') or []): f=f or t; n+=1
            if any(x.get('type')=='DISTRICT_GOVERNMENT' and x.get('built',True) for x in c['districts']): have=have or t
            for q in c['buildings']:
                if q.startswith('BUILDING_GOV_'): b.setdefault(q[13:],t)
    rows.append((s.get('victory_target'),g[:19],'end',last,'offered',f,'ordered',o1,'stands',have,'cities@offer',ncity.get(f),dict(b)))
rows.sort(key=lambda r:(str(r[0]),str(r[7])))
for r in rows: print(*r)
