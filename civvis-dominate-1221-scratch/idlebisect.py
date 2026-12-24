import json,os,subprocess,sys,shutil
from concurrent.futures import ThreadPoolExecutor
S='/Users/civvis/civvis-dominate-1221-scratch/'; B=S+'civvis_orders-mbase'; r='civvis-t12-20261222T183345Z'; t=int(sys.argv[1]); want=int(sys.argv[2])
force=[x for l in open('/Users/civvis/CIVVIS/deploy/live-force-on.txt') for x in l.split('#')[0].replace(',',' ').split()]
L=open(S+f'logs/{r}/events.jsonl',errors='replace').read().split('\n')
i=next(i for i,l in enumerate(L) if '"favor_sources"' in l and json.loads(l)['turn']==t and not json.loads(l).get('frame'))
q=S+f'idlecase-{t}'; shutil.rmtree(q,ignore_errors=True); os.makedirs(q); d=S+'logs/'+r
for n in os.listdir(d):
    if n!='events.jsonl': os.symlink(d+'/'+n,q+'/'+n)
open(q+'/events.jsonl','w').write('\n'.join(L[:i+1])+'\n')
v=str(json.load(open(d+'/summary.json')).get('victory_target') or 'science').lower(); print('victory',v,'rules',len(force))
def run(fs,v=v,full=False):
    cmd=['nice','-n','10',B,'--mirror',q,'--turn',str(t),'--players','6','--victory',v]
    for g in fs: cmd+=['--with',g]
    p=subprocess.run(cmd,capture_output=True,text=True,timeout=170); o=json.loads([l for l in p.stdout.splitlines() if l.startswith('{')][-1])['orders']
    if full: open(S+'idlecase.err','w').write(p.stderr); return p
    return [x['verb'] for x in o if x.get('kind')=='produce' and x.get('subject')==want]
print('all rules:',run(force)); print('no rules:',run([]))
with ThreadPoolExecutor(4) as ex: R=list(ex.map(lambda g:(g,run([f for f in force if f!=g])),force))
print('fixed by leaving out:',[x for x in R if x[1]])
with ThreadPoolExecutor(4) as ex: R=list(ex.map(lambda g:(g,run([g])),force))
print('caused alone by:',[x[0] for x in R if not x[1]])
run(force,full=True)
