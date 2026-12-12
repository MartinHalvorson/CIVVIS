from runner import *
assert (d/'equivalence.ok').read_text().strip()==sha()
groups={
 'science':'laneFields positiveFields quietFields swap_naval-recon swap_never-an-empty-queue-3 seat_science-victory-drive clock'.split(),
 'culture':'laneFields positiveFields quietFields swap_naval-recon swap_never-an-empty-queue-3 seat_culture-seat-theater-first-2'.split()}
for i in range(0,48,12):
 seq=sorted(((idx,l,t) for l,arms in groups.items()for idx,t in enumerate(arms)))
 if i:random.Random(1234567+i).shuffle(seq)
 for idx,l,t in seq:
  simulate(l,t,'pilot',121288000+i,12,int((d/'supplement.jobs').read_text())if(d/'supplement.jobs').is_file()else 3)
