import subprocess,os,glob,sys,time,json
from concurrent.futures import ThreadPoolExecutor
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; BIN,OUT=sys.argv[1:3]; o=S+OUT+'/'; os.makedirs(o,exist_ok=True)
runs=sorted(glob.glob(S+'logs/*/events.jsonl')); t0=time.time()
def one(f):
    r=f.split('/')[-2]; dst=o+r+'.json'
    if os.path.exists(dst) and os.path.getsize(dst)>200: return r,'kept'
    p=subprocess.run(['nice','-n','10','python3',os.path.expanduser('~/CIVVIS/tools/live_divergence.py'),f,'--bin',S+BIN,'--no-build','--no-scoreboard','--fidelity-dir',o,'--out',o+r+'.md','--json'],capture_output=True,text=True,cwd=S)
    if p.returncode==0: open(dst,'w').write(p.stdout)
    return r,p.returncode,p.stderr[-200:] if p.returncode else ''
with ThreadPoolExecutor(3) as ex:
    bad=[x for x in ex.map(one,runs) if x[1] not in(0,'kept')]
print(len(runs),'games',round(time.time()-t0),'s; failed',len(bad)); [print(b) for b in bad[:6]]
