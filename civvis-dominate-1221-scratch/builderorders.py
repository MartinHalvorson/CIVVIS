import json,sys
S='/Users/civvis/civvis-dominate-1221-scratch/'
r,uid,a,b=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]),int(sys.argv[4])
for l in open(S+f'logs/civvis-t12-{r}/decisions.jsonl',errors='replace'):
    d=json.loads(l); t=d['decision']['turn']
    if not a<=t<=b: continue
    o=[(x['verb'],x['x'],x['y']) for x in d.get('orders',[]) if x.get('kind')=='unit' and x.get('subject')==uid]
    inv={v:k for k,v in d['decision'].get('unit_ids',{}).items()}; me=inv.get(uid)
    na=[{k:v for k,v in x.items() if k!='unit'} for x in d['decision'].get('native_actions',[]) if str(x.get('unit'))==str(me)]
    print(t,d['decision'].get('frame'),o,na)
