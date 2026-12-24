import json,sys,os,collections,re
R=sys.argv[1]; lo=int(sys.argv[2]) if len(sys.argv)>2 else 0; b=os.path.basename(R.rstrip('/'))
kinds=collections.Counter(); 
F={'us':R+'/events.jsonl'}
for p in ('p1','p3','p5'): F[p]=f'{R}/{b}-{p}/events.jsonl'
if len(sys.argv)>3: F={k:v for k,v in F.items() if k in sys.argv[3].split(',')}
for k,f in F.items():
    c=collections.Counter(); ok=collections.Counter(); ex={}
    for l in open(f,errors='replace'):
        if len(l)>200000: continue
        try: e=json.loads(l)
        except ValueError: continue
        kinds[e.get('kind')]+=1
        if (e.get('turn') or 0)<lo: continue
        if e.get('kind') in('order','order_result','decision_applied','applied','action','ack'):
            good=e.get('ok') if 'ok' in e else e.get('success')
            key=(str(e.get('order') or e.get('action') or e.get('op') or e.get('type') or e.get('verb')),str(e.get('reason') or e.get('error') or e.get('why') or '')[:70])
            if good is False or (good is None and key[1]): c[key]+=1; ex.setdefault(key,(e.get('turn'),l[:260]))
            else: ok[key[0]]+=1
    print('==',k,'ok',sum(ok.values()),'failed',sum(c.values()))
    for (a,r),n in c.most_common(22): print('  ',n,'/',ok[a],a,'|',r,'| t',ex[(a,r)][0])
print(kinds.most_common(45))
