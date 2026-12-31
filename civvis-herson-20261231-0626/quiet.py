from run_orders import *
for group in sys.argv[1:]:
 while True:
  try:
   data=json.load(open(group+'-guarded.json'))
   if len(data['rows'])==sum(q['group']==group for q in cases):break
  except (json.JSONDecodeError,FileNotFoundError):pass
  f=Path('guarded-'+group+'.log')
  assert not(f.exists()and 'Traceback'in f.read_text())
  time.sleep(12)
 subprocess.run(['bash','gate.sh','python3','audit_final.py',group],stdout=open('checked-'+group+'.log','w'),check=True)
 tags={x['tag']for x in data['changes']}
 if group=='dev':tags.add('civvis-t11-20261229T042750Z')
 n=changes=0
 for q in cases:
  if q['tag']in tags:
   frames,nrules,d=compare(q,'guarded',explain=False);n+=frames;changes+=len(d)
   print(group,q['tag'],frames,nrules,len(d),flush=True)
 print('parity',group,len(tags),n,changes,flush=True)
