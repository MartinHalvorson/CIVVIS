from package_study import *
sys.path.insert(0,str(out))
import replay_games
from bonus import ARMS,SEED
info={"executable":full(d/'bonus_trace'),"arms":{}}
for tag in ARMS:
 x=read(d/'bonus'/(tag+'.json'))
 assert x['executable']==info['executable'] and x['tag']==tag
 z=x['game']
 dig=replay_games.trajectory(z,'pilot')
 y=replay_games.rows(d/'pilot/science'/(tag+'.jsonl'))[SEED]
 assert y['arm']==z['arm'] and replay_games.trajectory(y,'pilot')==dig
 info['arms'][tag]=dict(events=x['events'],trajectory_sha256=dig)
 print(tag,y['milestones'].get('rocketry'),y['finish'],y['won_science'],len(x['events']))
dump_json(out/'bonus.json',info)
