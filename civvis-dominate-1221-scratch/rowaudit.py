import sys,sqlite3,collections
sys.path.insert(0,'/Users/civvis/civvis-dominate-1221-scratch')
from effkinds import c,args,leaf,mt,eff,use
subj={m:(o,s) for m,o,s in c.execute('select ModifierId,OwnerRequirementSetId,SubjectRequirementSetId from Modifiers')}
want=sys.argv[1]
rows=collections.defaultdict(list)
for m,owners in use.items():
    for t,o in owners:
        if t==want:
            chain=[m]; 
            while args[chain[-1]].get('ModifierId') in mt and len(chain)<5: chain.append(args[chain[-1]]['ModifierId'])
            l=chain[-1]; e=(eff.get(mt.get(l)) or '?').replace('EFFECT_','')
            req=[x for y in chain for x in subj.get(y,()) if x]
            a=' '.join(f'{k}={v}' for k,v in args[l].items() if k!='ModifierId')
            rows[o].append((e,a,'/'.join(dict.fromkeys(req))))
for o in sorted(rows,key=str):
    print(o)
    g=collections.OrderedDict()
    for e,a,r in rows[o]: g.setdefault((e,r),[]).append(a)
    for (e,r),aa in g.items(): print('   ',e,'|',' ; '.join(aa)[:230],'|',r[:120])
