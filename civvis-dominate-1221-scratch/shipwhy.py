import json,glob,os
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
for g,end in (('20261222T100111',111),('20261222T132436',51),('20261222T141223',135),('20261222T145845',51),('20261222T173518',91)):
    d=glob.glob(S+'civvis-*'+g+'*')[0]; last=None; print('##',g)
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if e.get('frame') or e['turn']==last or not end-11<=e['turn']<end: continue
        last=e['turn']; sh=[]
        for c in e['cities']:
            for y in c.get('buildable') or []:
                if y['t'] in('UNIT_GALLEY','UNIT_NORWEGIAN_LONGSHIP'): sh.append((c.get('name') or c['id'],y.get('p'),(c.get('producing') or c.get('production') or '')))
        g_=[y['g'] for c in e['cities'] for y in c.get('purchasable') or [] if y['t'] in('UNIT_GALLEY','UNIT_NORWEGIAN_LONGSHIP') and y.get('g')]
        print(e['turn'],'cd',e['era_countdown'],'short',e['normal_age_threshold']-e['era_score'],'gold',round(e['gold']),'+%d'%e['gold_per_turn'],'ship',str(sh)[:230],'buy',g_[:2])
