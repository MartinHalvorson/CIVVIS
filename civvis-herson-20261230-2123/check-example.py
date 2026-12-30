from compare import *
cases=[q for q in cases if q['tag'].endswith('045335Z')]
for q in cases:
 a=load('control-example',q)
 b=run('after','example-after',q,76)
 print(q['tag'],len(a),len(b))
 assert len(a)==len(b)
 for u,v in zip(a,b):
  if u!=v:print(u[:3],routes(u),routes(v))
 print('after',[(v[1],routes(v))for v in b if routes(v)][-4:])
