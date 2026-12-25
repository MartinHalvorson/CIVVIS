# the part of the wheel after floods and eruptions: offset = roll - 45*rivers - 80*active - natural-wonder volcanoes
import subprocess,sys,re,collections
s=open('/Users/civvis/civvis-dominate-1221-scratch/wheel.py').read(); s=s[:s.index("print('ranges'")]+s[s.index('one=['):s.index("print('other ranges'")]
exec(s)
O=[]; 
for x,a,g,t,e,r in one:
    if a not in(2500,5000) or r is None or g=='split6': continue
    act,nw,riv,cl,tot=r; O.append((x-45*riv-80*act,g,t,e,r,x))
print('games with natural-wonder volcanoes',{(g) for o,g,t,e,r,x in O if r[1]})
bad=collections.Counter(); 
for o,g,t,e,r,x in sorted(O):
    if r[1]: continue
    if o>=0: print(o,e or '-',g,'t%d'%t,'c%d'%r[3])
    else:
        # inside floods/eruptions: predicted event
        act,nw,riv,cl,tot=r; y=x; p=None
        for n,w in (('FLOOD0',20*riv),('FLOOD1',15*riv),('FLOOD2',10*riv),('ERUPTION0',40*act),('ERUPTION1',25*act),('ERUPTION2',15*act)):
            if y<w: p=n; break
            y-=w
        bad[(p,(e or ['-'])[0]) ]+=1
print('predicted v logged',sorted(bad.items()))
