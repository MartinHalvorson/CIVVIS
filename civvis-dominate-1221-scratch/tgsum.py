import json,collections
G=json.load(open('/Users/civvis/civvis-dominate-1221-scratch/tilegap.json')); C=collections.Counter(); R=collections.defaultdict(set)
for r,L,t,x,y,te,f,re,im,p,own,h,nb,D in G:
    k=(L,im,str(own),tuple(sorted(D.items()))); C[k]+=1; R[k].add(r)
for k,n in C.most_common(45): print(n,len(R[k]),*k)
