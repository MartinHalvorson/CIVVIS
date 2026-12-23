import json,glob,re,subprocess,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
T=collections.Counter(); ex=[]
for g in('121758Z','T123730Z','142711Z','180605Z','161709Z','194005Z','115503Z','205532Z','144400Z'):
    f=[f for f in sorted(glob.glob(S+'logs/*/events.jsonl')) if f.split('/')[-2].endswith(g)][0]
    d=json.loads(subprocess.run([S+'live_divergence-gp',f],capture_output=True,text=True).stdout)
    gap={(q['turn'],str(q['key'])):q['sim']-q['live'] for q in d['subsystems']['city_culture']['pairs']}
    rows={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l: e=json.loads(l); rows[e['turn']]=e
    for t,e in rows.items():
        n=rows.get(t+1)
        if not n: continue
        for c in n['cities']:
            m=re.search(r'\+ ?(\d+) from having (\d+) district',(c.get('yield_sources') or {}).get('culture') or '')
            if not m or m.group(1)!=m.group(2): continue
            k=[x for x in gap if x[0] in(t,t+1) and x[1] in(str(c['id']),c['name'])]
            if not k: continue
            v=gap[k[0]]; done=[x['type'][9:] for x in c['districts'] if x['complete'] and x['type']!='DISTRICT_CITY_CENTER']; b='right' if abs(v)<.15 else 'short 1' if -1.4<v<-.75 else 'short 2' if -2.6<v<-1.7 else 'other'
            T[(b,int(m.group(2)),len(done))]+=1; ex.append((b,g,t,c['name'],round(v,2),m.group(2),done,[p[7:] for p in e['policies']],e.get('golden_age'),e.get('heroic_golden_age')))
print(sorted(T.items(),key=lambda x:-x[1])[:16])
c=collections.defaultdict(collections.Counter)
for x in ex:
    for d in x[6]: c[x[0]][d]+=1
print({k:v.most_common(8) for k,v in c.items()}); g=collections.Counter((x[1],x[0]) for x in ex); print(sorted(g.items()))
for b in('right','short 1'): [print(*x) for x in [y for y in ex if y[0]==b][::30][:9]]
print('-----')
G=collections.defaultdict(lambda:collections.defaultdict(list))
for x in ex: G[x[1]][x[2]].append((x[0],int(x[5])))
for g,v in G.items():
    f=[f for f in sorted(glob.glob(S+'logs/*/events.jsonl')) if f.split('/')[-2].endswith(g)][0]; rows={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l: e=json.loads(l); rows[e['turn']]=e
    print(g,' '.join(f"{t}{'.' if all(b=='right' for b,_ in v[t]) else 'x' if all(b!='right' for b,_ in v[t]) else '~'}{rows[t]['government'][11:14]}{'H' if rows[t].get('heroic_golden_age') else 'G' if rows[t].get('golden_age') else '-'}{len(rows[t].get('dedications') or [])}/{rows[t].get('dedication_choices')}/{rows[t].get('era_countdown')}" for t in sorted(v)))
