from live_events import *
import re,time
telemetry=d/'telemetry';telemetry.mkdir(exist_ok=True)
def slim(x):
 cities=x.get('cities',[]);rivals=x.get('rivals',[])
 districts=Counter(a.get('type','') for c in cities for a in c.get('districts',[]) if a.get('complete'))
 bd=Counter(a for c in cities for a in c.get('buildings',[]))
 units=x.get('units',[])
 def count(d,prefix,text):
  return sum(d.get(prefix+'_'+k,0) for k in text.split())
 q={k:x.get(k) for k in ('turn','science','culture','gold','faith','faith_per_turn','tourism_per_turn','culture_tourists_required','foreign_tourists','dvp','score','military','trade_capacity','civic','research','government','domestic_tourists','policies','golden_age','dark_age')}
 q.update(turn=x['turn'],cities=len(cities),pop=sum(c.get('pop',0) for c in cities),prod=sum(c.get('production',0) for c in cities),
       works=sum(len(c.get('great_works') or []) for c in cities),
       theater=count(districts,'DISTRICT','THEATER ACROPOLIS THEATER_SQUARE'),holy=count(districts,'DISTRICT','HOLY_SITE LAVRA'),
       campus=count(districts,'DISTRICT','CAMPUS SEOWON OBSERVATORY'),spaceport=count(districts,'DISTRICT','SPACEPORT'),
       commercial=count(districts,'DISTRICT','COMMERCIAL_HUB HARBOR ROYAL_NAVY_DOCKYARD COTHON SUGUBA'),
       industrial=count(districts,'DISTRICT','INDUSTRIAL_ZONE HANSA OPPIDUM'),
       monument=count(bd,'BUILDING','MONUMENT'),amph=count(bd,'BUILDING','AMPHITHEATER MARAE'),
       museum=count(bd,'BUILDING','MUSEUM_ART MUSEUM_ARTIFACT'),broadcast=count(bd,'BUILDING','BROADCAST_CENTER FILM_STUDIO'),
       library=count(bd,'BUILDING','LIBRARY'),univ=count(bd,'BUILDING','UNIVERSITY MADRASA NAVIGATION_SCHOOL'),lab=count(bd,'BUILDING','RESEARCH_LAB'),
       shrine=count(bd,'BUILDING','SHRINE'),temple=count(bd,'BUILDING','TEMPLE STAVE_CHURCH PRASAT'),
       bands=[u.get('id') for u in units if u.get('kind')=='UNIT_ROCK_BAND'],
       met=len(rivals),war=sum(bool(r.get('at_war')) for r in rivals),borders=sum(bool(r.get('open_borders'))for r in rivals),
       techs=len(x.get('techs',[])),civics=len(x.get('civics',[])),routes=len(x.get('trade_routes',[])),
       building=[c['producing'] for c in cities if c.get('producing')],
       known=[c for c in (x.get('civics',[])+x.get('techs',[])) if c in NODES])
 return q
NODES=set('CIVIC_COLD_WAR CIVIC_POLITICAL_PHILOSOPHY CIVIC_DRAMA_POETRY CIVIC_DRAMA_AND_POETRY CIVIC_CULTURAL_HERITAGE CIVIC_EXPLORATION CIVIC_ENVIRONMENTALISM CIVIC_CONSERVATION CIVIC_HUMANISM CIVIC_MASS_MEDIA CIVIC_NATIONALISM CIVIC_SPACE_RACE TECH_COMPUTERS TECH_FLIGHT TECH_RADIO TECH_INDUSTRIALIZATION TECH_POTTERY TECH_WRITING TECH_EDUCATION TECH_CHEMISTRY TECH_ROCKETRY TECH_SMART_MATERIALS TECH_OFFWORLD_MISSION TECH_SATELLITES TECH_NANOTECHNOLOGY'.split())
def parse(b):
 turns={}
 concerts=[]
 markers={}
 onturns={}
 for line in gzip.GzipFile(fileobj=io.BytesIO(b)):
  if b'"rock_band_concert"' in line:
   e=json.loads(line)
   if e.get('kind')=='rock_band_concert':concerts.append(e)
  if b'"state"' not in line: continue
  e=json.loads(line)
  if e.get("kind")!="state":continue
  if not isinstance(e.get('turn'),int):continue
  t=e["turn"]
  if t not in turns:
   turns[t]=slim(e)
   for c in e.get('civics',[])+e.get('techs',[]):markers.setdefault(c,t)
  for u in e.get('units',[]):
   if u.get('kind')=='UNIT_ROCK_BAND':onturns.setdefault(str(u.get('id')),t)
 return dict(turns=turns,concerts=concerts,known=markers,bands=onturns)
def main():
 paths=requests()
 choices=sys.argv[1:] or sorted(paths,key=lambda k:('t11' not in k,k))
 need=[p if p in paths else f'runs/{p}/events.jsonl.gz' for p in choices if not (telemetry/(p.split('/')[1] if '/' in p else p)).is_file()]
 print(len(need),'segments to parse',flush=True)
 n=0
 for p,b in ls.tree_blobs(repo,ref,need):
  tag=p.split('/')[1]
  try: q=parse(b)
  except Exception as e: print(tag,repr(e),flush=True);continue
  out=telemetry/tag
  out.write_text(json.dumps(q,separators=(',',':')))
  n+=1
  if n%5==1 or len(need)<=10:print(time.strftime('%H:%M:%S'),n,tag,len(q['turns']),len(q['concerts']),flush=True)
 print(n,'read',len(need)-n,'missing')
if __name__=='__main__':main()
