import re,collections,sys
sys.argv=['x','12.1']; exec(open('wheel3.py').read().split("if __name__")[0])
KEY=('Storm','Drought','Random Event','Volcano','Fertility','Fire','Meteor')
calls=collections.defaultdict(lambda:collections.defaultdict(list))
for g in ('races1','races2','std1','all1','war1','split6b'):
    for l in open(G+g+'/RandCalls.csv',errors='ignore'):
        c=l.rstrip('\n').split(', ')
        if len(c)>5 and any(k in c[5] for k in KEY): calls[g][int(c[0])].append((c[5],int(c[1]),int(c[2])))
def show(g,t):
    c=collections.Counter(a for a,b,d in calls[g][t]); p=[b for a,b,d in calls[g][t] if a=='Pick Storm Start Plot']; return dict(c),p
print('turns whose roll falls on the mild tornado slice')
n=0; T=collections.Counter()
for g,rolls,ev,row in games(('races1','races2','std1')):
    for t,(a,x) in sorted(rolls.items()):
        r=row.get(t)
        if a not in(2500,5000) or not r or r[8]>0: continue
        p=predict(x,int(r[13]),int(r[11])); e=ev.get(t)
        st=[b for a2,b,d in calls[g][t] if a2=='Pick Storm Start Plot']; T[(p if p in('Tornado Family',) else 'other', 'storm picked' if st else 'no storm picked','logged' if any('Storm' in z or 'Blizz' in z or 'Hurr' in z or 'Torn' in z for z in e or []) else 'not logged')]+=1
        if p=='Tornado Family' and n<14: n+=1; print(g,'t%d'%t,x,e,show(g,t),show(g,t+1)[0])
print(T)
for g in ('races1','races2','std1'):
    print(g,'start plots offered per pick',[(t,b,d) for t in sorted(calls[g]) for a,b,d in calls[g][t] if a=='Pick Storm Start Plot'][:40])
