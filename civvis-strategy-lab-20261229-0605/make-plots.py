from pathlib import Path
s=Path('route-cash.py').read_text()
s=s[:s.index("data=[z")]
s=s[:s.index(" tag=row")] +""" tag=row['tag'];f=Path(row['file']);start=1;te=0;research=0;boosted=None;active=0;last=81
 width=row.get('width',74)
 def dist(a,b):
  x,y=a;l,m=b;dy=y-m
  return min((abs(dx)+abs(dy)+abs(dx+dy))//2 for n in (-width,0,width)for dx in [x-l-y//2+m//2+n])
 def local(c,worked):
  origin=xy(c);return [(p,u['yl'],u.get('r'),u.get('im'),dist(p,origin),u.get('f'))for p,u in have.items()if u.get('o')==0 and u.get('oc')==c['id'] and u.get('yl')and not u.get('d') and not u.get('w')and not u.get('submerged')and not u.get('flooded') and u.get('vis')and p not in worked and p!=origin and dist(p,origin)<=3]
""" +s[s.index(" events=[]"):]
s=s.replace("    summary={","    pool={xy(o)for c in cities for o in c.get('worked',[])}\n    summary={").replace("name=c['name']","name=c['name'],idle=local(c,pool),turns=c.get('growth_turns'),food=c.get('food_surplus')").replace("row['opportunity']","[]").replace("  if len(possible)==1:buys+=possible","  if len(possible)==1 and possible[0] not in buys:buys+=possible")
s+="""
def run(row):
 directory=LAB/'plots';directory.mkdir(exist_ok=True)
 p=directory/(row['tag']+'.json')
 if not p.exists():p.write_text(json.dumps(game(row))+'\\n')
 r=json.loads(p.read_text());assert digest(Path(row['file']))==r['source'];return r
if __name__=='__main__':
 src=sys.argv[1]
 rows=[dict(lane=p.stem.split('--')[0],tag=p.stem.split('--')[1],file=str(p)) for p in sorted((LAB/'history-replay').glob('*.gz'))] if src=='study' else read(LAB/('plots-'+src+'-games.json'))
 data=[run(z) for z in rows];(LAB/('plots-'+src+'.json')).write_text(json.dumps(data,indent=1)+'\\n')
 print(len(data),'games',sum(len(r['matched']) for r in data),'matched')
"""
Path('plot-study.py').write_text(s)
