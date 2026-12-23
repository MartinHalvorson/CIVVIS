# Runner-minutes of the last pull-request runs by workflow, and whether the PR was a draft or had an empty diff
import json,subprocess,collections,concurrent.futures as cf
R='Civvis-operator/CIVVIS'
def gh(*a):
    p=subprocess.run(['gh','api',*a],capture_output=True,text=True); return json.loads(p.stdout) if p.returncode==0 and p.stdout else None
runs=[]
for page in (1,2,3): runs+=gh(f'repos/{R}/actions/runs?per_page=100&page={page}&event=pull_request')['workflow_runs']
prs={p['head']['ref']:p for page in (1,2) for p in gh(f'repos/{R}/pulls?state=all&per_page=100&page={page}&sort=updated&direction=desc')}
def jobs(r):
    j=gh(f"repos/{R}/actions/runs/{r['id']}/jobs?per_page=60"); return r,(j or {}).get('jobs',[])
from datetime import datetime as D
f=lambda s:D.fromisoformat(s.replace('Z','+00:00')).timestamp()
M=collections.Counter(); N=collections.Counter(); W=collections.defaultdict(list); T=collections.Counter()
with cf.ThreadPoolExecutor(8) as ex:
    for r,js in ex.map(jobs,runs):
        kind='claim' if (r.get('head_commit') or {}).get('message','').startswith('claim:') else 'work'
        T[(r['name'],kind,r['status'])]+=1
        for j in js:
            if j.get('started_at') and j.get('completed_at') and j['conclusion'] not in ('skipped',None):
                m=(f(j['completed_at'])-f(j['started_at']))/60
                if m<=0: continue
                M[(r['name'],kind)]+=m; N[(r['name'],kind)]+=1
                W[r['name']].append((f(j['started_at'])-f(r['created_at']))/60)
print(len(runs),'runs from',runs[-1]['created_at'],'to',runs[0]['created_at'])
for k,v in M.most_common(): print(f'{v:7.0f} runner-min {N[k]:4d} jobs',k)
for k,v in W.items(): v.sort(); print(k,'wait for a runner, median',round(v[len(v)//2],1),'max',round(v[-1],1))
for k,v in sorted(T.items()): print(v,k)
