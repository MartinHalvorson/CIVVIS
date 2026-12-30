from compare import *
for i,q in enumerate(cases):
 if not q['tag'].endswith(('045335Z','231750Z','194046Z','232724Z','204824Z','072744Z','105534Z')):continue
 a=run('before','control-example',q,99)
 b=run('after','example-after',q,99)
 print(q['tag'],len(a),len(b))
 assert len(a)==len(b)
 for u,v in zip(a,b):
  if routes(u)!=routes(v):print(u[:3],routes(u),routes(v))
