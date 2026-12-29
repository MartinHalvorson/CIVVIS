import json,pathlib,os,statistics as st,collections as C
l=pathlib.Path(os.environ['LAB']);techs=json.load(open('data/techs.json'))
def ancestors(x):
 q={x}
 for p in techs[x].get('requires',[]):q|=ancestors(p)
 return q
chem,prod,roc=(ancestors(t) for t in ('chemistry','industrialization','rocketry'))
observations=[]
for row in json.load(open(l/'science-finish.json')):
 if not row['education']:continue
 a=json.load(open(l/'turns'/(row['tag']+'.json')));prev=set();lines=[]
 for t,v in a.items():
  t=int(t);q=v[0];known=set(q['techs']);new=known-prev;prev=known
  if t<row['education'] or t>(row['rocketry'] or 160):continue
  for k in sorted(new):
   cl='C' if k in chem else 'I' if k in prod else 'R' if k in roc else 'other'
   lines.append(dict(turn=t,tech=k,group=cl,hostiles=q['hostiles'],science=q['science'],cities=len(q['cities']),prod=sum(c['yields']['production'] for c in q['cities'])))
 obs=dict(tag=row['tag'],lines=lines);observations.append(obs)
 print(row['tag'][-10:],row['university'],'C',row['chemistry'],'I',row['industrialization'],'R',row['rocketry'],'techs',len(lines))
 print(' '.join(str(e['turn'])+e['tech']+(('!' if e['hostiles'] else '~') if e['group']=='other' else '') for e in lines))
(l/'tech-order.json').write_text(json.dumps(observations,indent=1)+'\n')
print('prereqs',len(chem)-1,len(roc)-1)
