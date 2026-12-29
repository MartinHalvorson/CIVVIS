from pairs import LAB
import json,sys
def read(n):return json.loads((LAB/n).read_text())
def val(q):return ('%+.2f ± %.2f'%(q['mean'],q['se'])).replace('-','−')
def sign(n):return ('%+d'%n).replace('-','−')
def wins(x):return f"{x['wins'][0]} → {x['wins'][1]} / {x['n']}"
def held(z):return sign(round(z['n']*z['mean']/100))
table=['### What happens without the armed opening','',
 'The current rule prefers Oligarchy under its strength conditions and calls for four Archer-strength land shooters. Removing it changes both decisions. This test precedes the Maya and Nubia correction. It uses `e70964e73e`, first with 144 mixed maps, then two blocks per setting on different seeds. The Science bonus reduces the combat strength disadvantage that triggers these preferences. Keep the test without this assistance separate.','',
 '| Test | First seed | Changed / pairs | Wins by block | Change in points | Held a city at 60, net | Military at 60 | Science at 60 | Cities lost by 100 |',
 '|---|---:|---:|---|---:|---:|---:|---:|---:|']
sub=['','After seeing the mixed totals, split each block at the start of the Archer window. Did the seat meet any rival before turn 20? Match all those first meetings by identity and turn as well as the turn 10 trace. The expectation was a larger benefit from removal without early contact. Require opposing signs in the two groups, a gap in the same direction in each block and more than two standard errors of separation in each profile.','',
 '| Test | No contact, wins | Contact, wins | Difference in win changes, points | Net seats holding cities at 60, no contact / contact |','|---|---:|---:|---:|---:|']
for n,label in [('archer-scout','Pilot'),('armed-whole','Mixed'),('armed-science','Science with bonus'),('armed-unassisted','Science without bonus')]:
 if not (LAB/f'{n}.paired.json').is_file()and '--partial'in sys.argv:continue
 doc=read(n+'.paired.json');a=read(n+'.armed.json');key='outgunned-seat-opens-armed';v=doc['by_tag'][key];blocks=doc['blocks'][key]
 m=read(n+'/manifest.json');seed=m.get('confirm_runs',[m])[0]['start_seed']
 line=', '.join(f"{r['base_wins']} → {r['arm_wins']}"for r in blocks)
 assert v['win_pp']['mean']==a['win']['mean']
 r=[label,str(seed),f"{v['changed']} / {v['n']}",line,val(a['win']),held(a['60']['held']),val(a['60']['military']),val(a['60']['science']),val(a['cities_lost_100'])]
 table.append('| '+' | '.join(r)+' |')
 if not (LAB/f'{n}.contact.json').exists():continue
 s=read(n+'.contact.json')['by_block']
 for b in s:
  if b!='all' and (len(s)==2 or n!='armed-whole'):continue
  data=s[b];x,y=data['no'],data['yes'];assert x['n']+y['n']==(v['n']if b=='all'else blocks[int(b)]['n'])
  d=('%+.2f ± %.2f'%(data['gap'],data['se'])).replace('-','−')
  sub.append('| '+' | '.join([label if b=='all'else label+' block '+str(1+int(b)),wins(x),wins(y),d,held(x['held60'])+' / '+held(y['held60'])])+' |')
text='\n'.join(table+sub)+'\n'
print('\n'.join(q for q in text.splitlines() if q.startswith('|') and q[2:4]in ('Mi','Sc')))
if '--partial'not in sys.argv:(LAB/'armed-tables.md').write_text(text)
