import re,collections,sys
fF=float(sys.argv[1]); fV=float(sys.argv[2]); sys.argv=['x','10']; exec(open('wheel6.py').read().split("if __name__=='__main__'")[0])
O=[]
for g,rolls,ev,row in games(('races1','races2','std1')):
    for t,(a,x) in sorted(rolls.items()):
        r=row.get(t)
        if not r or r[8]>0: continue
        e=[z.strip('*') for z in ev.get(t,['-'])]; o=x-45*fF*r[13]-80*fV*r[11]
        if o>-120: O.append((round(o),[z for z in e if z!='Forest Fire'] or ['(fire)'],g,t,int(r[13]),int(r[11])))
lo,hi={},{}
for o,e,g,t,r,a in sorted(O):
    if o<1300: print(o,e,g,'t%d r%d a%d'%(t,r,a))
