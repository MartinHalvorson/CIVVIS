from machine import *
def trades(q):
 for l in gzip.open(q['file']):
  if len(l)>4800 or b'RESOURCE_COAL'not in l:continue
  v=json.loads(l); k=v['kind']
  if k in ('tiles_delta','map','state','combat_policy_applied'):continue
  if v.get("direction")=="sell"or v.get("order_kind")=="sell":continue
  yield v
if __name__=='__main__':
 data=[d for q in group(sys.argv[1]) for d in trades(q)]
 Path('receipts-'+sys.argv[1]+'.json').write_text(json.dumps(data))
 print(collections.Counter(v['kind']for v in data))
 for k in set(x['kind']for x in data):
  d=next(x for x in data if x['kind']==k)
  print(k,str(d)[:260])
