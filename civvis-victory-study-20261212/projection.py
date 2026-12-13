"""Blind, weighted by throughput. No game data or arm-specific summaries."""
from pathlib import Path
from datetime import datetime,timezone
import os,time,json,statistics
d=Path(os.environ['D'])
def number(p):
    with p.open('rb') as f:return sum(1 for r in f if r.endswith(b'\n'))
def short(t):return time.strftime('%d/%H:%M',time.gmtime(t))
def display(id,stage,lane,start=None):
    root=d/'refresh'/(d/(id+'-id')).read_text().strip()
    if not (root/stage/'protocol.json').exists():return
    data=json.loads((root/stage/'protocol.json').read_bytes())
    n=len(data['fields'][lane])*data['design']['n']
    if id=='modern' and (root/'confirm-tail').is_dir():
        total=0
        for f in (root/'confirm-tail'/lane).glob("*.jsonl"):
            if not (root/'original-blocks'/lane/(f.stem+'.checked')).is_file():
                total+=number(f)
        n-=1920-640*len(list((root/'original-blocks'/lane).glob('*.checked')))
        print('extra blocks',lane[0],total,'/',7680-n,end='; ')
    completed=sum(number(f)for f in (root/stage/lane).glob('*.jsonl'))
    history=[json.loads(s)for p in (root/stage/lane).glob('*.cpu')for s in p.read_text().splitlines() if json.loads(s)['wall']<3800 and (id!='fresh'or p.stem!='base')]
    if not history:
        print(id,lane[0],completed,'/',n)
        return
    seed=len(history[0]['seeds'])
    active=(root/f'{stage}-{lane}.jobs')
    j=int(active.read_text())if active.is_file()else history[-1]['jobs']
    if stage=='confirm' and id=='fresh':j=3 if lane=='culture'else 4
    def margin(r):
        sec=sum(x['wall']*x['jobs'] for x in r)
        count=sum(len(x['seeds'])for x in r)
        return sec/count/j
    rates=margin(history)
    cpu=sum(r['seconds']for r in history)/sum(len(r['seeds'])for r in history)
    projected=(n-completed)*rates
    when=time.time()+projected
    print(id,lane[0],str(completed)+'/'+str(n),j,'workers; sec/map',round(cpu,1),'cpu',round(rates,2),'wall; end',short(when), 'remaining CPU h',round((n-completed)*cpu/3600,1))
if __name__=='__main__':
    print(short(time.time()),'UTC')
    for src,stage in [('modern','confirm'),('fresh','confirm'),('stock','stock')]:
        for lane in ['science','culture']:display(src,stage,lane)
