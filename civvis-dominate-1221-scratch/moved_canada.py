# moved.py A B: every forecast on which the two builds differ, and whether B came closer to the game
import json,glob,subprocess,sys,collections
from concurrent.futures import ThreadPoolExecutor
S='/Users/civvis/civvis-dominate-1221-scratch/'; A,B=sys.argv[1:3]
def run(a):
    b,f=a; return b,f,json.loads(subprocess.run(['nice','-n','10',S+b,f],capture_output=True,text=True).stdout)['subsystems']
F=sorted(glob.glob(S+'logs/civvis-t12-20261222T1[18]*/events.jsonl')); O={}
with ThreadPoolExecutor(6) as ex:
    for b,f,d in ex.map(run,[(b,f) for f in F for b in (A,B)]): O[(b,f)]={(k,q['turn'],q['key']):(q['sim'],q['live']) for k,v in d.items() for q in v['pairs']}
T=collections.defaultdict(list); G=collections.defaultdict(list); W=[]
for f in F:
    a,b=O[(A,f)],O[(B,f)]
    for q in a.keys()&b.keys():
        if abs(a[q][0]-b[q][0])>1e-6:
            x,y=abs(a[q][0]-a[q][1]),abs(b[q][0]-b[q][1]); T[q[0]].append((x,y)); G[f.split('/')[-2][-9:]].append((x,y))
            if y>x+1: W.append((round(y-x,1),f.split('/')[-2][-9:],*q,'before',a[q][0],'after',b[q][0],'game',a[q][1]))
def row(n,v): print(f"{n:26} moved {len(v):5} | closer {sum(y<x-1e-6 for x,y in v):5} worse {sum(y>x+1e-6 for x,y in v):5} | miss {sum(x for x,_ in v)/len(v):7.2f} -> {sum(y for _,y in v)/len(v):7.2f} | exact {sum(x<.05 for x,_ in v)/len(v):.0%} -> {sum(y<.05 for _,y in v)/len(v):.0%}")
for k in sorted(T): row(k,T[k])
print(); [row(k,G[k]) for k in sorted(G)]
print('worst'); [print(*w) for w in sorted(W,reverse=True)[:14]]
