import json,glob,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
for g in ('20261222T212600','20261222T100111','20261222T154244','20261222T174434','20261222T130308'):
    for d in sorted(glob.glob(S+'*'+g+'*')):
        last=None; prev=None; who=None; H={}
        for l in open(d+'/events.jsonl',errors='replace'):
            if who is None and '"kind": "seat"' in l: who=json.loads(l).get('leader'); print('##',g,who)
            if '"favor_sources"' not in l: continue
            e=json.loads(l)
            if e.get('frame') or e['turn']==last: continue
            last=t=e['turn']; ci=set(e['civics']) if isinstance(e['civics'],list) else set(e['civics'] or {})
            pp=any('POLITICAL_PHILOSOPHY' in str(c) for c in ci); ft=any('FOREIGN_TRADE' in str(c) for c in ci)
            blds=sum(1 for c in e['cities'] for b in (c.get('buildings') or []) if str(b if isinstance(b,str) else b.get('t')) in('BUILDING_MARKET','BUILDING_LIGHTHOUSE'))
            row=(e['trade_capacity'],ft,pp,blds)
            if 'CYRUS' in str(who) or 'NADER' in str(who):
                if row!=prev: print(t,'capacity',row[0],'foreign trade',ft,'political philosophy',pp,'markets/lighthouses',blds,'gov',e['government']); prev=row
            for c in e['cities']:
                o=c.get('original_owner',c.get('founder')); 
                if c['id'] not in H:
                    H[c['id']]=t
                    if t>5 and 'SULEIMAN' in str(who)+'' : print(t,'city',c.get('name'),'pop',c['pop'],'orig',o,'loy',c.get('loyalty'),c.get('loyalty_per_turn'))
        if last: print('last',last,[k for k in e['cities'][0] if 'own' in k or 'found' in k or 'orig' in k or 'occup' in k or 'loyal' in k] if e['cities'] else '')
