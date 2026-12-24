# aim.py BINARY SEATDIR FROM TO STEP GOAL UNITID [EXTRA...]: which site a Settler is sent to, replayed turn by turn
import json,os,subprocess,sys,shutil,re
from concurrent.futures import ThreadPoolExecutor
B,d,a,b,st,g,u=os.path.abspath(sys.argv[1]),os.path.abspath(sys.argv[2]),int(sys.argv[3]),int(sys.argv[4]),int(sys.argv[5]),sys.argv[6],int(sys.argv[7]); extra=sys.argv[8:]
rd=lambda p:[x for l in open(p) for x in l.split('#')[0].replace(',',' ').split()] if os.path.exists(p) else []
force=rd('/Users/civvis/CIVVIS/deploy/live-force-on.txt')+rd('/Users/civvis/CIVVIS/deploy/lane-force-on/%s.txt'%g)
L=open(d+'/events.jsonl',errors='ignore').read().splitlines(True); at={}
for i,l in enumerate(L):
    if '"kind":"state"' in l:
        e=json.loads(l,strict=False)
        if not e.get('frame') and e['turn'] not in at: at[e['turn']]=(i,next(((x['x'],x['y']) for x in e['units'] if x.get('id')==u),None))
def one(t):
    if t not in at: return
    i,p=at[t]; q='/private/tmp/claude-501/s/719078241382/scratchpad/aim/%s-%s-%d'%(os.path.basename(B),d[-2:],t); shutil.rmtree(q,ignore_errors=True); os.makedirs(q)
    for m in os.listdir(d):
        if m!='events.jsonl': os.symlink(d+'/'+m,q+'/'+m)
    open(q+'/events.jsonl','w').writelines(L[:i+1])
    cmd=['nice','-n','15',B,'--mirror',q,'--turn',str(t),'--players','6','--victory',g,'--explain']+extra
    for x in force: cmd+=['--with',x]
    r=subprocess.run(cmd,capture_output=True,text=True); T=r.stderr+'\n'+r.stdout; row=[]
    for l in T.splitlines():
        if l.startswith('{') or 'ettler' not in l: continue
        c=re.search(r'civ6 \((\d+),(\d+)\)',l); c=c.groups() if c else ''
        if str(u) in l: row.append(re.sub(r'\[why\] t\d+ \w+/\w+ ','',l).split('|')[0].strip()[:34]+' -> %s,%s w%s'%(c[0],c[1],(re.search(r'worth ([\d.]+)',l) or [0,'?'])[1]) if c else l[:90])
        elif any(k in l for k in('no ranked site','stranded at','refused','refuses','abandon','safest')): row.append('* '+re.sub(r'\[why\] t\d+ \w+/\w+ ','',l)[:150])
    try: o=[(x['verb'],x.get('x'),x.get('y')) for x in json.loads([z for z in r.stdout.splitlines() if z.startswith('{')][-1])['orders'] if x.get('subject')==u]
    except Exception: o='FAILED '+r.stderr[-200:]
    shutil.rmtree(q,ignore_errors=True); return t,p,o,list(dict.fromkeys(row))
with ThreadPoolExecutor(3) as ex:
    for z in ex.map(one,range(a,b+1,st)):
        if z: print('t%d at %s orders %s'%(z[0],z[1],z[2])); [print('     ',r) for r in z[3]]; sys.stdout.flush()
