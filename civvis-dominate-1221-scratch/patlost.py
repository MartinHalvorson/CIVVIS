import json,glob,os,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
R=collections.Counter(); L=[]; allp=collections.Counter()
for d in sorted(glob.glob(S+'civvis-*')):
    g=os.path.basename(d)[7:]; v=json.load(open(d+'/summary.json')).get('victory_target'); off={}; ours=set(); last=None; tl={}
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last: continue
        last=t=e['turn']
        for u in e['units']:
            p=(u.get('great_person') or {}).get('individual')
            if p: ours.add(p)
        O=e['great_person_offers']
        if isinstance(O,dict):
            for k,o in O.items():
                i=o.get('individual'); 
                if not i: continue
                x=tl.setdefault(i,{'k':k[19:],'first':t,'last':t,'can':None}); x['last']=t; x['g']=(o.get('patron_gold'),e['gold'],round(e['gold_per_turn']))
                pg=o.get('patron_gold') or 9e9
                x.setdefault('best',9e9); x['best']=min(x['best'],pg/max(1,e['gold']))
                if o.get('can_patron_gold') and x['can'] is None: x['can']=(t,o['patron_gold'],round(e['gold']))
    for i,x in tl.items():
        if x['last']>=last-1: s='still open'
        else: s='ours' if i in ours else 'not ours'
        allp[(s,)]+=1
        if x['can']: R[s]+=1; 
        if x['can'] and s=='not ours': L.append((g,v,x['k'],i[24:],'offered',x['first'],x['last'],'affordable from',x['can']))
print('people we could afford with Gold:',dict(R)); print('all offers',dict(allp)); [print(z) for z in L]
