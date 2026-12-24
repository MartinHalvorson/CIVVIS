import json,os,sys,collections
R=os.path.abspath(sys.argv[1]); b=os.path.basename(R)
for p in sys.argv[2].split(','):
    f=f'{R}/{b}-{p}/events.jsonl'; print('=====',p)
    lastp=lastg=None; n=0
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l:
            e=json.loads(l); ps=tuple(sorted(x.replace('POLICY_','') for x in e.get('policies') or [])); g=str(e.get('government')).replace('GOVERNMENT_','')
            if ps!=lastp or g!=lastg:
                print(f"t{e['turn']}.{e.get('frame') or 0} [{g}] {e.get('policy_change')} slots {e.get('policy_slots')} +{sorted(set(ps)-set(lastp or ()))} -{sorted(set(lastp or ())-set(ps))}"); lastp,lastg=ps,g
        elif ('policy_deck' in l[:700] or '"order_kind":"government"' in l) and len(l)<2500 and '"kind":"orders"' not in l:
            e=json.loads(l); print('      ',e.get('turn'),{k:(v if not isinstance(v,(str,list)) else str(v).replace('POLICY_','')[:230]) for k,v in e.items() if k not in('ctx','run','relay_utc','t','turn','ui')})
