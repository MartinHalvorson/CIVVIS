import sys,re,json,os,pathlib
x=sys.stdin.read();blocks=re.split(r'\s*===\s*',x);print(len(blocks),len(x))
s=[]
for i,v in enumerate(blocks):
 if not re.search(r'\b(hers[eo]n|her[s ]on|bbg|competitive civ|professional civ|competitive multiplayer|takumi|balanced game mod|my name is her|overexplained)\b',v,re.I):continue
 s.append([i,len(v),v[:104]])
p=pathlib.Path(os.environ["LAB"])
(p/'talks-index.json').write_text(json.dumps(s,indent=1))
print(len(s),'candidates');print(*[(a,b,c[:74]) for a,b,c in s[:6]],sep='\n')
