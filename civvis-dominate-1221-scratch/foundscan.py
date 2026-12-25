# foundscan.py N TESTBINARY,WORKTREE …: in how many of N seeds does the small religious race give two founders?
import subprocess,sys,os,re,collections
from concurrent.futures import ThreadPoolExecutor
N=int(sys.argv[1])
def one(a):
    b,w,s=a; o=subprocess.run(['nice','-n','5',b,'competitive_religious_opening_produces_multiple_founders'],cwd=w,env=dict(os.environ,CIVVIS_FIXTURE_SEED_PROPHET=str(s)),capture_output=True,text=True).stdout
    return 'two or more' if '1 passed' in o else 'one' if re.search(r'Some\("[A-Z][a-z]+"\), (true|false), ',o) else 'none'
for x in sys.argv[2:]:
    b,w=x.split(',')
    with ThreadPoolExecutor(8) as p: r=list(p.map(one,[(b,w,s) for s in range(76100,76100+N)]))
    print(w.split('/')[-1],collections.Counter(r),flush=True)
