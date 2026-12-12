from native import *
import statistics as st
cohorts=['T7 pre','T7 cut','T11 restored']
m={r['tag']:r for r in json.load(open(d/'marks.json'))}
rows=[dict(r,**{k:m[r['tag']].get(k)for k in ('chemistry','rocketry','education','industrialization','radio','t1lab','t1univ','offworld_mission','t1spaceport')})for r in json.load(open(d/'cohorts.json')) if r['tag']in m and r['lane']=='science'and r['mask'][0]=='-' and r['cohort']in cohorts]
changes=sp.check_output(['git','rev-list','--first-parent','342f7659d8','--since=2026-11-05'],text=True).splitlines()
known={v[:10]:i for i,v in enumerate(changes)}
for r in rows:
 p=d/'live'/r['seg'][-1]
 versions=(json.loads(p.read_bytes()).get('decider_revisions')or[]) if p.is_file() else []
 ids=[known.get(k[:10])for k in versions]
 r['post7007']=any(j is not None and j<=known['e59bcea468'] for j in ids)
 r['unknown']=not ids or None in ids
 r['versions']=versions
def stats(tag,rs):
 if not rs:return
 rc=[r for r in rs if r['chemistry']and r['radio']]
 bs=[r for r in rs if r['rocketry']and r['chemistry']]
 ages=[r['rocketry']-r['chemistry'] for r in bs]
 gaps=[r['chemistry']-r['education']for r in rs if r['chemistry']and r['education']]
 print(tag,len(rs),'lab by 140',sum((r['t1lab']or 999)<=140 for r in rs),'chem by 125',sum((r['chemistry']or 999)<=125 for r in rs),'radio first',sum(r['radio']<r['chemistry']for r in rc),'/',len(rc),'lead',len(ages),round(st.mean(ages),1) if ages else 'na',st.median(ages) if ages else 'na','from edu',len(gaps), round(st.mean(gaps),1) if gaps else 'na','own',sum(r['own']for r in rs),'post',sum(r['post7007']for r in rs),'unknown',sum(r['unknown']for r in rs))
if __name__=='__main__':
 for phase in cohorts:
  a=[r for r in rows if r['cohort']==phase]
  stats(phase,a)
  for key in ['chemistry-before-the-rocket','rocketry-before-the-landing','congress-cartography-leads-the-beeline']:
   b=[r for r in a if key in r['genome']]
   if b and len(b)<len(a):
    stats(key,b)
    stats('missing',[r for r in a if r not in b])
 stats('T11 wins',[r for r in rows if r['own']])
 (d/'science-timing.json').write_text(json.dumps(rows))
