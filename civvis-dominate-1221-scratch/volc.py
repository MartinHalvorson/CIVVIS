import re,collections
from wheellib import G
for g in ('races1','races2','std1','split6b','all1','war1'):
    rows={}; rc=collections.defaultdict(list); er=collections.defaultdict(list)
    for l in open(G+g+'/Game_RandomEvents.csv',errors='ignore'):
        if re.match(r'\d+, \d+, -?\d+, ',l):
            c=[float(x) for x in l.split(',') if x.strip()]; rows[int(c[0])]=(int(c[11]),int(c[9]),int(c[10]))
        k=[z.strip() for z in l.split(',')]
        if len(k)>4 and 'ERUPTION' in k[1]: er[int(k[0])].append(k[2][-12:]+' '+k[3])
    for l in open(G+g+'/RandCalls.csv',errors='ignore'):
        c=l.rstrip('\n').split(', ')
        if len(c)>5 and 'olcano' in c[5]: rc[int(c[0])].append((c[5].replace(' Roll',''),int(c[1]),int(c[2])))
    print(g); prev=None
    for t in sorted(set(rc)|set(er)):
        a=[x for x in rc[t] if x[0]=='Active Volcano']; o=[x for x in rc[t] if x[0]!='Active Volcano']
        key=(a[0][1] if a else None,rows.get(t))
        if key!=prev or o or er[t]: print('  t%d range %s value %s  row(active,total,nw)=%s  %s %s'%(t,a[0][1] if a else '-',[x[2] for x in a],rows.get(t),o,er[t] or ''))
        prev=key
