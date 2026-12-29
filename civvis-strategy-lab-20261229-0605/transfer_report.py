import sys,pathlib,os,json,math,statistics as st,collections as C
r=pathlib.Path(os.environ['LAB']);folder=sys.argv[1]
out=[]
for p in sorted((r/folder).glob('*.json')):
 rr=json.load(p.open());tag=rr['tag'];t=rr['turn']
 for x,y in rr['diffs']:
  src=next(a for a in rr['inputs'] if a['unit']==x['subject']);origin=(y['x'],y['y']);at=tuple(src['at'])
  event=next(b for b in map(json.loads,(r/'replay'/tag/'events.jsonl').open()) if b.get('kind')=='state' and b['turn']==t and b['frame']==rr['frame'])
  options=event['route_options'];dest=(x['x'],x['y'])
  old=next((c for c in options if (c['origin_x'],c['origin_y'])==at and (c['dest_x'],c['dest_y'])==dest),None)
  city=next(c for c in event['cities'] if (c['x'],c['y'])==origin)
  new=[c for c in options if (c['origin_x'],c['origin_y'])==origin and c['yields']['food']>0]
  if old:new=[c for c in new if c['yields']['production']>=old['yields']['production']]
  pop=city['pop'];surp=city['food_surplus'];rem=city['growth_threshold']-city['food']
  reach=math.ceil(rem/surp) if surp>0 else 99
  tr=min([1+math.ceil((rem-surp)/(surp+z['yields']['food'])) for z in new if surp+z['yields']['food']>0] or [99])
  choices=[v for v in src['all'] if tuple(v['from_city'])==origin];maxs=max([q['saves'] for q in choices] or [0])
  out.append(dict(tag=tag,t=t,frame=rr['frame'],trader=x['subject'],original=src['at'],proposed=origin,old=old,candidates=new,pop=pop,quoted_turns=city['growth_turns'],basic_estimate=reach,including_transfer=tr,savings_max=maxs))
  print(tag[-14:],t,at,'->',origin,pop,'menu',len(new),'host',city['growth_turns'],'estimate',reach,'with transfer lower bound',tr)
(r/(folder+'.report.json')).write_text(json.dumps(out,indent=1)+'\n')
print(len(out),len(set(x['tag'] for x in out)),len([x for x in out if x['including_transfer']<x['basic_estimate']]),'match quote',sum(bool(x['old']) for x in out))
