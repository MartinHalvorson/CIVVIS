from machine import *
import re,statistics as st
def transitions(q):
 data=load(q['tag'])['states']
 if not any(c['has'][2]and not (c['power'] or {}).get('fully_powered',True) for s in data for c in s['cities']):return
 prev={};last=None
 for l in gzip.open(q['file']):
  if b'"kind": "state"'not in l or b'"frame": 0,'not in l:continue
  v=json.loads(l)
  t=v['turn']
  if t==last or v.get('terminal_snapshot'):continue
  now={}
  for c in v['cities']:
   if 'BUILDING_RESEARCH_LAB' not in c.get('buildings',[])or 'BUILDING_RESEARCH_LAB'in c.get('pillaged_buildings',[]):continue
   key=c['id'],c['x'],c['y']
   power=c.get('power',{})
   if 'fully_powered'not in power:continue
   note=c.get('yield_sources',{}).get('science','')
   row=re.search(r'^\s*\+([0-9.]+) from Research Lab\s*$',note,re.M)
   if not row:continue
   held=tuple(sorted(c['buildings']))
   side=dict(powered=power['fully_powered'],project=power['fully_powered_by_active_project'],science=c['yields']['science'],lab=float(row.group(1)),
      pop=c['pop'],mult=c.get('happiness_yield_mult'),same=(held,c['pop'],c.get('happiness_yield_mult'),tuple(sorted(c.get('pillaged_buildings',[]))),tuple(sorted((i['type'],i.get('complete'),i.get('pillaged'))for i in c['districts'])),tuple(sorted(g['type']for g in v.get('governors',[])if g.get('city')==c['id']and g.get('established')))))
   now[key]=side
   if key not in prev or last!=t-1 or prev[key]['powered']==side['powered']:continue
   off,on=(prev[key],side)if side['powered']else(side,prev[key])
   yield dict(tag=q['tag'],cohort=q['group'],city=c['name'],unit=c['id'],t=t,on_second=int(side['powered']),via_project=int(on['project']),matched=int(on['same']==off['same']),
     lab_off=off['lab'],lab_on=on['lab'],science_off=off['science'],science_on=on['science'])
  prev=now;last=t
if __name__=='__main__':
 a=[x for c in group(sys.argv[1])for x in transitions(c)];write_csv('lights-'+sys.argv[1],a)
 for data in (a,[x for x in a if x['matched']],[x for x in a if x['matched']and x['on_second']]):
  print(len(data),len({r['tag'] for r in data}),len({(r['tag'],r['unit'])for r in data}),sum(r['via_project']for r in data),collections.Counter(round(x['lab_on']-x['lab_off'],2) for x in data).most_common(6),st.median(x['science_on']-x['science_off']for x in data))
