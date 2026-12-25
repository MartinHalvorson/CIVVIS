import sys,collections,statistics as st
for f in sys.argv[1:]:
    new={}; gone={}; dark=collections.defaultdict(list); stand=collections.defaultdict(list); seen={}; C=collections.Counter(); K=collections.Counter(); seeds=set(); age=[]; lag=[]; quick=[]
    for l in open(f,errors='ignore'):
        w=l.split()
        if l.startswith('CAMPNEW'): new[w[1],w[3]]=int(w[2]); seeds.add(w[1])
        elif l.startswith('CAMPS '): dark[int(w[2])].append(int(w[5])/int(w[6])); stand[int(w[2])].append(int(w[3]))
        elif l.startswith('BV ') and w[7]!='-':
            s=w[1].split('/')[0]
            for c in w[7].split(','):
                x,d,b=c.split(':')
                if b=='1': seen.setdefault((s,x),int(w[2]))
        elif l.startswith('CAMPGONE') and int(w[2])<=100:
            k=(w[1],w[3])
            if k not in new: C['no start']+=1; continue
            C[w[5]]+=1; K[w[6]]+=1; gone[k]=int(w[2]); age.append(int(w[2])-new[k])
            if k in seen: lag.append(int(w[2])-seen[k])
    n=len(seeds); print('==',f.split('/')[-1],n,'games; camps by t60 %.1f'%(sum(t<=60 for t in new.values())/n),'cleared by t20 %.1f t40 %.1f t60 %.1f t100 %.1f'%tuple(sum(t<=u for t in gone.values())/n for u in (20,40,60,100)))
    print('   by',{k:round(v/n,1) for k,v in C.items()},'| units',[(k,round(v/n,1)) for k,v in K.most_common(8)],'| median life of the cleared',st.median(age),'| from first sight',st.median(lag))
    # life by kaplan-like: camps that appeared by t26 and share gone 20, 40 turns later
    E=[(k,t) for k,t in new.items() if t<=26]; print('   camps of t1-26: gone within 20 turns %.0f%%, 40 turns %.0f%%'%tuple(100*sum(k in gone and gone[k]-t<=u for k,t in E)/len(E) for u in (20,40)), '| never seen by a major by t60 %.0f%%'%(100*sum(seen.get(k,999)>60 for k,t in E)/len(E)),'| seen: gone within 10 turns of it %.0f%%, 20 turns %.0f%%'%tuple(100*sum(k in gone and gone[k]-seen[k]<=u for k,t in E if k in seen)/max(1,sum(k in seen for k,t in E)) for u in (10,20)))
    print('   dark',{t:round(st.mean(dark[t]),2) for t in (10,14,20,30,40,60)},'standing',{t:round(st.mean(stand[t]),1) for t in (10,14,20,30,40,60)})
