import subprocess,json,re,sys,math
tags=sys.argv[1:]
names=subprocess.run(['git','log','--format=%h','--name-only','--diff-filter=A','--','docs/gene_screens/*.json'],capture_output=True,text=True).stdout.split('\n')
files=[]; c=None
for l in names:
    if re.fullmatch(r'[0-9a-f]{7,12}',l): c=l
    elif l.startswith('docs/gene_screens/') and '/fires/' not in l: files.append((c,l))
print(len(files),'screen files')
def walk(o,tag):
    if isinstance(o,dict):
        if o.get('tag')==tag and any('delta' in k or 'pp' in k for k in o): yield o
        for v in o.values(): yield from walk(v,tag)
    elif isinstance(o,list):
        for v in o: yield from walk(v,tag)
acc={t:[] for t in tags}
for c,f in files:
    s=subprocess.run(['git','show',c+':'+f],capture_output=True,text=True).stdout
    if not any('"%s"'%t in s for t in tags): continue
    docs=[]
    try: docs=[json.loads(s)]
    except Exception:
        for l in s.split('\n'):
            l=l.strip().rstrip(',')
            if any('"%s"'%t in l for t in tags):
                i=l.find('{')
                try: docs.append(json.loads(l[i:] if i>=0 else l))
                except Exception: pass
    for t in tags:
        for o in (x for d in docs for x in walk(d,t)):
            acc[t].append((f.split('/')[-1][:60],{k:(round(v,3) if isinstance(v,float) else v) for k,v in o.items() if not isinstance(v,(dict,list))}))
for t in tags:
    R=[(f,o) for f,o in acc[t] if 'win_delta_pp' in o and 'seats' in o]; L=[(f,o) for f,o in acc[t] if 'win_delta_pp' in o and 'seats' not in o]
    for nm,Q in(('whole batches',R),('per group',L)):
        w=[(o['win_delta_pp'],o['win_se_pp']) for f,o in Q if o.get('win_se_pp')]
        if w:
            W=sum(1/s**2 for _,s in w); m=sum(d/s**2 for d,s in w)/W; print(t,nm,'n',len(w),'pooled win %+.3f pp, se %.3f, z %.1f'%(m,W**-.5,m*W**.5), Q[-1][0][:10],'to',Q[0][0][:10])
    print('   keys',sorted(R[0][1]) if R else acc[t][:1])
