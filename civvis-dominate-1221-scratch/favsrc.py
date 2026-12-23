import json,glob,re,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
C=collections.Counter(); V=collections.defaultdict(collections.Counter); keys=None
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    last=None
    for l in open(f,errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if e['turn']==last: continue
        last=e['turn']
        if keys is None: keys=[k for k in e if any(w in k for w in ('favor','suz','alli','gov','polic'))]; print(keys); print(repr(e['favor_sources'][:400]))
        for m in re.finditer(r'([+-][\d.]+) (?:from )?([^\n\[]+)',e.get('favor_sources') or ''): C[m.group(2)[:44]]+=1; V[m.group(2)[:44]][m.group(1)]+=1
for k,n in C.most_common(40): print(n,k,dict(V[k].most_common(8)))
