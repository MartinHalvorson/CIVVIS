from pairs import LAB
import collections as C, json,sys,re
def report(label):
 rows=json.load((LAB/label/'proof.json').open());waiting=[];exact=[];n=0
 for r in rows:
  f,=(LAB/label).glob(f'test-*.journal.{r["seed"]}.txt')
  events=[]
  for m in re.finditer(r'^t(\d+) p'+str(r['seat'])+r' Expansion Builder waits to continue the (.+?) repair \| ',f.read_text(),re.M):
   t=int(m[1]);events.append((t,m[2]))
  if events:
   waiting.append((r['seed'],len(events),len(set(events)),bool(r['changes']),r['win'][0]!=r['win'][1]))
  if not r['journals_equal']:n+=1
  if r['changes'] and not events:exact.append(r['seed'])
 print(label,len(rows),'journal',n,'wait',len(waiting),'game changes without wait',len(exact),'distinct waits lower bound',sum(z[2] for z in waiting),'repeated',sum(z[1]-z[2]for z in waiting))
 print('wins',[(u[0],t+1)for t,u in enumerate(waiting)if u[-1]],'max repeats',max(u[1]-u[2] for u in waiting))
for label in sys.argv[1:]:report(label)
