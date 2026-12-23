# landed.py BIN OUT.json: real work landed v our multiplier, per class
import sys,json,glob,subprocess,collections,os,concurrent.futures as cf
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; B,OUT=sys.argv[1:3]
runs=sorted(os.path.basename(os.path.dirname(p)) for p in glob.glob(S+'logs/*/events.jsonl'))
info={(x['run'],x['turn'],x['city']):x for x in json.load(open(S+'prog.json'))}
civ={x['run']:x['civ'] for x in info.values()}
def one(r):
    o=subprocess.run([B,'--mirror',S+'logs/'+r,'--audit-builds'],capture_output=True,text=True)
    return r,[json.loads(l) for l in o.stdout.splitlines()]
rows=[];off=[];tot=collections.Counter()
with cf.ThreadPoolExecutor(6) as ex:
    for r,ls in ex.map(one,runs):
        for l in ls:
            if 'compared' in l: tot['compared']+=l['compared'];tot['same']+=l['same']
            elif 'landed' in l:
                i=info.get((r,l['turn'],l['city']),{}); l.update(run=r,civ=civ.get(r),gov=str(i.get('gov'))[11:],pol=i.get('pol'),ded=i.get('ded'),gold=i.get('gold')); rows.append(l)
            else: off.append((r,l))
json.dump([rows,off],open(OUT,'w'))
print('menu',dict(tot),f"{100*tot['same']/tot['compared']:.1f}%")
ok=lambda x,m=None:abs(x['production']*(m or x['model'])-x['landed'])<=.6
w=[x for x in rows if x['landed']>0]
print('landed',len(w),'as ours',sum(map(ok,w)),f"{100*sum(map(ok,w))/len(w):.1f}%")
def fit(v):
    n,_,m=max((sum(ok(x,i/40) for x in v),-abs(i/40-1),i/40) for i in range(10,121)); return m,n/len(v)
g=collections.defaultdict(list)
for x in w: g[x['civ'],x['item'].split('_')[0],round(x['model'],3)].append(x)
print('civ, class, ours -> best landed (share of turns; share that is ours) n')
for k,v in sorted(g.items(),key=lambda z:-len(z[1])):
    if len(v)<10: continue
    m,f=fit(v); me=sum(map(ok,v))/len(v)
    if abs(m-k[2])>.026 and f>me+.08: print(f"  {k[0]:13} {k[1]:9} {k[2]:<6} -> {m:<6} ({100*f:.0f}%; {100*me:.0f}%) {len(v)}",collections.Counter(x['item'] for x in v).most_common(2),collections.Counter(x['gov'] for x in v).most_common(1))
