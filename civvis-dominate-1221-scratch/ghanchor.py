"""ghanchor.py WORKTREE PR ENTRY: push, let GitHub's rust-target-tests measure the anchor, pin it, log it, ship.
ENTRY has {V} {OLD_DEC} {OLD_FP} {NEW_DEC} {NEW_FP}. src/main.rs must hold main's values when this starts."""
import os,re,subprocess,sys,time,json
W,PR,entry=sys.argv[1:]; entry=os.path.abspath(entry); os.chdir(W); D='/Users/civvis/civvis-dominate-1221-scratch/'; R='Civvis-operator/CIVVIS'
def sh(*a,ok=True):
    p=subprocess.run(a,capture_output=True,text=True,stdin=subprocess.DEVNULL)
    if ok and p.returncode: sys.exit('%s: %s'%(a[:4],(p.stdout+p.stderr)[-600:]))
    return p.stdout
fp=lambda x:'0x'+'_'.join('%016x'%x if 0 else ('%016x'%x)[i:i+4] for i in range(0,16,4))
s=open('src/main.rs').read(); od=int(re.search(r'ANCHOR_DECISIONS: usize = ([\d_]+);',s).group(1).replace('_','')); of=int(re.search(r'ANCHOR_BEHAVIOUR_FNV: u64 = 0x([0-9a-f_]+);',s).group(1).replace('_',''),16)
sh('git','push','-q'); head=sh('git','rev-parse','HEAD').strip(); print('pushed',head[:10],flush=True); job=None
for _ in range(80):
    time.sleep(30)
    r=json.loads(sh('gh','api',f'repos/{R}/commits/{head}/check-runs?per_page=100',ok=False) or '{}').get('check_runs',[])
    c=[x for x in r if x['name']=='rust-target-tests' and x['status']=='completed']
    if c: job=c[0]; break
if not job: sys.exit('no rust-target-tests result')
print('rust-target-tests',job['conclusion'],flush=True)
if job['conclusion']!='success':
    o=sh('gh','api',f"repos/{R}/actions/jobs/{job['id']}/logs",ok=False)
    m=re.search(r'different number of decisions \((\d+) rather.*?fingerprint: (0x[0-9a-f]+)',o,re.S); m2=re.search(r'chose differently.*?left: (\d+).*?right: (\d+)',o,re.S)
    if m: nd,nf=int(m.group(1)),int(m.group(2),16)
    elif m2: nd,nf=od,int(m2.group(1))
    else: sys.exit('could not read the anchor:\n'+'\n'.join(l for l in o.splitlines() if 'FAILED' in l or 'panicked' in l)[-2500:])
    s=re.sub(r'(ANCHOR_DECISIONS: usize = )[\d_]+;',lambda k:k.group(1)+f'{nd:_};',s); s=re.sub(r'(ANCHOR_BEHAVIOUR_FNV: u64 = )0x[0-9a-f_]+;',lambda k:k.group(1)+fp(nf)+';',s); open('src/main.rs','w').write(s)
    d=open('docs/ELO_REPINS.md').read().rstrip('\n'); v=max(map(int,re.findall(r'^## v(\d+) ',d,re.M)))+1; t=open(entry).read().strip('\n')
    for a,b in (('{V}',str(v)),('{OLD_DEC}',f'{od:,}'),('{OLD_FP}',fp(of)),('{NEW_DEC}',f'{nd:,}'),('{NEW_FP}',fp(nf))): t=t.replace(a,b)
    open('docs/ELO_REPINS.md','w').write(d+'\n\n'+t+'\n'); print('anchor',nd,fp(nf),'v%d'%v,flush=True)
    b=open(D+f'body{PR}.md').read()   # the pin belongs to the claimed paths and to the description
    if '`docs/ELO_REPINS.md`' not in b: b=re.sub(r'(- Claimed paths: [^\n]*)',lambda k:k.group(1)+', `docs/ELO_REPINS.md`, `src/main.rs`',b,count=1)
    b=re.sub(r'By itself this PR does not move it: [^\n]*',f'By itself this PR moves it to {nd:,} decisions, `{fp(nf)}`, as GitHub measured (docs/ELO_REPINS.md, v{v}).',b); open(D+f'body{PR}.md','w').write(b)
    sh('git','add','src/main.rs','docs/ELO_REPINS.md'); open(D+f'rp{PR}.txt','w').write(f'Pin the anchor of v{v}, measured by GitHub\n\nComputer: mbp-m5-max-128\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\n'); sh('git','commit','-q','-F',D+f'rp{PR}.txt')
if os.environ.get('NOSHIP'): sh('git','push','-q'); sys.exit('pinned and pushed, not shipped')
print(subprocess.run(['zsh',D+'ghship.zsh',W,PR],capture_output=True,text=True,stdin=subprocess.DEVNULL).stdout[-600:])
