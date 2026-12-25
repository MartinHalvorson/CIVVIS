from droughtplots import *
import re
C={'single-20261224T214233Z':'races1','single-20261224T225040Z':'races2'}
real={'races1':[(17,5),(25,5),(44,5),(61,5),(69,5)],'races2':[(27,7),(30,7),(39,9)]}
cen={'races1':[(59,38),(58,38)],'races2':[(60,11),(59,16),(58,16)]}
for run,g in C.items():
    B=board(run,131)
    for c in cen[g]:
        print(g,c,[(B[q]['t'][8:],B[q].get('f'),'fw' if B[q].get('fw') else '','ri' if B[q].get('ri') else '',B[q].get('r'),B[q].get('o'),B[q].get('ct','')[10:]) for q in [c]+ring(*c) if q in B])
    land=lambda p:p and not p.get('w')
    tests={
     'no feature, no river':lambda p:land(p) and not p.get('f') and not p.get('ri'),
     'no feature, no fresh water':lambda p:land(p) and not p.get('f') and not p.get('fw'),
     'same, not desert/snow':lambda p:land(p) and not p.get('f') and not p.get('fw') and 'DESERT' not in p['t'] and 'SNOW' not in p['t'],
     'no feature, no fw, no mountain':lambda p:land(p) and not p.get('f') and not p.get('fw') and 'MOUNTAIN' not in p['t'],
     'no fresh water at all':lambda p:land(p) and not p.get('fw'),
     'no feature or resource':lambda p:land(p) and not p.get('f') and not p.get('r'),
     'no feature, res, fw':lambda p:land(p) and not p.get('f') and not p.get('r') and not p.get('fw')}
    for n,f in tests.items():
        S={k for k in B if f(B[k]) and all(f(B.get(q)) for q in ring(*k))}
        print('   ',n,len(S),'centres in it',[c in S for c in cen[g]],' centre flat grass/plains',sum(B[k]['t'] in('TERRAIN_GRASS','TERRAIN_PLAINS') for k in S),'grass/plains any',sum(('GRASS' in B[k]['t'] or 'PLAINS' in B[k]['t']) and 'MOUNT' not in B[k]['t'] for k in S))
    print('   real numbers of candidates',real[g])
