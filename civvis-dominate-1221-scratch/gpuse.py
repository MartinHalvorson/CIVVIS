import json,glob,concurrent.futures as cf,sys
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
WANT={'GALILEO_GALILEI','JANAKI_AMMAL','MARGARET_MEAD','ABDUS_SALAM','JAMES_WATT','GIOVANNI_DE_MEDICI','JOHN_SPILSBURY','HELENA_RUBINSTEIN','COLAEUS','FRANCIS_DRAKE','YI_SUN_SIN','ADA_LOVELACE','ALVAR_AALTO','RAJENDRA_CHOLA','SARAH_BREEDLOVE','JOSEPH_PAXTON'}
def one(f):
    prev=None; pend=[]; out=[]
    for l in open(f,errors='ignore'):
        if '"kind": "gp"' in l and '"activated"' in l:
            e=json.loads(l); n=e.get('individual','').replace('GREAT_PERSON_INDIVIDUAL_','')
            if n in WANT: pend.append((n,e['turn'],{k:e[k] for k in e if k in('x','y')},prev))
        elif '"kind": "state"' in l:
            try: e=json.loads(l)
            except Exception: continue
            if pend and e['turn']>pend[0][1]:
                for n,t,p,b in pend: out.append((f.split('/')[-2],n,t,p,snap(b),snap(e),sorted(set(e.get('boosted_techs') or [])-set((b or {}).get('boosted_techs') or [])),sorted(set(e.get('techs') or [])-set((b or {}).get('techs') or []))))
                pend=[]
            prev=e
    return out
def snap(s):
    if not s: return None
    return dict(t=s['turn'],sci=round(s.get('science') or 0,1),cul=round(s.get('culture') or 0,1),res=s.get('research'),rp=s.get('research_progress'),civ=s.get('civic'),cp=s.get('civic_progress'),faith=round(s.get('faith') or 0),fpt=round(s.get('faith_per_turn') or 0),units=len(s.get('units') or []))
def main():
    with cf.ProcessPoolExecutor(5) as ex:
        for r in ex.map(one,glob.glob(S+'logs/*/events.jsonl')):
            for x in r: print(*x[1:4],'\n   before',x[4],'\n   after ',x[5],'\n   boosted+',x[6],'techs+',x[7])
if __name__=='__main__': main()
