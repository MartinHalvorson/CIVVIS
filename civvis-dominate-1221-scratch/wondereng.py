import json,glob,os
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'; J=[]
for d in sorted(glob.glob(S+'civvis-*')):
    last=None; run=os.path.basename(d); out=[]
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last: continue
        last=t=e['turn']
        g=[u['great_person'] for u in e['units'] if u.get('great_person') and u['great_person']['individual'].endswith(('IMHOTEP','GUSTAVE_EIFFEL'))]
        if not g: continue
        war=[r.get('player') or r.get('id') for r in e['rivals'] if r.get('at_war') and not r.get('is_minor')]
        w=[c['name'] for c in e['cities'] if (c.get('producing') or '').startswith('BUILDING_') and any(x in c['producing'] for x in('COLOSSEUM','APADANA','ANGKOR','JEBEL','ITZA','RUHR','OXFORD','TAJ','HERMITAGE','EIFFEL','BIG_BEN','ORSZ','MICHEL','CRISTO','POTALA','PETRA','HANGING','PYRAMID','STONEHENGE','TEMPLE_ARTEMIS','GREAT_','FORBIDDEN','BOLSHOI','BROADWAY','STATUE','PANAMA','TORRE','CASA','MAUSOLEUM','KILWA','ALHAMBRA','HUEY','MACHU','TERRACOTTA','VENETIAN','AMUNDSEN','ETEMEN','MAHABODHI','MEENAKSHI','KOTOKU','BASILS','HAGIA'))]
        out.append((t,[x['individual'][24:]+':'+str(x['charges']) for x in g],[x['can_activate'] for x in g],'war' if war else '',w)); J.append([run,t])
    if out:
        print(run[7:],len(out),'turns',out[0][0],'-',out[-1][0],'war',sum(bool(o[3]) for o in out),'wonder in production',sum(bool(o[4]) for o in out)); print('   ',out[0],out[len(out)//2],out[-1])
json.dump(J,open('/Users/civvis/civvis-dominate-1221-scratch/eng-jobs.json','w')); print(len(J))
