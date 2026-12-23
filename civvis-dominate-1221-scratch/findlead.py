import glob,os,json,sys,re,concurrent.futures as cf
R=os.path.expanduser('~/civvis-civ6-runs/control/'); want='LEADER_'+sys.argv[1]
def one(p):
    try:
        with open(p,errors='replace') as f: h=f.read(600000)
    except OSError: return None
    for l in h.splitlines():
        if '"seat"' in l and want in l:
            try: e=json.loads(l)
            except: continue
            if e.get('kind')=='seat': return os.path.basename(os.path.dirname(p)),{k:v for k,v in e.items() if k in('civ','leader','difficulty','size','majors')},os.path.getsize(p)//10**6
ps=glob.glob(R+'*/events.jsonl')
with cf.ThreadPoolExecutor(8) as ex: r=[x for x in ex.map(one,ps) if x]
r.sort(); print(len(ps),'runs;',len(r),'as',want); [print(x) for x in r[-16:]]
