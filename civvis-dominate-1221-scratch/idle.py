# Runner minutes spent in the "wait for the other jobs" steps, by hour, over recent runs
import json,subprocess,collections,sys,concurrent.futures as cf
from datetime import datetime as D
R='Civvis-operator/CIVVIS'
def gh(u):
    p=subprocess.run(['gh','api',u],capture_output=True,text=True); return json.loads(p.stdout) if p.returncode==0 and p.stdout else {}
f=lambda s:D.fromisoformat(s.replace('Z','+00:00')).timestamp()
steps=collections.Counter(); tot=collections.Counter(); byh=collections.defaultdict(lambda:[0,0,0]); lag=collections.defaultdict(list)
for w,job,step in (('tests.yml','cargo-test',None),('speed.yml','paired-cost',None)):
    rs=[]
    for i in range(1,5): rs+=gh(f'repos/{R}/actions/workflows/{w}/runs?per_page=100&page={i}').get('workflow_runs',[])
    rs=[r for r in rs if r['status']!='queued']
    with cf.ThreadPoolExecutor(8) as ex: J=list(ex.map(lambda r:(r,gh(f"repos/{R}/actions/runs/{r['id']}/jobs?per_page=100").get('jobs',[])),rs))
    for r,js in J:
        for j in js:
            if not j.get('started_at') or j['conclusion'] in (None,'skipped'): continue
            d=(f(j['completed_at'])-f(j['started_at']))/60
            if d<=0: continue
            tot[(w,j['name'])]+=d
            h=j['started_at'][5:13]
            byh[h][0]+=d
            for s in j.get('steps',[]):
                if s.get('started_at') and s.get('completed_at'):
                    x=(f(s['completed_at'])-f(s['started_at']))/60
                    if j['name']==job: steps[(w,s['name'][:60])]+=x
                    if s['name'] in ('Every other job of this gate passed','The baseline build passed'): byh[h][1]+=x
            if j['name'] in ('rust-unit-tests-second','rust-target-tests','rust-warnings','paired-cost-baseline'):
                lag[(w,r['event'],h)].append((f(j['started_at'])-f(r['created_at']))/60)
print('job totals'); [print(f'  {v:7.0f}',k) for k,v in tot.most_common(12)]
print('steps of the two verdict jobs'); [print(f'  {v:7.0f}',k) for k,v in steps.most_common(14)]
print('hour: runner-min of both workflows, of which waiting')
for h in sorted(byh)[-14:]: print(' ',h,round(byh[h][0]),round(byh[h][1]),f'{100*byh[h][1]/max(1,byh[h][0]):.0f}%')
