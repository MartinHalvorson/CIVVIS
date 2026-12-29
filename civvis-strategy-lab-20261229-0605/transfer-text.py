from pairs import LAB,digest
import json,collections as C
from pathlib import Path
def read(p):return json.loads(p.read_text())
def val(z):return ('%+.2f ± %.2f'%(z['mean'],z['se'])).replace('-', '−')
lines=[(LAB/'transfer-intro.md').read_text().strip(),'',
 'The forward trials used 48 assisted Science pairs from 1870600000 and 48 without the bonus from 1870700000. These are separate experiments outside the totals in the main table. Read the action sequence by Trader ID in every game with a transfer, matching the full original journal and game results apart from timing. Two Traders on the same tile can make a single departure look like two successful starts.','',
 '| Science | Games with a transfer | Moves | Sent to Magnus | Wins | Production at 100 | Science at 100 |',
 '|---|---:|---:|---:|---|---:|---:|']
for shape,title in [('science','With bonus'),('unassisted','Without bonus')]:
 d=LAB/'prototypes'/('transfer-'+shape)
 q=read(d/'results.json');c=read(d/'transfer-check.json');moves=read(d/'verified-moves.json')
 assert digest(d/'proof.json')==q['proof_hash']and q['n']==48
 assert len(moves)==c['n']and len(set(r['seed']for r in moves))==c['games']
 v=C.Counter((r['result'],r['sent'][0]if r['sent']else None)for r in moves)
 print(shape,v)
 assert all(k[0]in ('redirected','intended')and k[1] in (1,2,6) for k in v)
 row=[title,str(c['games']),str(c['n']),str(sum(w for (k,t),w in v.items()if k=='intended')),str(q['base_wins'])+' → '+str(q['arm_wins']),val(q['production_100']),val(q['science_100'])]
 lines.append('| '+' | '.join(row)+' |')
lines+=['','On 1870600028 at turn 44 two Traders moved to city 250. One took the route back to Magnus and one went to city 168. Both departed by the next turn opening. Without the bonus, three transfers on 1870700021 reached the intended destination, two by the next observation and one by the second. The fourth move, on 1870700024, occurred at turn 101, after the economic comparison. That Trader went elsewhere after six observations. The simulator can dispatch again in the same turn. The order history of the first planning step missed these actions. An origin change would need coordination across Traders and a check of host execution. Leave it out of the live rules.']
(LAB/'transfer-section.md').write_text('\n'.join(lines)+'\n')
