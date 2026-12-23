import json,sys
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; sys.path.insert(0,S+'all/tools'); import civ6_yield_drift as y
rank={r[0][7:]:r for r in json.load(open(S+'rank-all.json')) if isinstance(r[2],list)}
def suz(s): return sorted(m['civ'][13:] for m in s.get('minors') or [] if m.get('suzerain') in (0,s.get('player'),s.get('local_player')) and m.get('suzerain') is not None)
for w,k in [('KUBLAI_KHAN_MONGOLIA','OIL'),('KUBLAI_KHAN_MONGOLIA','URANIUM'),('ELEANOR_FRANCE','OIL'),('TOKUGAWA','URANIUM'),('JADWIGA','NITER'),('SHAKA','IRON'),('GITARJA','IRON'),('LAURIER','COAL'),('GILGAMESH','NITER'),('KUPE','HORSES')]:
    st=y.load_states(S+'logs/'+rank[w][1]); prev=None; ps=None; print('==',w,k)
    for t in sorted(st):
        s=st[t]; v=s['strategic_resource_income'].get('RESOURCE_'+k,0); z=suz(s)
        if prev is not None and v!=prev:
            print(' ',t,prev,'->',v,'suz+',sorted(set(z)-set(ps)),'suz-',sorted(set(ps)-set(z)),'cities',len(s['cities']),'stock',(s.get('strategic_resources') or {}).get('RESOURCE_'+k))
        prev,ps=v,z
s=st[max(st)]; m=s['minors'][0]; print({k:m[k] for k in m if k not in('cities','quests')}); print(sorted(s)[:200])
