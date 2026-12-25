# wx.py BASE BINARY SWITCHES…: instructions over ten games with parts of the change turned off
import subprocess,sys,re,os,statistics as st
from concurrent.futures import ThreadPoolExecutor
A='simulate --players 6 --width 74 --height 46 --city-states 9 --turns 120 --speed online --map continents --shape flat --seed'.split(); SEEDS=range(900001,900011)
def run(a):
    b,x,s=a; e=dict(os.environ); e['WX']=x
    p=subprocess.run(['/usr/bin/time','-l','nice','-n','5',b,*A,str(s)],capture_output=True,text=True,env=e); return int(re.search(r'(\d+)\s+instructions retired',p.stderr)[1])/1e9
with ThreadPoolExecutor(3) as P:
    base=list(P.map(run,[(sys.argv[1],'',s) for s in SEEDS]))
    for x in sys.argv[3:]:
        r=list(P.map(run,[(sys.argv[2],x.strip('-'),s) for s in SEEDS])); print('%-6s total %+.1f%% median %+.1f%%'%(x,100*(sum(r)/sum(base)-1),100*(st.median(i/j for i,j in zip(r,base))-1)),flush=True)
