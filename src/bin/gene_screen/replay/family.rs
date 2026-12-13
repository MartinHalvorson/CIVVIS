//! Change one categorical choice after all seats have drawn their genomes.
use super::Change;

pub(crate) struct Family {
    seat: usize,
    tag: String,
    enabled: bool,
    members: Vec<(usize, String)>,
}

impl Family {
    pub(crate) fn parse(
        value: &str,
        tags: &[String],
        families: &[Vec<usize>],
        measured: impl FnOnce(usize) -> bool,
    ) -> Result<Self, String> {
        let usage = "--replay-family needs SEAT:TAG=on or SEAT:TAG=off with a zero-based seat";
        let (seat, choice) = value.split_once(':').ok_or(usage)?;
        let seat = seat.parse::<usize>().map_err(|_| usage)?;
        if !measured(seat) {
            return Err(format!(
                "--replay-family seat {seat} is not a measured seat in this game"
            ));
        }
        let (tag, state) = choice.split_once('=').ok_or(usage)?;
        let enabled = match state {
            "on" => true,
            "off" => false,
            _ => return Err(usage.into()),
        };
        let column = tags
            .iter()
            .position(|t| t == tag)
            .ok_or_else(|| format!("--replay-family unknown gene {tag:?}"))?;
        let group = families
            .iter()
            .find(|f| f.contains(&column))
            .ok_or_else(|| format!("--replay-family needs a version family, got {tag:?}"))?;
        // A nested tag such as a-2-2 could make a-2 part of two choices.
        // Clearing a sibling must never change another choice.
        if group
            .iter()
            .any(|i| families.iter().filter(|f| f.contains(i)).count() != 1)
        {
            return Err(format!(
                "--replay-family ambiguous version family for {tag:?}"
            ));
        }
        Ok(Self {
            seat,
            tag: tag.to_owned(),
            enabled,
            members: group.iter().map(|&i| (i, tags[i].clone())).collect(),
        })
    }

    pub(crate) fn apply(self, genomes: &mut [Vec<bool>]) -> Change {
        let bits = &mut genomes[self.seat];
        let mut before = None;
        for (i, tag) in &self.members {
            if bits[*i] {
                assert!(before.is_none(), "original draw has two versions enabled");
                before = Some(tag.clone());
            }
            bits[*i] = self.enabled && tag == &self.tag;
        }
        Change::Family {
            seat: self.seat,
            before,
            after: self.enabled.then(|| self.tag.clone()),
            tag: self.tag,
            enabled: self.enabled,
            members: self.members.into_iter().map(|(_, tag)| tag).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::families_of;
    use super::Family;

    #[test]
    fn reject_unmeasured_seats_invalid_levels_and_overlapping_groups() {
        let tags = ["a", "a-2", "a-2-2", "b", "c", "c-2"].map(str::to_owned);
        let groups = families_of(&tags);
        let parse = |s: &str| Family::parse(s, &tags, &groups, |seat| seat == 1);
        for bad in [
            "1:a=on",
            "1:a-2=off",
            "1:a-2-2=on",
            "1:b=off",
            "1:missing=on",
            "1:c-2",
            "1:c-2=",
            "1:c-2=1",
            "1:c=on=off",
            "1:c:other=on",
            "0:c=on",
            "-1:c=on",
            ":c=on",
            "1:=on",
            "1",
            "2:c=off",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert!(parse("1:c=on").is_ok() && parse("1:c-2=off").is_ok());
    }

    #[test]
    fn replace_or_clear_one_choice_without_touching_other_seats_or_bits() {
        let tags = ["a-3", "b", "a", "a-2", "b-2"].map(str::to_owned);
        let groups = families_of(&tags);
        let draws = [None, Some(0), Some(2), Some(3)];
        for original in draws {
            for wanted in draws {
                for named in [0, 2, 3] {
                    if wanted.is_some_and(|i| i != named) {
                        continue;
                    }
                    let mut genes = vec![vec![false, true, false, false, false]; 6];
                    if let Some(i) = original {
                        genes[4][i] = true;
                    }
                    let mut expected = genes.clone();
                    for i in [0, 2, 3] {
                        expected[4][i] = Some(i) == wanted;
                    }
                    let state = if wanted.is_some() { "on" } else { "off" };
                    let value = format!("4:{}={state}", tags[named]);
                    let edit = Family::parse(&value, &tags, &groups, |seat| seat == 4).unwrap();
                    edit.apply(&mut genes);
                    assert_eq!(genes, expected);
                }
            }
        }
    }
}
