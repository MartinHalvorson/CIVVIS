import json,glob,os,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
for d in sorted(glob.glob(S+'civvis-*')):
    last=None; run=os.path.basename(d)[7:]; sm=json.load(open(d+'/summary.json')); v=sm.get('victory_target'); rows=[]; found=None
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last: continue
        last=t=e['turn']; fr=e.get('founded_religion')
        if fr and not found: found=(t,fr)
        o=(e.get('great_person_offers') or {}).get('GREAT_PERSON_CLASS_PROPHET')
        if o and o.get('patron_faith') and not fr:
            hs=sum(x['type']=='DISTRICT_HOLY_SITE' and x['complete'] for c in e['cities'] for x in c['districts'])
            rows.append((t,o['individual'][24:],o['patron_faith'],o.get('patron_gold'),round(e['faith']),round(e['gold']),o.get('can_patron_faith'),hs,len(e.get('founded_religions') or []),sum(c.get('religion') not in(None,'') for c in e['cities'])))
    af=[r for r in rows if r[6] and r[4]>=r[2]]; ag=[r for r in rows if r[3] and r[5]>=r[3]]
    if af or ag: print(run,v,(sm.get('outcome') or {}).get('won'),'founded',found,'| affordable by Faith',len(af),'turns, by Gold',len(ag),'| first',(af or ag)[0],'| last',(af or ag)[-1])
