import json,sys,glob,os
from collections import Counter,defaultdict
W=set(sys.argv[2].split(',')); n=int(sys.argv[3]) if len(sys.argv)>3 else 3
c=Counter(); ex=defaultdict(list)
for f in sorted(glob.glob(os.path.expanduser(sys.argv[1]))):
    for line in open(f,errors='ignore'):
        if not any(w in line for w in W): continue
        try: d=json.loads(line)
        except Exception: continue
        v=str(d.get('verb') or ''); 
        if d.get('kind') in('order_failed','order_refused','operation_refused','agent_error','war_refused','improve_refused') and (v.split(':')[0].split(';')[0] in W or d['kind'] in W):
            key=(d['kind'],v[:34],str(d.get('reason') or d.get('why') or d.get('detail') or d.get('note') or '')[:90])
            c[key]+=1
            if len(ex[key])<n: ex[key].append((os.path.basename(os.path.dirname(f))[-3:],line.strip()[:700]))
for k,v in c.most_common(30): print(v,k)
print()
for k,v in c.most_common(6):
    for e in ex[k][:1]: print(e)
