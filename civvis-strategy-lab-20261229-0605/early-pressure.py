from pathlib import Path
import json,sys
for f in sorted(Path('garrisons-v2').glob('*.json')):
 for r in json.load(f.open()):
  if r['turn']>int(sys.argv[1] if len(sys.argv)>1 else 41):continue
  d=json.load((Path('turns')/f.name).open());print(f.stem[-12:],r['name'],r['lane'],r['turn'],'capital' if r['capital'] else '')
  for x in r['frames']:
   if x['phase']==0:continue
   b=d[str(x['t'])][-1];c=next(k for k in b['cities'] if k['id']==x['city'])
   def describe(units):return ' '.join(u['kind'].split('_')[-1][:3]+str(u['d'])for u in units[:4])
   print(x['t'],x['damage'],x['gold'],(x['head']or'-').split('_')[-1][:4],c['production_turns'],c['menu'].get('BUILDING_WALLS'),'*'if 'limes' in b['policies'] else '-',describe(x['ours']),'vs',describe(x['them']))
