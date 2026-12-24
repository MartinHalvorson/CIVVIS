"""Resolve only the clashes two of our own rule changes are known to make.
usage: resolve.py FILE...   (conflicted files in the current worktree)
"""
import re, sys
PIN = re.compile(r'"fnv1a64:[0-9a-f]+"')
BLOCK = re.compile(r'<<<<<<< [^\n]*\n(.*?)(?:\|\|\|\|\|\|\| [^\n]*\n(.*?))?=======\n(.*?)>>>>>>> [^\n]*\n', re.S)

def terms(block):
    # The `let` line is outside the clash when both sides wrapped it alike.
    m = re.fullmatch(r'\s*(?:let leader_routes =\s*)?(contacts\s*\+ .*?);\s*', block, re.S)
    return [t.strip() for t in m.group(1).split('+')] if m else None

def modules(block):
    # Nothing but `mod name;` lines, each under its own doc comment.
    parts = re.findall(r'((?:///[^\n]*\n)*)mod (\w+);\n', block)
    whole = ''.join(f'{doc}mod {name};\n' for doc, name in parts)
    return {name: doc for doc, name in parts} if parts and whole == block else None

def one(path, ours, base, theirs):
    if path.endswith('src/game.rs') and base is not None and not base.strip():
        a, b = modules(ours), modules(theirs)
        if a and b and not set(a) & set(b):
            both = {**a, **b}
            return ''.join(f'{both[name]}mod {name};\n' for name in sorted(both))
    if path.endswith('src/rules/tests.rs'):
        if PIN.search(ours) and PIN.search(theirs) and '//' not in ours + theirs:
            return theirs
        if all(l.strip().startswith('//') for l in (ours + theirs).splitlines() if l.strip()):
            return theirs + ours
    if path.endswith('docs/FIDELITY.md') and base is not None and not base.strip():
        # Both sides only add sections.
        lead = '\n' if ours.startswith('\n') or theirs.startswith('\n') else ''
        ours, theirs = ours.strip('\n'), theirs.strip('\n')
        if not ours or not theirs:
            only = ours or theirs
            if only.startswith('## '):
                return lead + only + '\n\n'
        if ours.startswith('## ') and theirs.startswith('## '):
            return lead + theirs + '\n\n' + ours + '\n'
    if path.endswith('src/game/trade_routes.rs'):
        a, b = terms(theirs), terms(ours)
        if a and b:
            start = '        let leader_routes = ' if 'let leader_routes' in ours else '            '
            return start + ' + '.join(a + [t for t in b if t not in a]) + ';\n'
    raise SystemExit(f'{path}: not a clash this knows:\n{ours}|||\n{base}===\n{theirs}')

for path in sys.argv[1:]:
    s = open(path).read()
    s, n = BLOCK.subn(lambda m: one(path, m.group(1), m.group(2), m.group(3)), s)
    assert n and not re.search(r'^(<<<<<<<|>>>>>>>|\|\|\|\|\|\|\|) ', s, re.M), path
    open(path, 'w').write(s)
    print(path, n, 'resolved')
