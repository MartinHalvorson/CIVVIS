# congressdraw.py: which three resolutions each logged Congress draw names (database order), beside the two that sat
import sqlite3,os,collections,itertools
G='/private/tmp/claude-501/s/585736061122/scratchpad/games/'
c=sqlite3.connect('/private/tmp/claude-501/s/719078241382/scratchpad/dg.sqlite')
R=[r for r in c.execute('select r.ResolutionType,r.EarliestEra,r.LatestEra from Resolutions r order by rowid')]
if __name__=='__main__':
    print(c.execute("select sql from sqlite_master where name='Resolutions'").fetchone()[0])
    for r in c.execute('select * from Resolutions order by rowid'): print(r)
EV={}
for g in sorted(os.listdir(G)):
    if not os.path.exists(G+g+'/World_Congress.csv') or not os.path.exists(G+g+'/RandCalls.csv'): continue
    D=collections.OrderedDict(); S=collections.OrderedDict()
    for l in open(G+g+'/RandCalls.csv',errors='ignore'):
        x=l.rstrip('\n').split(', ')
        if len(x)>5 and 'World Congress Resol' in x[5]: D.setdefault(int(x[0]),[]).append((int(x[1]),int(x[2])))
    for l in open(G+g+'/World_Congress.csv',errors='ignore'):
        x=[y.strip() for y in l.split(',')]
        if len(x)>2 and x[1]=='VOTES' and x[2].startswith('WC_RES') and x[2] not in S.setdefault(int(x[0]),[]): S[int(x[0])].append(x[2])
    EV[g]=(D,S)
    if __name__=='__main__':
        for t in D: print(g,t,D[t],[s[7:] for s in S.get(t,[])])
