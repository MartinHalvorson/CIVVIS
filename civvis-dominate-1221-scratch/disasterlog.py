# Game_RandomEvents.csv of real games: what each disaster did. disasterlog.py [FOLDER…]
import csv,glob,os,re,sys,collections,hashlib
G='/private/tmp/claude-501/s/585736061122/scratchpad/games/'; S=collections.defaultdict(lambda:collections.Counter()); used=[]; seen=set(); other=collections.Counter(); turns=0
for g in sys.argv[1:] or sorted(os.listdir(G)):
    p=G+g+'/Game_RandomEvents.csv'
    if not os.path.exists(p): continue
    L=[l.strip() for l in open(p,errors='ignore')][1:]; key=hashlib.md5('\n'.join(L[:40]).encode()).hexdigest()
    if key in seen or len(L)<40: continue
    seen.add(key); last=0; n=0
    for l in L:
        c=[x.strip() for x in l.split(',')]
        try: last=max(last,int(c[0]))
        except Exception: continue
        d=dict(re.findall(r'(Tiles Damaged|Pop Lost|Units Killed|Fertility Added|Severity) ?= ?(-?\d+)',l))
        if 'Pop Lost' in d:
            name=c[1]+(' '+re.sub(r'\(.*','',c[3]).strip() if c[1] not in('FLOOD',) else '')
            k=(c[1],int(d['Severity'])) if c[1]!='STORM' else (c[3],int(d['Severity']))
            s=S[k]; n+=1; s['events']+=1
            for a in ('Tiles Damaged','Pop Lost','Units Killed','Fertility Added'): s[a]+=int(d[a])
            s['with loss']+=int(d['Pop Lost'])>0
        else: other[c[1] if not c[1].isdigit() else 'row']+=1
    used.append((g,last,n)); turns+=last
print(used); print('other rows',other.most_common(14))
print('%-34s %3s %6s | a event: %6s %6s %6s %6s'%('class','sev','events','tiles','pop','units','fert'))
for k,s in sorted(S.items()): print('%-34s %3d %6d | %14.2f %6.2f %6.2f %6.2f'%(k[0][:34],k[1],s['events'],s['Tiles Damaged']/s['events'],s['Pop Lost']/s['events'],s['Units Killed']/s['events'],s['Fertility Added']/s['events']))
