import json,glob
S='/Users/civvis/civvis-dominate-1221-scratch/'
for g,n,ts,k in [('202908Z','Osaka',(101,103,119,121),'gold'),('123730Z','Adwa',(85,88,101),'gold'),('121758Z','Rouen',(200,203,213),'gold'),('161709Z','Edinburgh',(82,85,94),'gold'),('101856Z','Gori',(119,122,131),'gold'),('211604Z','Patna',(114,118,133),'faith'),('152134Z','Angkor Wat',(141,145,183),'culture'),('183345Z','Vimayapura',(158,161),'science')]:
    f=[x for x in glob.glob(S+'logs/*/events.jsonl') if g in x.split('/')[-2]][0]
    rows={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l: e=json.loads(l); rows.setdefault(e['turn'],e)
    print('\n##',g,n,rows[ts[0]].get('leader') or rows[ts[0]].get('civ'))
    prev=None
    for t in ts:
        c=[c for c in rows.get(t,{'cities':[]})['cities'] if c['name']==n]
        if not c: print(t,'absent'); continue
        c=c[0]; b=set(x[9:] for x in c['buildings'])
        print(t,'pop',c.get('pop'),k,round(c['yields'][k],1),'|',(c['yield_sources'] or {}).get(k,'').replace('\n',' | ')[:230],'| mood',c['happiness_yield_mult'],'making',c.get('producing'),c.get('production_turns'),'pil',[x[9:] for x in c.get('pillaged_buildings') or []])
        print('     ', 'buildings '+' '.join(sorted(b)) if prev is None else 'new '+' '.join(sorted(b-prev))+' gone '+' '.join(sorted(prev-b)),'| districts',[d.get('type','')[9:]+('*' if d.get('pillaged') else '')+('' if d.get('complete',True) else '?') for d in c.get('districts',[])],'| pol',[p[7:] for p in rows[t]['policies']] if t==ts[1] else '')
        prev=b
