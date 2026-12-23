"""repin.py WORKTREE ENTRY: measure what the anchor plays; if it moved, set both pins and append ENTRY to the log.
ENTRY is a file with {V} {OLD_DEC} {OLD_FP} {NEW_DEC} {NEW_FP}; '-' means: a move is not expected, stop."""
import os,re,subprocess,sys
W,entry=sys.argv[1:]; os.chdir(W)
env={**os.environ,'CARGO_PROFILE_CI_LTO':'off','CARGO_PROFILE_CI_CODEGEN_UNITS':'256'}
def run():
    p=subprocess.run(['cargo','test','--profile','ci','--locked','--bin','civvis','--','advanced_v1_plays'],capture_output=True,text=True,env=env); return p.returncode,p.stdout+p.stderr
def us(n): return f'{n:_}'
def fp(x): h=f'{x:016x}'; return '0x'+'_'.join(h[i:i+4] for i in range(0,16,4))
src=open('src/main.rs').read()
od=int(re.search(r'ANCHOR_DECISIONS: usize = ([\d_]+);',src).group(1).replace('_','')); of=int(re.search(r'ANCHOR_BEHAVIOUR_FNV: u64 = 0x([0-9a-f_]+);',src).group(1).replace('_',''),16)
nd,nf=od,of
for _ in range(3):
    c,o=run()
    if c==0 and re.search(r'1 passed',o): break
    m=re.search(r'different number of decisions \((\d+) rather.*?fingerprint: (0x[0-9a-f]+)',o,re.S); m2=re.search(r'left: (\d+)\s+right: (\d+)',o)
    if m: nd,nf=int(m.group(1)),int(m.group(2),16)
    elif 'chose differently' in o and m2: nf=int(m2.group(1))
    else: print(o[-3000:]); sys.exit('could not read the anchor')
    if entry=='-': sys.exit(f'moved to {nd} {fp(nf)}, not expected')
    s=open('src/main.rs').read()
    s=re.sub(r'(ANCHOR_DECISIONS: usize = )[\d_]+;',lambda k:k.group(1)+us(nd)+';',s); s=re.sub(r'(ANCHOR_BEHAVIOUR_FNV: u64 = )0x[0-9a-f_]+;',lambda k:k.group(1)+fp(nf)+';',s); open('src/main.rs','w').write(s)
else: sys.exit('the anchor did not settle')
if (nd,nf)==(od,of): print('anchor unchanged',od,fp(of)); sys.exit(0)
d=open('docs/ELO_REPINS.md').read().rstrip('\n'); v=max(map(int,re.findall(r'^## v(\d+) ',d,re.M)))+1
t=open(entry).read().strip('\n')
for a,b in (('{V}',str(v)),('{OLD_DEC}',f'{od:,}'),('{OLD_FP}',fp(of)),('{NEW_DEC}',f'{nd:,}'),('{NEW_FP}',fp(nf))): t=t.replace(a,b)
open('docs/ELO_REPINS.md','w').write(d+'\n\n'+t+'\n'); print('anchor moved to',nd,fp(nf),'entry',f'v{v}')
