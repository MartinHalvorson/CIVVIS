from explain import *
r=next(r for t,r in cases.items()if t.endswith('020543Z'))
def decisions(path):
 return [json.loads(l)for l in gzip.open(path+'/020543.jsonl.gz')]
a={}
for name in ('before','after'):
 folder='plain-'+name
 replay('./'+name,folder,r,55,why=False)
 a[name]=decisions(folder)
 traced=decisions('example-'+name)[:len(a[name])]
 assert [q for q in a[name]if q[0]==55]==[q for q in traced if q[0]==55]
u,v=a.values()
assert len(u)==len(v)
diffs=[(t,f,[z for z in x if z not in y],[z for z in y if z not in x])for (t,f,x),(i,j,y)in zip(u,v,strict=True)if x!=y]
assert diffs==[(55,0,[['produce',65536,'UNIT_SETTLER',None,None]],[['produce',65536,'BUILDING_GRANARY',None,None]])]
print('without explanations',len(u),'frames, only change',diffs)
