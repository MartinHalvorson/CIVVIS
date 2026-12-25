# icount.py SEEDS BINARY…: instructions a completed turn on the cost check's own games, 5 seeds from SEEDS
import subprocess,sys,re,statistics as st
A='simulate --players 6 --width 74 --height 46 --city-states 9 --turns 120 --speed online --map continents --shape flat --seed'.split()
R={}
for s in range(int(sys.argv[1]),int(sys.argv[1])+5):
    for b in sys.argv[2:]:
        p=subprocess.run(['/usr/bin/time','-l','nice','-n','5',b,*A,str(s)],capture_output=True,text=True); n=int(re.search(r'(\d+)\s+instructions retired',p.stderr)[1]); R[s,b]=n/1e9
        if p.returncode: print(p.stderr[-400:])
    print(s,*['%.2f'%R[s,b] for b in sys.argv[2:]],*['%+.1f%%'%(100*(R[s,b]/R[s,sys.argv[2]]-1)) for b in sys.argv[3:]],flush=True)
for b in sys.argv[3:]: print(b.split('/')[-1],'median %+.2f%%'%(100*(st.median(R[s,b]/R[s,sys.argv[2]] for s in {k[0] for k in R})-1)),'total %+.2f%%'%(100*(sum(v for k,v in R.items() if k[1]==b)/sum(v for k,v in R.items() if k[1]==sys.argv[2])-1)))
