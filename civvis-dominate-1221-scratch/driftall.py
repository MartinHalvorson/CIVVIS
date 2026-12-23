import subprocess,glob,os,sys,concurrent.futures as cf
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; B=sys.argv[1]; O=sys.argv[2]; step=sys.argv[3]
os.makedirs(S+O,exist_ok=True)
runs=sorted(os.path.basename(os.path.dirname(p)) for p in glob.glob(S+'logs/*/events.jsonl')); runs=[r for r in runs if not os.path.exists(f'{S}{O}/{r}.json')]
def one(r):
    p=subprocess.run(['nice','-n','10','python3','/Users/civvis/CIVVIS/tools/civ6_yield_drift.py',S+'logs/'+r,'--step',step,'--bin',B,'--json',f'{S}{O}/{r}.json'],capture_output=True,text=True); open(f'{S}{O}/{r}.txt','w').write(p.stdout+p.stderr); return r,p.returncode
with cf.ThreadPoolExecutor(5) as ex:
    bad=[r for r,c in ex.map(one,runs) if c]
print(len(runs),'run, failed',bad)
