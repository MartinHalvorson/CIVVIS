import json,glob,os,re,collections
B=os.path.expanduser('~/civvis-dominate-1221-scratch/logs/*'); L=os.path.expanduser('~/civvis-civ6-runs/control/')
files=[f for f in glob.glob(L+'*/events.jsonl')+glob.glob(L+'*/*/events.jsonl')]
files+=[f for f in glob.glob(B) if f.endswith('.jsonl')]+glob.glob(B+'/events.jsonl')
n=0; tot=collections.Counter(); war=collections.Counter()
for f in sorted(set(files)):
    n+=1; seen=collections.defaultdict(set); atwar=collections.defaultdict(set)
    for line in open(f,errors='ignore'):
        if 'TWILIGHT_VALOR' not in line and 'LETTERS_OF_MARQUE' not in line: continue
        t=re.search(r'"turn": ?(\d+)',line)
        if not t: continue
        for c in ('TWILIGHT_VALOR','LETTERS_OF_MARQUE'):
            if c in line: seen[c].add(int(t.group(1)))
    for c,s in seen.items():
        tot[c]+=1; war[c]+=len(s)
        print(os.path.relpath(f,os.path.expanduser('~'))[-60:],c,min(s),max(s),len(s))
print(n,'logs',dict(tot),dict(war))
