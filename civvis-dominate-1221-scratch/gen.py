import json,glob,collections,re
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
def cube(x,y):
    q=x-((y-(y&1))//2); return q,-q-y,y
def dist(a,b):
    a,b=cube(*a),cube(*b); return max(abs(i-j) for i,j in zip(a,b))
import sqlite3,os
db=sqlite3.connect('file:'+os.path.expanduser("~/Library/Application Support/Sid Meier's Civilization VI/Firaxis Games/Sid Meier's Civilization VI/Cache/DebugGameplay.sqlite")+'?mode=ro',uri=True)
tags=collections.defaultdict(set)
for t,g in db.execute("select Type,Tag from TypeTags where Tag like 'CLASS_%_ERA'"): tags[t].add(g[6:-4])
c=collections.Counter(); w=collections.Counter(); kinds=collections.defaultdict(collections.Counter); far=collections.Counter()
for p in glob.glob(S+'logs/*/events.jsonl'):
    st=None; run=p.split('/')[-2]
    for l in open(p,errors='ignore'):
        if '"kind": "state"' in l: st=l; pst=None
        elif '"kind": "preview"' in l and st:
            if pst is None: pst=json.loads(st)
            e=json.loads(l); v=e['preview']; txt=json.dumps(v.get('defender_modifier_text') or {})
            at=(e['x'],e['y'])
            for r in pst.get('rivals') or []:
                d=[u for u in r.get('units') or [] if (u['x'],u['y'])==at and (u.get('combat') or 0)>0]
                if not d: continue
                g=[dist((u['x'],u['y']),at) for u in r['units'] if u.get('kind')=='UNIT_GREAT_GENERAL']
                has='from Great General' in txt; near=bool(g) and min(g)<=2
                c[(near,has)]+=1
                if has and not near: far[min(g) if g else None]+=1
                if near: kinds[(run,pst['turn']//10*10,d[0]['kind'],'/'.join(sorted(tags[d[0]['kind']])))][has]+=1
print('(general seen within 2, bonus named):',c,'| bonus named but none near, nearest:',far)
for k,x in sorted(kinds.items()): print(k,dict(x))
print('=====')
ERAS=['ANCIENT','CLASSICAL','MEDIEVAL','RENAISSANCE','INDUSTRIAL','MODERN','ATOMIC','INFORMATION','FUTURE']
era={}
te=dict(db.execute("select TechnologyType,EraType from Technologies")); ce=dict(db.execute("select CivicType,EraType from Civics"))
for u,t,cv in db.execute("select UnitType,PrereqTech,PrereqCivic from Units"): era[u]=ERAS.index((te.get(t) or ce.get(cv) or 'ERA_ANCIENT')[4:])
G=collections.defaultdict(lambda:[set(),set(),0]); both=collections.Counter(); own=collections.Counter(); com=collections.Counter(); names=collections.Counter()
for p in glob.glob(S+'logs/*/events.jsonl'):
    st=None; run=p.split('/')[-2]
    for l in open(p,errors='ignore'):
        if '"kind": "state"' in l: st=l; pst=None
        elif '"kind": "preview"' in l and st:
            if pst is None: pst=json.loads(st)
            e=json.loads(l); v=e['preview']; dt=json.dumps(v.get('defender_modifier_text') or {}); ats=json.dumps(v.get('attacker_modifier_text') or {}); at=(e['x'],e['y'])
            me=[u for u in pst.get('units') or [] if u['id']==e['unit']]
            if me:
                m=(me[0]['x'],me[0]['y'])
                for cls,kd in (('Comandante General','UNIT_COMANDANTE_GENERAL'),('Great General','UNIT_GREAT_GENERAL'),('Great Admiral','UNIT_GREAT_ADMIRAL')):
                    near=[u for u in pst['units'] if u['kind']==kd and dist((u['x'],u['y']),m)<=2]
                    has='from '+cls in ats
                    if near or has: own[(cls,'near' if near else 'none near','named' if has else 'not named',e['verb'])]+=1
                    if near and not has: names[(me[0]['kind'],kd,near[0].get('great_person',{}).get('individual') if near[0].get('great_person') else None)]+=1
            for r in pst.get('rivals') or []:
                d=[u for u in r.get('units') or [] if (u['x'],u['y'])==at and (u.get('combat') or 0)>0]
                if not d: continue
                k=d[0]['kind']; near=[u for u in r['units'] if u.get('kind')=='UNIT_GREAT_GENERAL' and dist((u['x'],u['y']),at)<=2]
                cn=[u for u in r['units'] if u.get('kind')=='UNIT_COMANDANTE_GENERAL' and dist((u['x'],u['y']),at)<=2]
                hasc='from Comandante General' in dt
                if cn or hasc: com[('near' if cn else 'none near','named' if hasc else 'not named')]+=1
                if hasc and 'from Great General' in dt: both['both named']+=1
                if len(near)==1:
                    g=G[(run,r['player'],near[0]['id'])]; has='from Great General' in dt; g[0 if has else 1].add(era.get(k,-1)); g[2]+=1
                elif len(near)>1: both[('several generals',dt.count('from Great General'))]+=1
print('our attackers',own); print(names); print('Comandante defending',com,both)
ok=bad=0
for k,(t,f,n) in sorted(G.items()):
    w=[s for s in range(1,8) if t<={s,s+1} and not f&{s,s+1}]
    ok+=n if w else 0; bad+=0 if w else n
    if not w: print('NO WINDOW',k,'named',[ERAS[i] for i in t],'not',[ERAS[i] for i in f],n)
print('blows by a single visible general that fit one two-era window:',ok,'of',ok+bad,'over',len(G),'generals')
