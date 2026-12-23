import json,subprocess,sys,re
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
g=sys.argv[1]; import glob
f=[f for f in glob.glob(S+'logs/*/events.jsonl') if g in f][0]; R={}
for b in('gp','em'):
    d=json.loads(subprocess.run([S+'live_divergence-'+b,f],capture_output=True,text=True).stdout); R[b]={q['turn']:(q['live'],q['sim']) for q in d['subsystems']['empire_favor_delta']['pairs']}
rows={}
for l in open(f,errors='replace'):
    if '"favor_sources"' in l: e=json.loads(l); rows[e['turn']]=e
for t in sorted(R['em']):
    l,n=R['em'][t]; o=R['gp'][t][1]
    if abs(o-n)>.5:
        a,b=rows.get(t),rows.get(t+1)
        if a and b: ca,cb=a.get('climate') or {},b.get('climate') or {}; print(t,'real',l,'before',o,'after',n,'| ours emitted',round((cb.get('co2_ours') or 0)-(ca.get('co2_ours') or 0),1),'world',round((cb.get('co2_total') or 0)-(ca.get('co2_total') or 0),1),re.findall(r'-\d+ from Carbon',b['favor_sources']),'coal',(a['strategic_resources'] or {}).get('RESOURCE_COAL'),'oil',(a['strategic_resources'] or {}).get('RESOURCE_OIL'))
