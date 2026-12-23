import sys,re,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
def leb(b,i):
    r=s=0
    while True:
        c=b[i]; i+=1; r|=(c&127)<<s; s+=7
        if c<128: return r,i
def sizes(p):
    b=open(p,'rb').read(); i=8; imports=0; out=[]; sec={}
    while i<len(b):
        t=b[i]; n,j=leb(b,i+1); sec[t]=sec.get(t,0)+n
        if t==2:
            c,k=leb(b,j)
            for _ in range(c):
                for _ in range(2):
                    l,k=leb(b,k); k+=l
                kind=b[k]; k+=1
                if kind==0: _,k=leb(b,k); imports+=1
                elif kind in(1,2):
                    if kind==1: k+=1
                    f,k=leb(b,k); _,k=leb(b,k)
                    if f&1: _,k=leb(b,k)
                else: k+=2
        if t==10:
            c,k=leb(b,j)
            for _ in range(c):
                l,k=leb(b,k); out.append(l); k+=l
        i=j+n
    return imports,out,sec
def names(p):
    d={}
    for l in open(p):
        a,_,n=l.rstrip('\n').partition(':'); d[int(a)]=n
    return d
def load(w,m):
    imp,sz,sec=sizes(w); nm=names(m); d=collections.Counter(); c=collections.Counter()
    for i,s in enumerate(sz):
        n=nm.get(i+imp,'?'); n=re.sub(r'\.llvm\.\d+$|\$\d+$','',n); d[n]+=s; c[n]+=1
    return d,c,sec
