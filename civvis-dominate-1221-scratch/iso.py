"""iso.py WORKTREE [FILE OLD NEW]: what the anchor plays, optionally with OLD replaced by NEW in FILE (put back after)."""
import os,re,subprocess,sys
W=sys.argv[1]; os.chdir(W); edit=sys.argv[2:]
env={**os.environ,'PATH':os.path.expanduser('~/.cargo/bin')+':'+os.environ['PATH'],'CARGO_PROFILE_CI_LTO':'off','CARGO_PROFILE_CI_CODEGEN_UNITS':'256'}
before=None
if edit:
    before=open(edit[0]).read(); assert before.count(edit[1])==1,before.count(edit[1])
    open(edit[0],'w').write(before.replace(edit[1],edit[2]))
try:
    p=subprocess.run(['nice','-n','10','cargo','test','--profile','ci','--locked','--bin','civvis','--','advanced_v1_plays'],capture_output=True,text=True,env=env); o=p.stdout+p.stderr
finally:
    if before is not None: open(edit[0],'w').write(before)
m=re.search(r'different number of decisions \((\d+) rather.*?fingerprint: (0x[0-9a-f]+)',o,re.S)
if re.search(r'1 passed',o): print('same as pinned')
elif m: print('moved:',m.group(1),m.group(2))
elif 'chose differently' in o: print('same count, other choices',re.findall(r'left: (\d+)',o))
else: print(o[-2500:])
