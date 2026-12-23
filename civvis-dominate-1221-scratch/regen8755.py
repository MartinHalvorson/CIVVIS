# regen8755.py: take main's gene table into the placement branch, note the retired gene on each batch, regenerate, check, commit
import json,subprocess,re,sys
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; W='/Users/civvis/civvis-leaders-place-districts-by-their-own-rules-fe0b'
def run(*a,ok=(0,)):
    r=subprocess.run(a,cwd=W,capture_output=True,text=True)
    if r.returncode not in ok: print(' '.join(a),'->',r.returncode,(r.stdout+r.stderr)[-1500:]); sys.exit(1)
    return r.stdout
run('git','fetch','-q','origin')
if run('git','rev-parse','-q','--verify','MERGE_HEAD',ok=(0,1)).strip()=='': run('git','merge','--no-commit','--no-ff','origin/main',ok=(0,1))
bad=run('git','diff','--name-only','--diff-filter=U').split(); print('conflicts',bad)
G=['GENE_HEURISTIC_RANKING.md','docs/gene_ledger.json','docs/GENE_RANKING_EVIDENCE.md']
assert set(bad)<=set(G),bad
M=run('git','rev-parse','MERGE_HEAD').strip()
run('git','checkout',M,'--',*G)
p=W+'/docs/gene_ledger.json'; d=json.load(open(p))
for b in d['reporting_batches']:
    if b.get('unverified'): continue
    assert b['build']['dirty'] is False
    tag='-'.join(b['path'][:-5].split('-')[-2:])
    b['unverified']=f"The immutable {tag} continuous result was built from clean {b['build']['commit']}. #8755 removed nusantara-reads-the-coast, which it prices: the engine now pays Indonesia's Coast adjacency itself, so the gene would have counted it twice. Its row is history."
open(p,'w').write(json.dumps(d,indent=2,ensure_ascii=False)+'\n')
run('python3','tools/genes.py','write'); print(run('python3','tools/genes.py','check').strip()[-70:])
m=json.loads(run('git','show',M+':docs/gene_ledger.json')); n=json.load(open(p))
g=lambda d:{x.get('tag') or x.get('gene'):x for x in d['genes']} if isinstance(d['genes'],list) else d['genes']
a,b=g(m),g(n); print('gone',set(a)-set(b),'new',set(b)-set(a),'changed',[k for k in b if a.get(k)!=b[k]])
r=run('git','diff',M,'--','GENE_HEURISTIC_RANKING.md').splitlines(); strip=lambda l:re.sub(r'^\|\s*\d+\s*\|','|',l[1:])
mi=[strip(l) for l in r if l.startswith('-') and l[:3]!='---']; pl=[strip(l) for l in r if l.startswith('+') and l[:3]!='+++']
print('ranking rows',len(mi),len(pl),'beyond the number:',[x[:60] for x in set(mi)^set(pl)])
run('git','add','docs','GENE_HEURISTIC_RANKING.md','src/ai/advanced/genes.rs','tools/genome_cost_floor.json')
left=[l for l in run('git','status','--short').splitlines() if l[1]!=' ']; print('unstaged',left[:5])
run('git','commit','-q','-m',"Merge remote-tracking branch 'origin/main' into the placement rules, with the gene table regenerated\n\nComputer: mbp-m5-max-128\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>")
pr=re.findall(r'\(#(\d+)\)',run('git','log','origin/main','-1','--format=%s','--','GENE_HEURISTIC_RANKING.md'))[-1]
f=S+'body8755.md'; t=open(f).read()
t=re.sub(r'Supersedes: #\d+ in',f'Supersedes: #{pr} in',t); t=re.sub(r'the \d+ rows below it change',f'the {len(pl)} rows below it change',t); t=re.sub(r"and #\d+'s batch results stay",f"and #{pr}'s batch results stay",t); open(f,'w').write(t); print('newest table change #'+pr)
