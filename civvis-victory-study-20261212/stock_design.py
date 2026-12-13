from package_study import *
from datetime import datetime,timezone
c=Path(os.environ['C'])
bridge=d/'refresh'/(d/'fresh-id').read_text().strip()
spec=read(bridge/'registration.json')
intent=c/'intent.json'
assert not intent.exists() and not (c/'stock').exists()
plan={k:spec[k]for k in ['n','first','block','variants','reason','primary_source','primary_n']}
assert plan['n']==288 and plan['first']==121300000
plan.update(stage='stock',role='stock',source=c.name,choice_at=spec['at'],planned_at=datetime.now(timezone.utc).isoformat(timespec='seconds'),purpose='Check transfer to the deployment with the Monopolies fix. Reuse exactly the 288 overlapping maps. Neither a primary comparison nor additional observations. Include the resolved list as a diagnostic in each lane.')
dump_json(intent,plan)
print(plan['planned_at'],full(intent))
