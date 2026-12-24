import json,glob,os,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
C=collections.defaultdict(collections.Counter); near=collections.Counter(); rows=[]; cnt=collections.Counter()
for d in sorted(glob.glob(S+'civvis-*')):
    g=os.path.basename(d)[7:]; last=None; prev=None
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if e.get('frame') or e['turn']==last: continue
        last=t=e['turn']; age='heroic' if e.get('heroic_golden_age') else 'golden' if e['golden_age'] else 'dark' if e['dark_age'] else 'normal'
        if prev and e['world_era']!=prev['world_era']:
            s=prev['era_score']-prev['era_score_baseline']; n=prev['normal_age_threshold']-prev['era_score_baseline']; go=prev['golden_age_threshold']-prev['era_score_baseline']
            C[e['world_era']][age]+=1; gap_n=prev['normal_age_threshold']-prev['era_score']; gap_g=prev['golden_age_threshold']-prev['era_score']
            rows.append((g[4:19],t,e['world_era'],age,prev['era_score'],prev['normal_age_threshold'],prev['golden_age_threshold'],len(e['cities'])))
            if age=='dark': near['dark, short by %s'%('1-3' if gap_n<=3 else '4-8' if gap_n<=8 else '9+')]+=1
            if age=='normal': near['normal, short of golden by %s'%('1-3' if gap_g<=3 else '4-8' if gap_g<=8 else '9+')]+=1
        prev=e
for k in sorted(C): print('era',k,dict(C[k]))
print(near)
