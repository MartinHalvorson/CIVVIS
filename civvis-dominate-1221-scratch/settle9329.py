# settle9329.py: merge main into #9329, keep both rules notes, new fingerprint; stop if main's anchor moved
import re,subprocess,os,sys
W='/Users/civvis/civvis-floods-enrich-their-floodplains-9856'; os.chdir(W); D='/Users/civvis/civvis-dominate-1221-scratch/'
def sh(*a,ok=True):
    p=subprocess.run(a,capture_output=True,text=True,stdin=subprocess.DEVNULL)
    if ok and p.returncode: sys.exit('%s %s'%(a[:3],(p.stdout+p.stderr)[-500:]))
    return p.stdout
sh('git','fetch','-q','origin','main'); subprocess.run(['git','merge','--abort'],capture_output=True)
if subprocess.run(['git','merge-base','--is-ancestor','origin/main','HEAD']).returncode==0: print('up to date'); sys.exit()
base=sh('git','merge-base','HEAD','origin/main').strip(); A=lambda r:re.findall(r'ANCHOR_(?:BEHAVIOUR_FNV: u64|DECISIONS: usize) = ([0-9a-fx_]+)',sh('git','show',r+':src/main.rs'))
if A(base)!=A('origin/main'): sys.exit('main moved the anchor: %s'%A('origin/main'))
subprocess.run(['git','merge','--no-commit','--no-ff','origin/main'],capture_output=True,text=True,stdin=subprocess.DEVNULL)
c=sh('git','diff','--name-only','--diff-filter=U').split(); T='crates/civvis-rules/src/rules/tests.rs'
if set(c)-{T}: sh('git','merge','--abort'); sys.exit('other clashes: %s'%c)
if c:
    s=open(T).read(); s=re.sub(r'<<<<<<< [^\n]*\n(.*?)(?:\|\|\|\|\|\|\| [^\n]*\n.*?)?=======\n(.*?)>>>>>>> [^\n]*\n',lambda m:m.group(2) if 'fnv1a64' in m.group(2) else m.group(2)+m.group(1),s,flags=re.S); open(T,'w').write(s)
print(sh('python3','tools/rules_fingerprint.py','--write').splitlines()[0]); sh('git','add',T); sh('git','commit','-q','-F',D+'mm9372.txt'); print(sh('git','diff','--stat','HEAD^2','HEAD'))
