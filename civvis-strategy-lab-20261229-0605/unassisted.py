"""Replicate the exact live Science proxy without the level-2 advantage."""
from dataclasses import replace
import deity_gene_screen as ds
p=ds.PROFILES["rhai-5-live-science"]
assert p.gene_screen_args[-2:]==("--seat-cheat-level","2")
name="rhai-5-science-unassisted"
ds.PROFILES[name]=replace(p,name=name,description="RHAI 5 Science, no seat handicap bonus",reference_note="Sensitivity check on the same settings as the calibrated Science screen with the seat bonus removed.",gene_screen_args=p.gene_screen_args[:-2])
raise SystemExit(ds.main())
