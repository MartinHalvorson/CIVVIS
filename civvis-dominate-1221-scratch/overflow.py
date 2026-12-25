# overflow.py LOGDIR...: what becomes of production beyond an item's cost
import csv,sys,collections
def rows(d):
    by=collections.defaultdict(list)
    for r in csv.reader(open(d+'/City_BuildQueue.csv',errors='ignore'),skipinitialspace=True):
        try: t=int(r[0]); a,cur,need,ov=float(r[2]),float(r[4]),float(r[5]),float(r[6])
        except Exception: continue
        by[r[1]].append((t,a,r[3],cur,need,ov))
    return by
if __name__=='__main__':
    for d in sys.argv[1:]:
        by=rows(d); add=lost=0; n=big=0; K=collections.Counter(); C=collections.Counter(); ex=[]; one=[0,0]; two=[0,0]
        for c,R in by.items():
            for i,(t,a,it,cur,need,ov) in enumerate(R):
                add+=a
                if cur>=need>0:
                    n+=1; e=cur-need; l=e-ov; first=abs(cur-a)<0.06   # finished in the turn it began
                    (one if first else two)[0]+=1; (one if first else two)[1]+=l
                    lost+=l; k=it.split('_')[0]; K[k]+=l; C[k]+=1
                    if l>40: big+=1; ex.append((round(l),t,c[14:],it,a,cur,need,ov))
        print(d.split('/')[-1],'cities',len(by),'production added %.0f, finished items %d, beyond cost and not carried %.0f = %.1f%%'%(add,n,lost,100*lost/add)); print('   finished in one turn: %d items lost %.0f; in more: %d items lost %.0f'%(*one,*two)); print('   by kind',{k:(round(v),C[k]) for k,v in K.most_common()}); 
        for e in sorted(ex,reverse=True)[:8]: print('     ',e)
