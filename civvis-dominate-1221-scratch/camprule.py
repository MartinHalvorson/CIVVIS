import csv,sys,collections
C=collections.Counter(); bad=[]
for f in sys.argv[1:]:
    for r in csv.reader(open(f),skipinitialspace=True):
        if len(r)==7 and r[1].isdigit():
            t,after,want,added,land,dark,tr=map(int,r); before=after-added
            if t==1: print(f.split('/')[-2],'turn 1: target',dark*want/land,'a third',int(dark*want/land)*.33,'added',added); continue
            target=dark*want//land; pred=int(before<target); C['turns']+=1; C['predicted %d, added %d'%(pred,added)]+=1
            if pred!=added: bad.append((f.split('/')[-2],t,'before',before,'target %.2f'%(dark*want/land),'added',added,'dark',dark))
print(dict(C)); 
for b in bad[:60]: print(*b)
