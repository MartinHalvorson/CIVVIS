The first attempt also exposed a bad range check. On turn 158 of
`20261205T033921Z`, Knossos had a pillaged Coal plant in an intact
Industrial Zone. Its reach included Rhodes and Sparta. Each working
plant could reach only one dark Lab. The revised market priority had
already prevented that purchase. [The plant check](https://civvis.ai/github/pull/13338)
now excludes the damaged plant itself. Both Coal and Oil tests requested
20 units while damaged before the fix. They now wait for repair. Adding
this guard changed no outgoing orders across the same 92,202 decisions,
including 11,006 in the 23 recordings with a damaged plant.
