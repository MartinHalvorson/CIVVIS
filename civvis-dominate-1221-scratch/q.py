import json,subprocess,collections,concurrent.futures as cf
from datetime import datetime as D, timezone
R='Civvis-operator/CIVVIS'
def gh(u):
    p=subprocess.run(['gh','api',u],capture_output=True,text=True); return json.loads(p.stdout) if p.returncode==0 and p.stdout else {}
f=lambda s:D.fromisoformat(s.replace('Z','+00:00')).timestamp(); now=D.now(timezone.utc).timestamp()
def runs(st):
    out=[]
    for i in (1,2,3):
        x=gh(f'repos/{R}/actions/runs?status={st}&per_page=100&page={i}').get('workflow_runs',[]); out+=x
        if len(x)<100: break
    return out
act=runs('in_progress'); q=runs('queued')
with cf.ThreadPoolExecutor(8) as ex: J=list(ex.map(lambda r:(r,gh(f"repos/{R}/actions/runs/{r['id']}/jobs?per_page=100").get('jobs',[])),act+q))
run=collections.Counter(); wait=collections.Counter(); hold=[]
for r,js in J:
    for j in js:
        k=(r['name'],r['event'],j['name'][:32])
        if j['status']=='in_progress': run[k]+=1; hold.append((round((now-f(j['started_at']))/60,1),r['name'],j['name'][:40],r['event'],r['head_branch'][-50:]))
        elif j['status']=='queued': wait[(r['name'],r['event'])]+=1
print('RUNNING jobs',sum(run.values())); 
for h in sorted(hold,reverse=True): print('  ',*h)
print('QUEUED jobs',sum(wait.values())); 
for k,v in wait.most_common(): print('  ',v,*k)
b=collections.Counter(r['head_branch'] for r in q); print('queued branches',len(b)); print('oldest queued',min((r['created_at'],r['name'],r['event']) for r in q))
c=[r for r in q if (r.get('head_commit') or {}).get('message','').startswith('claim:')]; print('queued runs on empty claims',len(c),collections.Counter(r['name'] for r in c))
