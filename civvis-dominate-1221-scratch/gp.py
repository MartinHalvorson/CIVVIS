# how often a person offered to us, or used by us, in the live games is one our rules do not have
import json,glob,collections,concurrent.futures as cf,os
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
ours=set(json.load(open(os.path.expanduser('~/civvis-england-powers-its-buildings-0684/data/great_people.json'))))
def one(f):
    off=collections.Counter(); used={}; T=0; blind=0; last=None
    for l in open(f,errors='ignore'):
        if '"kind": "state"' in l and 'great_person_offers' in l:
            try: e=json.loads(l)
            except Exception: continue
            if e.get('turn')==last: continue
            last=e['turn']
            for c,o in (e.get('great_person_offers') or {}).items():
                n=(o.get('individual') or '').replace('GREAT_PERSON_INDIVIDUAL_','').lower()
                if n: off[(c[19:],n,n in ours)]+=1
        elif '"kind": "gp"' in l and '"activated"' in l:
            e=json.loads(l); used[(e.get('class','')[19:],e.get('individual','').replace('GREAT_PERSON_INDIVIDUAL_','').lower())]=e['turn']
    return off,used
def main():
    O=collections.Counter(); U=collections.Counter(); fs=glob.glob(S+'logs/*/events.jsonl')
    with cf.ProcessPoolExecutor(5) as ex:
        for off,used in ex.map(one,fs):
            O+=off
            for k in used: U[k]+=1
    print(len(fs),'games')
    cl=collections.defaultdict(lambda:[0,0])
    for (c,n,k),v in O.items(): cl[c][k]+=v
    print('offer-turns by class: unknown, known',{c:(v[0],v[1],f'{100*v[0]/sum(v):.0f}% unknown') for c,v in cl.items()})
    unk={k:v for k,v in U.items() if k[1] not in ours}; print('people used',sum(U.values()),'unknown to us',sum(unk.values())); print(sorted(unk.items(),key=lambda x:-x[1])[:40])
if __name__=='__main__': main()
