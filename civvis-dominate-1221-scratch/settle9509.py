import re,sys
p='src/ai/production_choice.rs'; s=open(p).read()
s,n=re.subn(r'<<<<<<< [^\n]*\nmod flood_barrier_tests;\n(?:\|\|\|\|\|\|\| [^\n]*\n)?=======\nmod goal_project_tests;\n>>>>>>> [^\n]*\n','mod flood_barrier_tests;\n\n#[cfg(test)]\nmod goal_project_tests;\n',s)
assert n==1 and '<<<<<<<' not in s; open(p,'w').write(s)
