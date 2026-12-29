from pathlib import Path
import json,re,sys
def get(p):return Path(p+'.md').read_text().strip()
def combine(*v):return '\n\n'.join(q.strip()for q in v if q.strip())
def parts(*ps):
 return combine(*[get(p)if Path(p+'.md').exists()else '{{'+p+'}}'for p in ps])
def article():
 s=get('story');intro=s[s.index('## What was asked'):s.index('## What it measured')].strip()
 feudal=s[s.index('### The civic'):s.index('### Which population')].strip()
 trade=s[s.index('### Which population'):s.index('{{TRADE}}')].strip()
 trade=combine(trade,*get('trade-section').split('\n\n')[2:])
 other=get('machinery-section').replace('The same guide','Herson’s midgame guide')
 return combine('# How much growth can the opening afford?', '_CIVVIS strategy review · December 29, 2026_',parts('findings'), intro,get('evidence-methods'),
 '## Where the Science seat falls behind',parts('pace','science-gap','research-screen','opening-section'),
 '## Buildings and district choices',parts('district-timing','monument-section','industry-section','envoy-section'),
 '## Builders and resources',feudal,parts('builder-variants','mine-section','repair-section'),
 '## Routes and Gold',trade,parts('trade-comparison','trader-decision','cash-section','magnus-section','transfer-section','native-uptake'),
 '## Protecting the opening',parts('armed-section','uu-opening-history','uu-field','uu-table','uu-decision'),'### When to research Machinery',other,parts('defense-study','wall-section','spy-section'),
 '## Testing the corrections together', parts('combined-section','combined-outcomes'), '## What was decided',parts('decisions'),
 '## Reproduction and evidence',parts('index'),parts('code-checks','confirmations','scouting'))
s=article()+'\n'
s=s.replace('Remove Opening Archers','Remove armed opening').replace('to measure the opening Archer priority','to measure the combined government and Archer priority')
p=Path('strategy-review.md')
blanks=re.findall(r'{{.*?}}',s)
print(len(s.split()),'words',blanks)
if 'finish'in sys.argv:assert not blanks
p.write_text(s)
