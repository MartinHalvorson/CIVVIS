from readlive import *
import genes, lane_force as lf
def load_old(t):
 tag='civvis-t7-'+t+'Z'
 path=d/'live'/tag
 return json.loads(path.read_bytes() if path.exists() else ls.show(repo,ref,'runs/'+tag+'/summary.json'))
a,b=load_old('20261127T075243'),load_old('20261128T132056')
def eff(s): return set(s['genome_treatments']['treatments'])
def forced(s):return set(s['forced'])
rows=genes.genes()
reg={r.tag:r for r in rows}
defaults=set(genes.deployment_treatments(json.loads(Path('docs/gene_ledger.json').read_text()),rows))
common=lf.parse(Path('deploy/live-force-on.txt').read_text())
def now(lane):return common+lf.additions(lf.read(lane), common)[0]
def write_genes(name, tags):
 (d/(name+'.txt')).write_text(','.join(tags)+'\n')
cut=forced(a)-forced(b)
off=eff(a)-eff(b)
if __name__=="__main__":
 print('cut',len(cut),'played then disabled', len(off), 'of cut',len(off&cut),'no longer registered',len(off-reg.keys()))
 print('off not in cut:',sorted(off-cut))
 for v in ['science','culture']:
  f=now(v)
  write_genes(v,f)
  disabled=off-defaults-set(f)
  print(v,'approx',len(set(f)|defaults),'cut force missing',len(cut-defaults-set(f)), 'effective missing',len(disabled))
  print(' '.join(sorted(disabled)))
  print(lf.additions(sorted(disabled),f)[1])
 print('dropped on paper but still on following cut and now not:',sorted(cut-off-set(f)-defaults))
 print('active',len(common),'default',len(defaults),'on old vs today',len(eff(a)-defaults-set(common)))
