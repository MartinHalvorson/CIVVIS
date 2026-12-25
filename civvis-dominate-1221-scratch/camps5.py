import sys,csv,collections
B='/private/tmp/claude-501/s/585736061122/scratchpad/games/'
S={'NAVAL':5,'MELEE':7,'CAVALRY':12}; F={'NAVAL':10,'MELEE':15,'CAVALRY':25}
rows=[]
for d in sys.argv[1:]:
    camps=[]
    for r in csv.reader(open(B+d+'/Barbarians.csv'),skipinitialspace=True):
        if len(r)==4 and '-' in r[3]: camps.append((int(r[0]),r[1].replace('LOC_BARBARIAN_','').split('_')[0],r[3]))
    U=collections.defaultdict(list)
    for r in csv.reader(open(B+d+'/Barbarians_Units.csv'),skipinitialspace=True):
        if r and r[0].isdigit(): U[int(r[1])].append((int(r[0]),r[2].replace('LOC_UNIT_','').replace('_NAME','').lower()))
    print('==',d)
    for i,(t,k,p) in enumerate(camps):
        rec=('scout',)
        seq=[(a,b) for a,b in U[i] if a>t]; last=t-1; out=[]; n=0
        for a,b in seq:
            if b=='scout' or b in('skirmisher','ranger','spec_ops') : out.append('[%d %s]'%(a,b)); continue
            g=a-last; tag='=' if g==S[k] else ('FULL' if g==F[k] else '')
            out.append('%d%s(+%d%s)'%(a,b[:4],g,tag)); last=a
        print(' ',i,k,'t%d'%t,' '.join(out))
