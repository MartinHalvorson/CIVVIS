import sys,re,json,os,pathlib
x=sys.stdin.read();blocks=re.split(r'\s*===\s*',x)
assert len(blocks)==731
for i in [19,88,114,133,189,405,439,443]:
 v=blocks[i]
 print(i,v[:178])
 print(' ',[(w,len(re.findall(w,v,re.I))) for w in ['Feudalism','serfdom','Magnus','monument','campus','amenities','trader','district discount','knight','chop'] if w in v.lower() or w in v])
