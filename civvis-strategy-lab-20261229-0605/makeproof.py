import pathlib as p,json,os
r=p.Path(os.environ['LAB']);d=json.load((r/'feudal-pilot.json').open());z=json.load((r/'feudal-pilot.paired.json').open())
v=d['results'][0];s=z['by_tag'][v['tag']]; m=v['metrics']
b=json.loads((r/'feudal-pilot/arm_baseline.jsonl').open().readline())
assert s['changed']==v['changed_pairs'] and s['n']==v['pairs']==32
assert s['added']==[v['tag']] and not s['removed']
assert m['win_pp']['delta']==s['win_pp']['mean'] and abs(s['win_pp']['se']-m['win_pp']['se']) < 1e-8
assert not v['baseline_default_on'] and not v['replaced_siblings']
gene=dict(tag=v['tag'],pairs=v['pairs'],changed_pairs=v['changed_pairs'],seats=2*v['pairs'],n_off=v['pairs'],n_on=v['pairs'])
for k,sk in [('win','win_pp'),('share','score_share_pp')]:
 if k=='win':
  for q in ('off','on'):gene[k+'_'+q]=m[sk]['mean_'+q]*.01
 for q in ('delta','se','z'):gene[k+'_'+q+('_pp' if q!='z' else '')]=m[sk][q]
artifact=dict(kind='gene_screen_analysis',profile='rhai-5-live-science',baseline_genome='live-science',mode='paired',purpose='Activation check only. Win differences here do not qualify the rule for deployment.',base_commit=b['build']['commit'],binary_sha256=b['build']['binary_sha256'],games=2*v['pairs'],pairs=v['pairs'],seats=2*v['pairs'],seed_window=[v['seed_first'],v['seed_last']],genes=[gene])
p.Path('docs/gene_screens/fires/'+v['tag']+'.json').write_text(json.dumps(artifact,indent=2)+'\n')
