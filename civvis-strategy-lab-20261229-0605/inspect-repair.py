import json,pathlib as p,re,sys
for pair in sys.argv[1:]:
 seed,t=map(int,pair.split('/'))
 path=p.Path('measured-boards')/('repair-science' if seed//100000==18646 else 'repair-whole' if seed//100000==18645 else 'repair-unassisted')
 def frames(arm):return [json.loads(a)for a in next((path/f'{seed}-{arm}').glob(f'{seed}-*.jsonl')).open()]
 a,b=frames('base'),frames('test')
 def get(dd,k):return next(x for x in dd if x['turn']==k)
 e=get(a,t)
 print(seed,e['civ'],e['turn'],[(key,imp,res)for x in e['cities'] for key,imp,hurt,res in x['improved'] if hurt],e['builders'])
 for arm,d in [('base',a),('test',b)]:
  ss=e['seat'];print(arm)
  j=(path/f'{seed}-{arm}'/f'game.jsonl.journal.{seed}.txt').read_text().splitlines()
  for k in range(t,t+11):
   try:m=get(d,k)
   except StopIteration:break
   other=[x for x in (a if d is b else b) if x['turn']==k]
   z=[line.split(' | ')[0].split(f'p{ss} ')[-1]for line in j if line.startswith(f't{k} p{ss} ') and ('repair'in line.lower() or 'charge'in line.lower())]
   print(k,[u for u in m['builders'] if not other or u not in other[0]['builders']],z)
