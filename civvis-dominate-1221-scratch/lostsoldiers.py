# soldiers and civilians a real computer seat loses, by kind and turn. lostsoldiers.py RUN,RUN
import json,glob,os,re,sys,collections
H=os.path.expanduser('~/civvis-civ6-runs/hotseat/'); T=(20,40,60,80,100)
CIV={'SETTLER','BUILDER','TRADER','SPY','ARCHAEOLOGIST','NATURALIST','ROCK_BAND'}; REL={'MISSIONARY','APOSTLE','INQUISITOR','GURU','WARRIOR_MONK'}
tot=collections.defaultdict(collections.Counter); kinds=collections.Counter(); n=0; keys=collections.Counter(); per={}
for run in sys.argv[1].split(','):
    for f in sorted(glob.glob(H+run+'/*-p*/events.jsonl')):
        if os.path.getsize(f)<5e6: continue
        n+=1; seen=set(); c=collections.Counter()
        for l in open(f,errors='ignore'):
            if '"kind":"unit_lost"' not in l: continue
            e=json.loads(l,strict=False)
            if e.get('kind')!='unit_lost' or e['turn']>100: continue
            if e.get('unit') in seen: keys['same unit twice']+=1; continue
            seen.add(e.get('unit')); keys.update(k for k in e); k=(e.get('unit_kind') or '?').replace('UNIT_','')
            g='great' if k.startswith('GREAT_') else 'civilian' if k in CIV else 'religious' if k in REL else 'soldier'
            for t in T:
                if e['turn']<=t: tot[t][g]+=1
            if g=='soldier': kinds[k]+=1; c[(e['turn']-1)//20]+=1
        per[re.search(r'T(\d+)Z-p(\d)',f).group(0)]=dict(sorted(c.items()))
print('seats',n,'fields',keys.most_common(20))
for t in T: print('t%d a seat'%t,{k:round(v/n,1) for k,v in tot[t].items()})
print('soldiers by kind',kinds.most_common(20)); print('soldiers lost per 20 turns, by seat',per)
