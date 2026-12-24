"""Every name a page's script uses is declared where the use can see it.

`node --check` reads a script's grammar and not its names, so a helper moved
into a block passed every test while a use of it further down threw at each
picture drawn: Doctor Strange's climb lost its names, its cities and its
numbers (2026-12-24, #9113). This reads the scripts of the page together, as
the page loads them, with the parser node carries for itself.
"""
import json
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NODE = shutil.which("node")
# What the browser declares for a page or a worker.
BROWSER = """addEventListener cancelAnimationFrame document Element getComputedStyle history HTMLElement Image
innerHeight innerWidth localStorage location matchMedia MediaQueryList MutationObserver Node OffscreenCanvas Option Path2D
requestAnimationFrame screen self sessionStorage WheelEvent window""".split()
SCAN = r"""
const acorn = require("internal/deps/acorn/acorn/dist/acorn"), walk = require("internal/deps/acorn/acorn-walk/dist/walk");
const fs = require("fs"), files = process.argv.slice(1);
const trees = files.map(file => acorn.parse(fs.readFileSync(file, "utf8"), {ecmaVersion: "latest", sourceType: "script", locations: true}));
const top = new Set(), scopes = new Map();
const held = node => { if (!scopes.has(node)) scopes.set(node, new Set()); return scopes.get(node); };
const isFunction = node => /Function/.test(node.type);
const add = (pattern, into) => {
  if (!pattern) return;
  if (pattern.type === "Identifier") into.add(pattern.name);
  else if (pattern.type === "ObjectPattern") pattern.properties.forEach(one => add(one.value || one.argument, into));
  else if (pattern.type === "ArrayPattern") pattern.elements.forEach(one => add(one, into));
  else if (pattern.type === "AssignmentPattern") add(pattern.left, into);
  else if (pattern.type === "RestElement") add(pattern.argument, into);
};
const BLOCK = /^(BlockStatement|Program|ForStatement|ForInStatement|ForOfStatement|SwitchStatement|StaticBlock)$/;
for (const tree of trees) walk.fullAncestor(tree, (node, _, path) => {
  const above = path.slice(0, -1).reverse();
  const into = home => home.type === "Program" ? top : held(home);
  if (node.type === "VariableDeclaration") {
    const home = into(above.find(one => node.kind === "var" ? isFunction(one) || one.type === "Program" : BLOCK.test(one.type)));
    node.declarations.forEach(one => add(one.id, home));
  } else if ((node.type === "FunctionDeclaration" || node.type === "ClassDeclaration") && node.id) {
    into(above.find(one => BLOCK.test(one.type))).add(node.id.name);
  }
  if (isFunction(node)) {
    node.params.forEach(one => add(one, held(node)));
    if (node.id) held(node).add(node.id.name);
    if (node.type !== "ArrowFunctionExpression") held(node).add("arguments");
  } else if (node.type === "ClassExpression" && node.id) held(node).add(node.id.name);
  else if (node.type === "CatchClause") add(node.param, held(node));
});
const missing = [];
trees.forEach((tree, at) => {
  // A script that asks `typeof` of a name knows it may not be there.
  const asked = new Set();
  walk.full(tree, node => {
    if (node.type === "UnaryExpression" && node.operator === "typeof" && node.argument.type === "Identifier") asked.add(node.argument.name);
  });
  walk.fullAncestor(tree, (node, _, path) => {
    if (node.type !== "Identifier" || top.has(node.name) || node.name in globalThis || asked.has(node.name)) return;
    if (!path.some(one => scopes.has(one) && scopes.get(one).has(node.name))) missing.push([node.name, `${files[at]}:${node.loc.start.line}`]);
  });
});
console.log(JSON.stringify(missing));
"""


def undeclared(files):
    done = subprocess.run([NODE, "--expose-internals", "-e", SCAN, *map(str, files)], capture_output=True, text=True, timeout=120)
    if "Cannot find module 'internal/" in done.stderr:
        raise unittest.SkipTest("this node keeps its parser elsewhere")
    if done.returncode:
        raise AssertionError(done.stderr[-2000:])
    return [(name, where) for name, where in json.loads(done.stdout) if name not in BROWSER]


@unittest.skipUnless(NODE, "needs node")
class DeclaredNames(unittest.TestCase):
    def test_the_pages_scripts_use_only_names_they_declare(self):
        scripts = sorted((ROOT / "web/assets").glob("*.js"))
        self.assertGreater(len(scripts), 10)
        self.assertEqual(undeclared(scripts), [])

    def test_a_name_used_outside_its_block_is_found(self):
        with tempfile.TemporaryDirectory() as made:
            script = Path(made, "one.js")
            script.write_text(
                "function paint(kept) {\n  let lined;\n  if (kept) ({lined} = kept);\n"
                "  else { const begins = at => at; lined = [begins(1)]; }\n"
                "  for (const {turn, ...rest} of lined) if (turn > begins(turn)) paint(rest);\n}\n", encoding="utf-8")
            self.assertEqual([(name, where.rsplit(":", 1)[1]) for name, where in undeclared([script])], [("begins", "5")])


if __name__ == "__main__":
    unittest.main()
