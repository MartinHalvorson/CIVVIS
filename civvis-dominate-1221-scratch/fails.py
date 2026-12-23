# fails.py VERB REASON: raw detail of failed orders, grouped by the fields that vary
import json,glob,collections,sys
want=sys.argv[1]; c=collections.Counter(); ex=[]
for f in sorted(glob.glob('*/events.jsonl')):
    for l in open(f,errors='replace'):
        if '"order_failed"' not in l and '"order_refused"' not in l and '"operation_refused"' not in l: continue
        if want not in l: continue
        try: e=json.loads(l)
        except Exception: continue
        if want not in (e.get('verb'),e.get('order'),e.get('op'),e.get('action')) and want not in json.dumps(e)[:600]: continue
        k=tuple((a,str(e.get(a))[:60]) for a in ('kind','reason','why','detail','what','improvement','value','unit_kind','unit_type','note') if e.get(a) not in (None,''))
        c[k]+=1
        if len(ex)<3 and e['kind']=='order_failed': ex.append(json.dumps(e)[:700])
for k,n in c.most_common(22): print(n,dict(k))
print('\n'.join(ex))
