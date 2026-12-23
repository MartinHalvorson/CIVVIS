# blows.py BIN [OUT]: every logged combat preview, host v engine, per leader and per modifier
import sys,json,glob,subprocess,collections,re,concurrent.futures as cf
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; B=sys.argv[1]; OUT=sys.argv[2] if len(sys.argv)>2 else S+'blows.json'
lead={r[0]:r[1] for r in json.load(open(S+'previews.json'))}
def one(run):
    o=subprocess.run([B,'--mirror',S+'logs/'+run,'--audit-previews'],capture_output=True,text=True).stdout.splitlines()
    return run,[json.loads(l) for l in o]
rows=[];skip=collections.Counter()
with cf.ThreadPoolExecutor(6) as ex:
    for run,ls in ex.map(one,lead):
        for l in ls:
            if 'compared' in l:
                for k,v in l['skipped'].items(): skip[k]+=v
            else: rows.append((run,lead[run],l))
json.dump(rows,open(OUT,'w'))
def t(x):
    if isinstance(x,dict):
        for v in x.values(): yield from t(v)
    elif isinstance(x,list):
        for v in x: yield from t(v)
    elif isinstance(x,str): yield re.sub(r'\[[A-Za-z_]+\]|\[COLOR_RED\]|\[ENDCOLOR\]','',x).strip()
for side,name in ((0,'attacker'),(1,'defender')):
    d=[(r,ld,l,l['model'][side]-l['host'][side]) for r,ld,l in rows]
    ok=sum(abs(x[3])<.5 for x in d); print(f"== {name}: {ok}/{len(d)} same ({100*ok/len(d):.0f}%), total gap {sum(abs(x[3]) for x in d):.0f}")
    by=collections.defaultdict(lambda:[0,0,0.0,0.0])
    for r,ld,l,x in d:
        b=by[ld]; b[0]+=1; b[1]+=abs(x)<.5; b[2]+=abs(x); b[3]+=x
    print(' leaders:',' '.join(f"{k[7:]} {v[1]}/{v[0]} {v[2]:.0f}({v[3]:+.0f})" for k,v in sorted(by.items(),key=lambda z:-z[1][2])[:16]))
    mod=collections.defaultdict(lambda:[0,0.0,0.0,0,0.0])
    for r,ld,l,x in d:
        ts=set(re.sub(r'[+-]?\d+(\.\d+)?','#',a) for a in t(l[name+'_text']))
        for a in ts:
            m=mod[a]; m[0]+=1; m[1]+=x; m[2]+=abs(x); m[3]+=abs(x)<.5
    print(' modifier | seen | same | mean off')
    for k,v in sorted(mod.items(),key=lambda z:-z[1][2])[:26]: print(f"  {k[:80]:80} {v[0]:5} {100*v[3]/v[0]:4.0f}%  {v[1]/v[0]:+.2f}")
    print(' offsets',collections.Counter(round(x[3]) for x in d).most_common(16))
    cls=collections.defaultdict(lambda:[0,0,0.0])
    for r,ld,l,x in d:
        c=cls[('ranged' if l['ranged'] else 'melee',l['defender']=='city')]; c[0]+=1;c[1]+=abs(x)<.5;c[2]+=x
    print(' kinds',{k:(v[0],round(100*v[1]/v[0]),round(v[2]/v[0],1)) for k,v in cls.items()})
print('skipped',dict(skip))
