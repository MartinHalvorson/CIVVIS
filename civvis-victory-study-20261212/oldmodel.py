from pathlib import Path
def patch(path,needle,repl):
 p=Path('src',path);s=p.read_text()
 assert s.count(needle)==1,(path,s.count(needle))
 p.write_text(s.replace(needle,repl))
def flag(key):
 return f'''{{static FLAG: std::sync::OnceLock<bool> = std::sync::OnceLock::new(); *FLAG.get_or_init(|| std::env::var_os("TRIAL_{key}").is_some())}}'''
old=flag('BACKFILL')
patch('game.rs','&& self.has_met(pid, target.id)\n            })\n            .map(|target| {\n                let modern_target',f'&& ({old} || self.has_met(pid, target.id))\n            }})\n            .map(|target| {{\n                let modern_target')
patch('game/tourism.rs','if !self.has_met(source, target) {',f'if !{old} && !self.has_met(source, target) {{')
patch('game/visibility.rs','if between_majors {\n                let player = &self.players[observer];',f'if between_majors && !{old} {{\n                let player = &self.players[observer];')
patch('game/actions.rs','let met = self.has_met(pid, target);\n        let pressure =',f'let met = {old} || self.has_met(pid, target);\n        let pressure =')
patch('game/boosts.rs','if earns_lifetime_culture {','if earns_lifetime_culture && !'+flag("NO_CREDIT")+' {')
