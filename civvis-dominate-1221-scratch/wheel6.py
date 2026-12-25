# wheel = 10 * occurrences * count * (1 + pct/100*degrees) * (1.3 until the first one). Fit degrees from the wheel's size; then replay every roll.
import re,collections,sys
sys.argv=['x','10']; exec(open('wheel3.py').read().split("if __name__")[0])
EV=[('FLOOD0',2,'r',20),('FLOOD1',1.5,'r',20),('FLOOD2',1,'r',20),('ERUPTION0',4,'a',0),('ERUPTION1',2.5,'a',0),('ERUPTION2',1.5,'a',0),('Significant Blizzard',8,1,0),('Crippling Blizzard',2,1,50),('Gradient Dust Storm',8,1,0),('Haboob Dust Storm',2,1,50),('Tornado Family',15,1,0),('Tornado Outbreak',3,1,50),('Category-4 Hurricane',15,1,0),('Category-5 Hurricane',3,1,50),('Major Drought',23,1,0),('Withering Drought',5,1,50),('Meteor Shower',6,1,0),('Jungle Fire',6,1,50),('Forest Fire',6,1,50)]
BO=1.3
def slices(r,a,d,had): return [(n,10*o*(r if c=='r' else a if c=='a' else 1)*(1+p/100*d)*(1 if n in had else BO)) for n,o,c,p in EV]
def total(*z): return sum(w for _,w in slices(*z))
def deg(tot,r,a,had):
    b=total(r,a,0,had); return (tot-b)/(total(r,a,1,had)-b)
if __name__=='__main__':
    for g,rolls,ev,row in games(('races1','races2')):
        had=set(); print(g,'turn wheel degrees CO2-total change climate')
        for t in sorted(set(rolls)|set(ev)):
            if t in rolls and t in row and rolls[t][0] not in(2500,5000,1):
                r=row[t]; print('  t%d %d d=%.3f co2 %d c%d'%(t,rolls[t][0],deg(rolls[t][0],r[13],r[11],had),r[2],r[8]),end=';')
            had|=set(z.strip('*') for z in ev.get(t,[]))
        print('\n   never happened',[e[0] for e in EV if e[0] not in had])
