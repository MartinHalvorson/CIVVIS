# fogtargets.py OUT BINARY...: replay early Settler turns of many games; was each site an unseen tile, and what did it turn out to be?
import json,os,subprocess,sys,shutil,re,glob,random,collections
from concurrent.futures import ThreadPoolExecutor
out=sys.argv[1]; Bs=sys.argv[2:]; SC='/private/tmp/claude-501/s/719078241382/scratchpad/fogt/'
rd=lambda p:[x for l in open(p) for x in l.split('#')[0].replace(',',' ').split()] if os.path.exists(p) else []
force=rd('/Users/civvis/CIVVIS/deploy/live-force-on.txt')
SKIP='122015 123100 123528 123958 134336 134849 143717 144144 144532 145329 150332 152154 152916 153433 162934 163537 173400 174336 174857 175532 180656 182845 213953 222026 224507 231945'.split()
seats=[f[:-13] for f in glob.glob(os.path.expanduser('~/civvis-civ6-runs/hotseat/single-*/single-*-p*/events.jsonl')) if not any('T%sZ'%s in f for s in SKIP)]+[f[:-13] for f in glob.glob(D+'/logs/*/events.jsonl')] if (D:='/Users/civvis/civvis-dominate-1221-scratch') else []
random.seed(7); random.shuffle(seats)
WET=('OCEAN','COAST','LAKE')
def load(d):
    L=open(d+'/events.jsonl',errors='ignore').read().splitlines(True); first={}; last={}; turn=0; st={}
    for i,l in enumerate(L):
        if '"plots"' in l or '"state"' in l:
            try: e=json.loads(l,strict=False)
            except Exception: continue
            turn=e.get('turn',turn)
            if e.get('kind') in('tiles','tiles_delta'):
                for p in (e['plots'] if isinstance(e.get('plots'),list) else []):
                    if p.get('t') is None: continue
                    k=(p['x'],p['y']); first.setdefault(k,turn); last[k]=str(p['t'])
            elif e.get('kind')=='state' and not e.get('frame') and e['turn'] not in st and any('SETTLER' in json.dumps(u) for u in e.get('units') or []): st[e['turn']]=i
    return L,first,last,st
def one(job):
    d,L,t,i,B=job; q=SC+'%s-%s-%d'%(os.path.basename(B),os.path.basename(d),t); shutil.rmtree(q,ignore_errors=True); os.makedirs(q)
    for m in os.listdir(d):
        if m!='events.jsonl': os.symlink(d+'/'+m,q+'/'+m)
    open(q+'/events.jsonl','w').writelines(L[:i+1])
    cmd=['nice','-n','15',B,'--mirror',q,'--turn',str(t),'--players','6','--victory','civvis','--explain']
    for x in force: cmd+=['--with',x]
    r=subprocess.run(cmd,capture_output=True,text=True); shutil.rmtree(q,ignore_errors=True); got=set()
    for l in (r.stderr+'\n'+r.stdout).splitlines():
        if 'ettler marching to' in l or 'ettler HELD short' in l:
            c=re.search(r'civ6 \((\d+),(\d+)\)',l)
            if c: got.add((int(c.group(1)),int(c.group(2))))
    return os.path.basename(B),os.path.basename(d),t,sorted(got),r.returncode
C=collections.defaultdict(collections.Counter); F=open(out,'w'); n=0
for d in seats[:int(os.environ.get('N','70'))]:
    try: L,first,last,st=load(d)
    except Exception as e: print('skip',d[-40:],e); continue
    ts=[t for t in sorted(st) if 12<=t<=70]; ts=ts[::max(1,len(ts)//15)][:15]
    with ThreadPoolExecutor(4) as ex:
        for b,s,t,got,rc in ex.map(one,[(d,L,t,st[t],B) for t in ts for B in Bs]):
            C[b]['replays']+=1; C[b]['failed']+=rc!=0
            for k in got:
                seen=first.get(k,999)<=t; w=last.get(k); kind='seen' if seen else 'never seen' if w is None else 'fog, sea' if any(x in w for x in WET) else 'fog, mountain' if 'MOUNTAIN' in w else 'fog, land'
                C[b][kind]+=1; F.write(json.dumps([b,s,t,k,kind])+'\n')
    n+=1; F.flush()
print(n,'seats'); [print(b,dict(c)) for b,c in C.items()]
