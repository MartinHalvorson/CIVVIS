# attr.py FILE: attribute each mismatch to the smallest set of host modifiers (or their absence) that explains it
import json,re,collections,sys,itertools
rows=json.load(open(sys.argv[1]))
def t(x):
    if isinstance(x,dict):
        for v in x.values(): yield from t(v)
    elif isinstance(x,list):
        for v in x: yield from t(v)
    elif isinstance(x,str): yield re.sub(r'\[[A-Za-z_]+\]|\[COLOR_RED\]|\[ENDCOLOR\]','',x).strip()
for side,name in ((0,'attacker'),(1,'defender')):
    c=collections.Counter(); un=collections.Counter(); ex=collections.defaultdict(list)
    for run,ld,l in rows:
        off=round(l['model'][side]-l['host'][side])
        if off==0: continue
        ms=[]
        for a in t(l[name+'_text']):
            m=re.search(r'([+-]?\d+)',a)
            if m and int(m[1]): ms.append((int(m[1]),re.sub(r'[+-]?\d+','#',a)[:52]))
        hit=None
        for n in (1,2):
            s=[tuple(sorted(a for _,a in k)) for k in itertools.combinations(ms,n) if sum(v for v,_ in k)==-off]
            if s: hit=' / '.join(sorted({' + '.join(x) for x in s})); break
        if hit: c[hit]+=1
        else:
            k=(l['civs'][side],off); un[k]+=1; ex[k].append((run[-14:],l['turn'],l['unit'],l['defender'],'R' if l['ranged'] else 'M',l['host'][side],l['model'][side],[f"{v:+d}{a.replace('#','').strip()[:18]}" for v,a in ms]))
    print('==',name,'missing on our side:')
    for k,v in c.most_common(24): print('  ',v,k)
    print('   not explained',sum(un.values()))
    for k,v in un.most_common(16): print('     ',v,k,ex[k][len(ex[k])//2])
