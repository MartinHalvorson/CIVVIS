import sys,os,collections as C,pathlib,re
root=pathlib.Path(os.environ['LAB'])
tree=(root/(sys.argv[1]+'.sample.txt')).read_text().split('Call graph:')[-1].split('Total number in stack')[0]
totals=C.Counter();denom=0;drop=re.compile('::')
for line in tree.splitlines():
 m=re.match(r'[ !:+|]*(\d+) (\S+)',line)
 if not m:continue
 n=int(m[1]);raw=m[2]
 if 'Thread_' in raw:denom=max(denom,n)
 if '6civvis' in raw:
  key=raw.split('6civvis')[-1];key=re.sub(r'NtB\w{1,3}_','',key);sel=re.findall(r'\d+([a-z][a-z_]+)',key)
  if not sel:continue
  totals[sel[-1]]+=n
def go(when):
 print(' '.join(f"{k}={v/denom*100:.1f}%" for k,v in totals.most_common() if when(k,v))[:650])
print('n',denom);go(lambda k,v:v>denom*.01 and len(k)>4);go(lambda k,v:re.search('builder|repair|production_first|trade_route|trade_growth',k) and v>=5)
