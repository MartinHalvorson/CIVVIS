import json,glob,collections
D='/Users/civvis/civvis-dominate-1221-scratch/logs/'
neg=collections.Counter(); g=collections.Counter(); needneg=0; n=0; sup=collections.Counter(); boards=0; bset=0; mood=collections.Counter(); odd=0
for f in sorted(glob.glob(D+'*/events.jsonl')):
    last={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l: e=json.loads(l); last[e['turn']]=e
    for t,e in last.items():
        boards+=1; hit=False
        for c in e['cities']:
            n+=1; a=c['amenities']; q=c['amenities_needed']
            if q<0: needneg+=1
            if a<0:
                hit=True; neg[a]+=1; g[f.split('/')[-2][-16:]]+=1; sup[a-q]+=1; mood[(c['happiness_yield_mult'])]+=1
                parts=sum(c[k] for k in c if k.startswith('amenities_') and k not in('amenities_needed','amenities_war_weariness','amenities_bankruptcy'))-c['amenities_war_weariness']-c['amenities_bankruptcy']
                odd+=parts!=a
        bset+=hit
print('city-turns',n,'below zero',sum(neg.values()),dict(neg)); print('boards',boards,'with one',bset,'games',len(g),g.most_common(8)); print('need<0',needneg,'surplus',sorted(sup.items())); print('host mood on them',dict(mood),'parts do not add up:',odd)
