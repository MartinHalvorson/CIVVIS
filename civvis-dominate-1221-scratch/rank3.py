import sys,json,os,glob,re,collections,concurrent.futures as cf
sys.path.insert(0,'tools'); import civ6_yield_drift as y
B=os.path.expanduser('~/civvis-the-board-knows-the-great-people-we-used-3e97/target/ci/civvis_orders'); R=os.path.expanduser('~/civvis-civ6-runs/control/')
runs=sorted((p for p in glob.glob(R+'*/events.jsonl') if os.path.getsize(p)>6_000_000),key=os.path.getmtime,reverse=True)[:420]
def leader(p):
    with open(p,errors='replace') as f:
        for i,l in enumerate(f):
            m=re.search(r'LEADER_[A-Z_]+',l)
            if m and ('"local' in l or '"seat"' in l or '"kind": "state"' in l):
                try: d=json.loads(l)
                except Exception: return None
                s=d.get('seat') or d
                for k in ('leader','leader_type','civ_leader'):
                    if isinstance(s.get(k),str): return s[k]
                return m.group(0)
            if i>4000: return None
by=collections.OrderedDict()
with cf.ThreadPoolExecutor(6) as ex:
    for p,l in zip(runs,ex.map(leader,runs)):
        if l and len(by.setdefault(l,[]))<1: by[l].append(p)
print(len(runs),'games',len(by),'leaders')
def one(it):
    l,(p,)=it; run=os.path.dirname(p)
    try:
        st=y.load_states(run); ts=sorted(st); late=[t for t in ts if t>=60][-1:] or ts[-1:]
        out=[]
        for t in sorted({ts[min(range(len(ts)),key=lambda i:abs(ts[i]-x))] for x in (70,110,late[0]-3)}):
            rows=y.city_comparisons(st[t],y.dump_mirror(B,run,t)); h=collections.Counter(); m=collections.Counter()
            for r in rows:
                for k,v in r['host']['yields'].items(): h[k]+=v
                for k,v in r['delta'].items(): m[k]+=v
            out.append((t,len(rows),{k:(round(h[k]),round(v)) for k,v in m.items() if abs(v)>=1.5}))
        return l,os.path.basename(run),out
    except Exception as e: return l,os.path.basename(run),repr(e)[:90]
with cf.ThreadPoolExecutor(6) as ex: res=list(ex.map(one,by.items()))
json.dump(res,open('/private/tmp/claude-501/s/925671207554/scratchpad/rank-gp.json','w'))
def size(r): return -sum(abs(d)/max(20,h) for _,_,g in r[2] for h,d in g.values()) if isinstance(r[2],list) else 0
for r in sorted(res,key=size): print(r[0][7:],r[1][7:18],r[2] if isinstance(r[2],str) else ' '.join(f't{t}/{n}c {g}' for t,n,g in r[2]))
