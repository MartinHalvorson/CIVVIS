from repairs_native import *
p=l/'slot-boards/civvis-t12-20261224T195337Z/events.jsonl';s={}
for r in p.open('rb'):
 if b'"kind": "state"' not in r:continue
 b=json.loads(r);t=b['turn']
 if t not in range(39,137) or b['frame']!=0:continue
 near=sorted((dis(xy(q),(15,14),74),q.get('kind')) for q in b['hostiles'] if q.get('x')!=None) or [(99,None)]
 local=sorted((dis(xy(q),(15,14),74),q['id'],q['moves']) for q in b['units'] if q.get('kind')=='UNIT_BUILDER') or [(99,0,0)]
 s[t]=(near[0],local[0])
print('minhostile',C.Counter(k[0][0] for k in s.values()));print('free?',[(i,j) for i,j in s.items() if j[0][0]>=4 and j[1][0]<=1][:7]);print('t96/97',s.get(96),s.get(97))
