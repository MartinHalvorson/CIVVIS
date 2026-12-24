import json,collections,statistics as st,math
S='/Users/civvis/civvis-dominate-1221-scratch/'
def R(f):
    o={}
    for l in open(S+f):
        r=json.loads(l); o[(r['seed'],r['seat'])]=r
    return o
a,b,c=R('pc3-plain.jsonl'),R('pc3-unique.jsonl'),R('pc3-pay.jsonl'); print(len(a),len(b),len(c),collections.Counter(r['agent'][:12] for r in a.values()).most_common(2))
def cmp(x,y,name):
    print('\n==',name,'wins by civ',{k:(sum(r['won'] for r in x.values() if r['civ']==k),sum(r['won'] for r in y.values() if r['civ']==k)) for k in sorted({r['civ'] for r in x.values()})})
    for t in (50,80,100,120,140,160):
        o=[]
        for f in('science','culture','food','production','gold','pop','techs','score'):
            G=collections.defaultdict(list); base=[]
            for k in x.keys()&y.keys():
                m=[m for m in x[k]['marks'] if m['turn']==t]; n=[n for n in y[k]['marks'] if n['turn']==t]
                if m and n and m[0]['alive'] and n[0]['alive']: G[k[0]].append(n[0][f]-m[0][f]); base.append(m[0][f])
            d=[st.mean(v) for v in G.values()]
            if len(d)<30: continue
            s=st.stdev(d)/math.sqrt(len(d)) or 1; o.append(f'{f} {st.mean(base):.1f} {100*st.mean(d)/st.mean(base):+.2f}% z{st.mean(d)/s:+.1f}')
        print(' t',t,len(d),' | '.join(o))
cmp(a,b,'plain -> unique'); cmp(b,c,'unique -> full pay'); cmp(a,c,'plain -> full pay')
