import json,subprocess,datetime as D,concurrent.futures as F
R='repos/Civvis-operator/CIVVIS/actions'
def api(p): return json.loads(subprocess.run(['gh','api',p],capture_output=True,text=True).stdout or '{}')
runs=[]
for pg in (1,2,3): runs+=api(f'{R}/workflows/tests.yml/runs?per_page=100&page={pg}&created=>=2026-12-23T04:00:00Z').get('workflow_runs',[])
t=lambda s:D.datetime.fromisoformat(s.replace('Z','+00:00'))
def one(r):
    J={j['name']:j for j in api(f"{R}/runs/{r['id']}/jobs?per_page=50").get('jobs',[])}; c=J.get('cargo-test')
    if not c or c['status']!='completed' or c['conclusion']=='skipped' or not c['steps']: return None
    g=next((s for s in c['steps'] if s['name'].startswith('Every other job')),None)
    if not g or not g.get('started_at') or g['conclusion']=='skipped': return None
    sib=[j for n,j in J.items() if n.startswith('rust-') and j['conclusion']!='skipped' and j.get('started_at')]
    lag=max([(t(j['started_at'])-t(c['started_at'])).total_seconds()/60 for j in sib] or [0])
    idle=(t(g['completed_at'])-t(g['started_at'])).total_seconds()/60 if g.get('completed_at') else 0
    return (r['created_at'][11:16],r['event'],c['conclusion'],round((t(c['started_at'])-t(r['created_at'])).total_seconds()/60),round(lag),round(idle),len(sib),r['id'])
rows=[x for x in F.ThreadPoolExecutor(8).map(one,[r for r in runs if r['conclusion']!='skipped']) if x]
print(len(runs),'runs',len(rows),'gates read'); print('start event result queue_min sibling_lag idle_min siblings')
for x in sorted(rows)[-34:]: print(*x)
for e in('pull_request','push'):
    X=[x for x in rows if x[1]==e]; print(e,len(X),'idle hours',round(sum(x[5] for x in X)/60,1),'idle>5min',sum(x[5]>5 for x in X),'cancelled in the wait',sum(x[2]=='cancelled' for x in X),'no rust',sum(x[6]==0 for x in X))
