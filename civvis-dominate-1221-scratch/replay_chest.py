# Same decider, same logged turns with our capital in ruins: what is bought with the chest rule on and off?
import json,glob,subprocess,sys,os,collections,shutil
from concurrent.futures import ThreadPoolExecutor
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; BIN=S+sys.argv[1]; per=int(sys.argv[2]); FLAG=sys.argv[3]
force=[t for l in open('/Users/civvis/CIVVIS/deploy/live-force-on.txt') for t in l.split('#')[0].replace(',',' ').split()]
jobs=[]
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    lines=open(f,errors='replace').read().split('\n'); seen=-1; cand=[]
    for i,l in enumerate(lines):
        if '"favor_sources"' not in l: continue
        e=json.loads(l); t=e['turn']
        if t==seen: continue
        seen=t; c=[c for c in e['cities'] if c.get('capital')]
        if c and len(e['cities'])>1 and any(d['type']=='DISTRICT_CITY_CENTER' and d['pillaged'] for d in c[0]['districts']) and (e.get('gold') or 0)>=150: cand.append((t,i,round(e['gold']),len(e['cities'])))
    if cand: k=max(1,len(cand)//per); jobs+=[(f,lines)+c for c in cand[k//2::k][:per]]
def run(q,t,v,extra):
    cmd=['nice','-n','10',BIN,'--mirror',q,'--turn',str(t),'--players','6','--victory',v,'--explain']
    for g in force: cmd+=['--with',g]
    p=subprocess.run(cmd+extra,capture_output=True,text=True,timeout=170); out=p.stdout+p.stderr
    js=[l for l in p.stdout.splitlines() if l.startswith('{')]
    if not js: raise RuntimeError(out[-200:])
    o=json.loads(js[-1])['orders']
    return sorted(x['kind']+':'+str(x['verb']) for x in o if 'buy' in x['kind'] or 'purchase' in x['kind'] or 'BUY' in str(x['verb'])), 'besieged-capital-holds-the-chest: ' in out
def one(j):
    f,lines,t,i,gold,n=j; d=os.path.dirname(f); v=str(json.load(open(d+'/summary.json')).get('victory_target') or 'science').lower()
    q=S+f'ch/{os.path.basename(d)}-{t}'; shutil.rmtree(q,ignore_errors=True); os.makedirs(q)
    for x in os.listdir(d):
        if x!='events.jsonl': os.symlink(d+'/'+x,q+'/'+x)
    open(q+'/events.jsonl','w').write('\n'.join(lines[:i+1])+'\n')
    try: r=(d[-16:],t,'gold',gold,'cities',n)+run(q,t,v,[])+run(q,t,v,[FLAG,'besieged-capital-holds-the-chest'])
    except Exception as x: r=(d[-16:],t,'failed',repr(x)[-200:])
    shutil.rmtree(q,ignore_errors=True); return r
with ThreadPoolExecutor(3) as ex: R=list(ex.map(one,jobs))
for r in R: print(*r)
ok=[r for r in R if r[2]!='failed']; print(len(ok),'turns; frozen',sum(r[7] for r in ok),'bought on',sum(len(r[6]) for r in ok),'off',sum(len(r[8]) for r in ok))
print(collections.Counter(x for r in ok for x in r[8]).most_common(12))
