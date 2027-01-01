"""Lab only: both builds say when a Rock Band is on tour and when it plays, and the games are long."""
import re
from pathlib import Path


def after(path, line, more):
    text = Path(path).read_text()
    assert text.count(line) == 1, (path, line, text.count(line))
    Path(path).write_text(text.replace(line, line + more))


after("src/ai.rs",
      "    pub(crate) fn rock_band_tour(&self, g: &Game, pid: usize, uid: u32) -> BandTour {\n",
      '        println!("BAND ON TOUR turn {} seat {pid} unit {uid}", g.turn);\n')
after("src/game/actions.rs",
      '            .ok_or_else(|| "rock band has no valid concert venue here".to_string())?;\n',
      '        println!("BAND PLAYS turn {} seat {pid} unit {uid} city {host_city}", self.turn);\n')
tool = Path("tools/compare_games.py")
text, n = re.subn(r"draw\.choice\(\(60, 100, 150, 220\)\)", "draw.choice((220, 250))", tool.read_text())
assert n == 1
tool.write_text(text)
