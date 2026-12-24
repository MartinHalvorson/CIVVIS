# negonly.py A B: only the city-turns whose Amenities were below zero on the board forecast from
import json,glob,subprocess,sys,collections
from concurrent.futures import ThreadPoolExecutor
S='/Users/civvis/civvis-dominate-1221-scratch/'
def one(a):
    b,f=a; d=json.loads(subprocess.run(['nice','-n','10',S+b,f],capture_output=True,text=True).stdout); neg=set()
    last={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l: e=json.loads(l); last[e['turn']]=e
    for t,e in last.items():
        for c in e['cities']:
            if c['amenities']<0: neg.add((t+1,c['name']))
    return b,[(k,abs(q['sim']-q['live'])) for k in d['subsystems'] if k.startswith('city_') for q in d['subsystems'][k]['pairs'] if (q['turn'],q['key']) in neg]
T=collections.defaultdict(lambda:collections.defaultdict(list))
with ThreadPoolExecutor(5) as ex:
    for b,o in ex.map(one,[(b,f) for b in sys.argv[1:] for f in sorted(glob.glob(S+'logs/*/events.jsonl'))]):
        for k,x in o: T[k][b].append(x)
for k,v in sorted(T.items()): print(k,*(f"| {b[16:]} n {len(x)} miss {sum(x)/len(x):.2f} exact {sum(y<.05 for y in x)/len(x):.0%}" for b,x in v.items()))
