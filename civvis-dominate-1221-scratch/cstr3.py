# isolate each term of a city's strength on our own city-turns with nothing else going on
import json,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; R='/Users/civvis/CIVVIS/data/'
U=json.load(open(R+'units.json')); C=collections.Counter; rows=json.load(open(S+'cstr.json'))
WALL={'BUILDING_WALLS','BUILDING_CASTLE','BUILDING_STAR_FORT','BUILDING_TSIKHE'}
def nd(r,skip=()): return sum(1 for d in r['ds'] if d['complete'] and not d['pillaged'] and d['type'] not in('DISTRICT_CITY_CENTER','DISTRICT_WONDER') and d['type'] not in skip)
clean=[r for r in rows if not r['gar'] and r['dmg']==0 and not r['pal'] and r['ter']]
def t(name,sel,key):
    c=collections.defaultdict(C)
    for r in clean:
        if sel(r): c[key(r)][round(r['d']-max(r['best']-10,10),1)]+=1
    print('##',name)
    for k,v in sorted(c.items(),key=str): print('  ',k,sum(v.values()),v.most_common(6))
nowall=lambda r:not (set(r['b'])&WALL)
t('hills, no walls, no districts',lambda r:nowall(r) and nd(r)==0 and r['best'] in(20,36,45,46,55),lambda r:r['ter'][0]+' '+str(r['ter'][1]))
t('best unit, flat no walls no districts',lambda r:nowall(r) and nd(r)==0 and 'HILLS' not in r['ter'][0],lambda r:r['best'])
t('walls, flat no districts',lambda r:nd(r)==0 and 'HILLS' not in r['ter'][0],lambda r:tuple(sorted(set(r['b'])&WALL))+(r['mw'],r['wd']>0))
t('district count, flat, no walls',lambda r:nowall(r) and 'HILLS' not in r['ter'][0],lambda r:nd(r))
t('single district type',lambda r:nowall(r) and nd(r)==1 and 'HILLS' not in r['ter'][0],lambda r:[d['type'] for d in r['ds'] if d['type'] not in('DISTRICT_CITY_CENTER','DISTRICT_WONDER')][0])
clean=[r for r in rows if not r['gar'] and r['dmg']==0 and r['pal'] and r['ter']]
t('palace by government, flat no walls no districts',lambda r:nowall(r) and nd(r)==0 and 'HILLS' not in r['ter'][0],lambda r:r['gov'])
