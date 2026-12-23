# How many opened-with-an-empty-claim runs per hour over the last 24 h, and their runner minutes per claim
import json,subprocess,collections,concurrent.futures as cf
from datetime import datetime as D
R='Civvis-operator/CIVVIS'
def gh(u):
    p=subprocess.run(['gh','api',u],capture_output=True,text=True); return json.loads(p.stdout) if p.returncode==0 and p.stdout else None
f=lambda s:D.fromisoformat(s.replace('Z','+00:00')).timestamp()
seen={}; total=0
for w in ('speed.yml','quality.yml','overwrite-guard.yml','collaboration-policy.yml','tests.yml'):
    rs=[]
    with cf.ThreadPoolExecutor(5) as ex:
        for x in ex.map(lambda i:gh(f'repos/{R}/actions/workflows/{w}/runs?per_page=100&page={i}&event=pull_request'),range(1,6)): rs+=x['workflow_runs'] if x else []
    c=[r for r in rs if (r.get('head_commit') or {}).get('message','').startswith('claim:')]
    done=[r for r in c if r['status']=='completed' and r['conclusion'] in('success','failure')][:25]
    m=[]
    with cf.ThreadPoolExecutor(8) as ex:
        for j in ex.map(lambda r:gh(f"repos/{R}/actions/runs/{r['id']}/jobs"),done):
            m.append(sum((f(x['completed_at'])-f(x['started_at']))/60 for x in (j or {}).get('jobs',[]) if x['conclusion']!='skipped' and x.get('completed_at')))
    print(w,len(rs),'runs since',rs[-1]['created_at'][:16],'| on claims',len(c),f'{100*len(c)/len(rs):.0f}%','| runner-min per finished claim run',round(sum(m)/max(1,len(m)),2),'n',len(m), '| conclusions',dict(collections.Counter(r['conclusion'] for r in c)))
