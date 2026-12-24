# why.py BINARY: replay the turns a Flood Barrier was first ordered, with the decider's own reasons
import json,os,subprocess,sys,shutil
B=os.path.abspath(sys.argv[1]); H=os.path.expanduser('~/civvis-civ6-runs/hotseat/'); SC='/private/tmp/claude-501/s/719078241382/scratchpad/'
force=[t for l in open('/Users/civvis/CIVVIS/deploy/live-force-on.txt') for t in l.split('#')[0].replace(',',' ').split()]
want=sys.argv[2:] or ['BUILDING_FLOOD_BARRIER']
for r,s in(('124449','p1'),('124449','p5'),('140811','p3'),('124449','p3')):
    d=H+'single-20261224T%sZ/single-20261224T%sZ-%s/'%(r,r,s); first={}
    for l in open(d+'decisions.jsonl',errors='ignore'):
        try: e=json.loads(l)
        except Exception: continue
        D=e.get('decision') or {}; t=e.get('turn') or D.get('turn')
        for o in e.get('orders') or D.get('orders') or []:
            if o.get('kind')=='produce' and o.get('verb')in want: first.setdefault(o['subject'],(t,D.get('frame') or e.get('frame') or 0))
    for cid,(t,fr) in first.items():
        q=SC+'why-%s-%s-%s'%(r,s,cid); shutil.rmtree(q,ignore_errors=True); os.makedirs(q)
        for n in os.listdir(d):
            if n!='events.jsonl': os.symlink(d+n,q+'/'+n)
        with open(q+'/events.jsonl','w') as w:
            for l in open(d+'events.jsonl',errors='ignore'):
                w.write(l)
                if '"kind":"state"' in l:
                    e=json.loads(l)
                    if e['turn']==t and (e.get('frame') or 0)>=fr: break
        cmd=['nice','-n','15',B,'--mirror',q,'--turn',str(t),'--players','6','--victory','diplomatic','--explain']
        for g in force: cmd+=['--with',g]
        p=subprocess.run(cmd,capture_output=True,text=True,timeout=300); out=p.stdout+p.stderr
        print('==',r,s,cid,'t%s frame %s'%(t,fr),'exit',p.returncode,len(out)); open(SC+'why-%s-%s-%s.out'%(r,s,cid),'w').write(out)
        for l in out.splitlines():
            if 'arrier' in l and len(l)<1200: print('   ',l[:700])
        shutil.rmtree(q,ignore_errors=True)
