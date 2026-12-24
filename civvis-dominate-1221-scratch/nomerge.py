"""nomerge.py PR...: stop my own ship jobs for these PRs and switch off their auto-merge; then show what is left armed."""
import json,os,signal,subprocess,sys
R='Civvis-operator/CIVVIS'
W={'9323':'civvis-a-held-prophet-learns-astrology-c0b1','9372':'civvis-working-plants-keep-their-fuel-f2f6','9410':'civvis-districts-stay-above-the-sea-e842'}
ps=[l.split(None,2) for l in subprocess.run(['ps','-axo','pid=,ppid=,command='],capture_output=True,text=True).stdout.splitlines()]
kids={}
for p,pp,c in ps: kids.setdefault(int(pp),[]).append(int(p))
def tree(p): return [q for k in kids.get(p,[]) for q in tree(k)]+[p]
for pr in sys.argv[1:]:
    for p,pp,c in ps:
        if (c.startswith('zsh ') or ' zsh ' in c[:12]) and ('ghship.zsh' in c or 'reland.zsh' in c) and W[pr] in c and '-c ' not in c[:16]:
            for q in tree(int(p)):
                try: os.kill(q,signal.SIGTERM); print('stopped',q,'for',pr)
                except ProcessLookupError: pass
    subprocess.run(['gh','pr','merge',pr,'-R',R,'--disable-auto'],stdin=subprocess.DEVNULL)
    s=json.loads(subprocess.run(['gh','pr','view',pr,'-R',R,'--json','state,autoMergeRequest'],capture_output=True,text=True,stdin=subprocess.DEVNULL).stdout)
    print('#'+pr,s['state'],'auto-merge','ON' if s['autoMergeRequest'] else 'off')
