# onet.py BINARY SEATDIR TURN GOAL [--explain]: replay one turn, print orders by kind and the explanation lines
import json,os,subprocess,sys,shutil,collections
B,d,t,g=os.path.abspath(sys.argv[1]),sys.argv[2].rstrip('/'),int(sys.argv[3]),sys.argv[4]; pat=sys.argv[5:] 
force=[x for l in open('/Users/civvis/CIVVIS/deploy/live-force-on.txt') for x in l.split('#')[0].replace(',',' ').split()]
LANE='/Users/civvis/CIVVIS/deploy/lane-force-on/%s.txt'%g
if os.path.exists(LANE): force+=[x for l in open(LANE) for x in l.split('#')[0].replace(',',' ').split()]
q='/private/tmp/claude-501/s/719078241382/scratchpad/onet/%s-%d'%(d.split('/')[-1][-8:],t); shutil.rmtree(q,ignore_errors=True); os.makedirs(q); d=os.path.abspath(d)
for m in os.listdir(d):
    if m!='events.jsonl': os.symlink(d+'/'+m,q+'/'+m)
with open(q+'/events.jsonl','w') as w:
    for l in open(d+'/events.jsonl',errors='ignore'):
        w.write(l)
        if '"kind":"state"' in l:
            e=json.loads(l)
            if e['turn']==t and not e.get('frame'): break
cmd=['nice','-n','15',B,'--mirror',q,'--turn',str(t),'--players','6','--victory',g,'--explain']
for x in force: cmd+=['--with',x]
p=subprocess.run(cmd,capture_output=True,text=True); J=json.loads([l for l in p.stdout.splitlines() if l.startswith('{')][-1])
for o in J['orders']:
    s=json.dumps(o)
    if any(w.lower() in s.lower() for w in pat): print('ORDER',s[:240])
for l in (p.stderr+'\n'+p.stdout).splitlines():
    if not l.startswith('{') and any(w.lower() in l.lower() for w in pat): print(l[:420])
