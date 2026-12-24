# every unique improvement in the logged games: when unlocked, how many built, what the host pays on each
import json,collections,glob
from multiprocessing import Pool
S='/Users/civvis/civvis-dominate-1221-scratch/'
U=[n.upper() for n,v in json.load(open('/Users/civvis/CIVVIS/data/improvements.json')).items() if v.get('unique_to')]
def one(f):
    P={}; built=collections.Counter(); pay=collections.defaultdict(collections.Counter); seen=set(); last=0; ever=collections.defaultdict(set)
    for l in open(f,errors='replace'):
        if '"kind": "tiles"' in l:
            for v in json.loads(l).values():
                if isinstance(v,list):
                    for p in v:
                        if isinstance(p,dict) and 'x' in p: P[(p['x'],p['y'])]=p
        elif '"kind": "improved"' in l:
            e=json.loads(l); im=str(e.get('im') or e.get('was') or '?')[12:]
            built[im]+=1
        elif '"favor_sources"' in l:
            e=json.loads(l); t=e['turn']
            if t in seen: continue
            seen.add(t); last=max(last,t)
            for c in e['cities']:
                for q in c.get('worked',[]):
                    im=str(P.get((q['x'],q['y']),{}).get('im') or '')[12:]
                    if im in U: y=q['yields']; pay[im][(y['food'],y['production'],y['gold'],y['science'],y['culture'],y['faith'])]+=1
    sm=open(f.replace('events.jsonl','summary.json')).read(); import re
    m=re.search(r'LEADER_[A-Z_]+',sm); return f.split('/')[-2][11:],m.group(0)[7:] if m else '?',last,built,pay
if __name__=='__main__':
    T=collections.Counter(); Q=Pool(6).map(one,sorted(glob.glob(S+'logs/*/events.jsonl')))
    for r,ld,last,b,pay in Q:
        u={k:v for k,v in b.items() if k in U}
        print(r,ld,last,'all',sum(b.values()),'unique',u,{k:v.most_common(3) for k,v in pay.items()} if u else '')
