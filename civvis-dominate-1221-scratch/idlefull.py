import json,subprocess,sys
S='/Users/civvis/civvis-dominate-1221-scratch/'; B=S+sys.argv[1]; t=sys.argv[2]; drop=sys.argv[3].split(',') if len(sys.argv)>3 else []
force=[x for l in open('/Users/civvis/CIVVIS/deploy/live-force-on.txt') for x in l.split('#')[0].replace(',',' ').split()]
cmd=[B,'--mirror',S+f'idlecase-{t}','--turn',t,'--players','6','--victory','culture']
for g in force:
    if g not in drop: cmd+=['--with',g]
p=subprocess.run(cmd,capture_output=True,text=True); d=json.loads([l for l in p.stdout.splitlines() if l.startswith('{')][-1])
print([k for k in d]); print('order for city',[o for o in d['orders'] if o.get('subject')==524295])
for k,v in d.items():
    if k!='orders':
        s=json.dumps(v)
        for w in('524295','"city": 57','"city": 43','Bhavapura','settler','SETTLER'):
            i=s.find(w)
            if i>=0: print(k,w,'...',s[max(0,i-200):i+260])
e=p.stderr; print(len(e)); 
for l in e.splitlines():
    if 'Bhavapura' in l or 'ettler' in l: print('ERR',l[:400])
