"""What a rival's cities are asked to build: bids in Civ VI's own city auction.

A computer player's city builds whatever offered most for its next turn of work:
a settling party bids for its Settler, a wonder plan for the wonder, a tile for a
Builder. Nobody bids much for the plain building a finished district waits for.
In 21 real games the rivals left a new Campus 12 turns (median) without its
Library and an Industrial Zone 17 turns without its Workshop. Our own player took
4 and 5. Across 62 games, rivals of one game compared with each other, each
Library standing on turn 60 went with 10% more science on turn 100, each Commercial
Hub with 13% and each Workshop with 18% more production.

The bids hang in the tree every city already runs, one branch a building. The
branch asks `CivvisRivalsBid_<building>` in Orders.lua, which says yes only for
a rival this item plays and only as often as it has cities that could start the
building now. The game's own rules decide the rest: the city pays the full price.
"""

from __future__ import annotations

#: The bid, in the auction's own units. Median bids of the game's AI at Prince: a
#: Granary 86, a Library 97, a Builder 142, a Settler 391, a new Campus 520.
BIDS = {"LIBRARY": 450, "WORKSHOP": 450, "MARKET": 400, "UNIVERSITY": 450, "AMPHITHEATER": 350}
#: Turns a bid stands before it is asked for again.
STANDS = 8
TREE = "Simple City Tree"


def sql(bids: dict[str, int] = BIDS) -> str:
    """Branches after the tree's last node, wherever a mod or a patch has left it."""
    nodes, data = [], []
    for name, value in bids.items():
        first = len(nodes)
        nodes += [("Sequence", 4), ("LUA Script Condition", 0), ("Contract Manager Decorator", 2), ("Build Unit", 0)]
        # Parameters by the numbers of NodeDataDefinitions. A list needs its tag
        # and its default together, as Firaxis writes 'GP District'. All branches
        # of a tree share its tags, so a trial build beside this one needs its own.
        item, bid = f"CIVVIS_{name}_ITEM", f"CIVVIS_{name}_BID"
        data += [(first + 1, 0, None, f"CivvisRivalsBid_{name}"),
                 (first + 2, 0, bid, None), (first + 2, 2, None, str(STANDS)),
                 (first + 3, 1, item, f"BUILDING_{name}"), (first + 3, 2, None, "-1"),
                 (first + 3, 4, bid, None), (first + 3, 8, f"CIVVIS_{name}_VALUE", str(value))]

    def text(value):
        return "NULL" if value is None else repr(value)

    rows = ",\n".join(f"({n}, {jump and n + jump}, {kind!r})" for n, (kind, jump) in enumerate(nodes))
    facts = ",\n".join(f"({n}, {defn}, {text(tag)}, {text(value)})" for n, defn, tag, value in data)
    return f"""CREATE TEMP TABLE CivvisTree AS SELECT max(NodeId) + 1 AS Last FROM BehaviorTreeNodes WHERE TreeName = '{TREE}';
CREATE TEMP TABLE CivvisNodes (Node INTEGER, JumpTo INTEGER, Kind TEXT);
INSERT INTO CivvisNodes VALUES
{rows};
CREATE TEMP TABLE CivvisData (Node INTEGER, Defn INTEGER, Tag TEXT, Value TEXT);
INSERT INTO CivvisData VALUES
{facts};
UPDATE BehaviorTreeNodes SET JumpTo = (SELECT Last FROM CivvisTree) + {len(nodes)}
WHERE TreeName = '{TREE}' AND NodeId = 0;
UPDATE TreeData SET DefaultData = DefaultData + {len(bids)} WHERE TreeName = '{TREE}' AND NodeId = 0 AND DefnId = 0;
INSERT INTO BehaviorTreeNodes (TreeName, NodeId, JumpTo, NodeType)
SELECT '{TREE}', Last + Node, CASE JumpTo WHEN 0 THEN 0 ELSE Last + JumpTo END, Kind FROM CivvisNodes, CivvisTree WHERE Last;
INSERT INTO TreeData (DefnId, NodeId, TreeName, Tag, DefaultData)
SELECT Defn, Last + Node, '{TREE}', Tag, Value FROM CivvisData, CivvisTree WHERE Last;
DROP TABLE CivvisData;
DROP TABLE CivvisNodes;
DROP TABLE CivvisTree;"""
