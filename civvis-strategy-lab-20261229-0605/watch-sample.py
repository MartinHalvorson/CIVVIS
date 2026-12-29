from watch_source import *
for label in sys.argv[1:]:
  seeds=[1862925000] if label=='repair-exact' else [v['seed'] for v in read(LAB/label/'proof.json') if not v['journals_equal'] or v['changes']]
  summary=[]
  for j,s in enumerate(seeds):
   modes=['base','test']; res={mode:play(label,mode,s) for mode in modes[::1 if j%2==0 else -1]}
   v=analyze(label,s,[res[m] for m in modes]);summary.append(v)
   print(label,s,v['first'],v.get('keys'),str(v.get('active',{}).get('values'))[:129],flush=True)
  dest=LAB/'measured-boards'/label;dest.mkdir(exist_ok=True,parents=True);(dest/'summary.json').write_text(json.dumps(summary,indent=1)+'\n')
