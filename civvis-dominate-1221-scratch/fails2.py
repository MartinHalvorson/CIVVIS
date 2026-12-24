import json,sys,os,collections,re
R=os.path.abspath(sys.argv[1]); b=os.path.basename(R.rstrip('/'))
tot=collections.Counter(); per=collections.defaultdict(collections.Counter); ex={}
for k,f in [('us',R+'/events.jsonl')]+[(p,f'{R}/{b}-{p}/events.jsonl') for p in('p1','p3','p5')]:
    good=collections.Counter()
    for l in open(f,errors='replace'):
        if len(l)>100000 or not re.search(r'"kind": ?"(order_failed|order_refused|operation_refused|blocked)"',l): continue
        e=json.loads(l)
        key=(e['kind'],)+tuple(str(e.get(x))[:46] for x in('order_kind','verb','unit_kind','order','op','operation','what','item','reason','why','error','detail') if e.get(x) is not None)
        tot[key]+=1; per[key][k]+=1; ex.setdefault(key,(k,e.get('turn')))
for key,n in tot.most_common(75): print(n,dict(per[key]),'first',ex[key],' | '.join(key))
