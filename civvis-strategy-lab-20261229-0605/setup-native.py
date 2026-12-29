from pathlib import Path
p=Path("native-screen.py");s=p.read_text()
s=s.replace("exe=LAB/'civvis_orders.baseline'","exe=Path(os.getenv('LAB_BINARY',str(LAB/'civvis_orders.baseline')))")
s=s.replace("study=LAB/'native-screen'","study=LAB/os.getenv('LAB_COHORT','native-screen')")
s=s.replace("ref=set((LAB/'late-scout/genome_baseline.txt').read_text().split())","ref=set((LAB/'late-scout/genome_baseline.txt').read_text().split())")
s=s.replace("if s.startswith('[why]') if ","if s.startswith('[why]') if ")
s=s.replace("decisions=data,why=why,","decisions=data,why=why,")
p.write_text(s)
