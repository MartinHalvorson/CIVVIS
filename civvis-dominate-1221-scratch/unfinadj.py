import json,glob,re,collections
def ax(x,y): return x-(y-(y&1))//2, y
def d(a,b):
    q1,r1=ax(*a); q2,r2=ax(*b); return (abs(q1-q2)+abs(r1-r2)+abs(q1+r1-q2-r2))//2
NAMES={'DISTRICT_THEATER':('culture','Theater Square'),'DISTRICT_ACROPOLIS':('culture','Acropolis')}
out=[]; bt=collections.Counter()
for f in sorted(glob.glob('/Users/civvis/civvis-dominate-1221-scratch/logs/*/events.jsonl')):
    g=f.split('/')[-2][-9:]; seen=set(); hist={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l); t=e['turn']
        if t in seen: continue
        seen.add(t)
        W=[]
        for c in e['cities']:
            fin={(w['x'],w['y']) for w in c.get('wonders') or []}
            for x in c['districts']:
                if x['type']=='DISTRICT_WONDER': W.append(((x['x'],x['y']),(x['x'],x['y']) in fin,x.get('complete'),c['name']))
        for w in W: bt[(w[1],w[2])]+=1
        for c in e['cities']:
            for x in c['districts']:
                if x['type'] in NAMES and x.get('complete'):
                    p=(x['x'],x['y']); un=[w for w in W if d(w[0],p)==1 and not w[1]]; fi=[w for w in W if d(w[0],p)==1 and w[1]]
                    y,n=NAMES[x['type']]
                    m=re.search(r'\+([\d.]+) from '+n,(c['yield_sources'].get(y) or ''))
                    key=(g,c['name'],p); cur=(len(un),len(fi),m and m.group(1))
                    if hist.get(key)!=cur: out.append((g,t,c['name'],'unfinished beside',len(un),'finished beside',len(fi),'pays',m and m.group(1), 'districts', sum(d((q['x'],q['y']),p)==1 and q.get('complete') for cc in e['cities'] for q in cc['districts'] if q['type']!='DISTRICT_WONDER'))); hist[key]=cur
print('(finished by list, complete flag):',dict(bt))
keep={(o[0],o[2]) for o in out if o[4]}
for o in out:
    if (o[0],o[2]) in keep: print(*o)
