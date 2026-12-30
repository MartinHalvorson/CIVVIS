use std::io::{self,BufRead};
struct Order {subject:Option<i64>}
mod mirror {
    pub struct StateSnapshot {pub rivals:Vec<StateRival>}
    pub struct StateRival {pub player:usize,pub tradeable_luxuries:Option<Vec<String>>,pub luxury_asks_unpriced:bool}
}
fn order_luxury_round(state: &mirror::StateSnapshot, round: &mut [Order]) {
    if round.len() < 2 {
        return;
    }
    let seller = |ask: &Order| {
        state
            .rivals
            .iter()
            .find(|rival| ask.subject == Some(rival.player as i64))
    };
    for i in 1..round.len() {
        let Some(rival) = seller(&round[i]) else {
            continue;
        };
        if rival.luxury_asks_unpriced {
            continue;
        }
        let Some([only]) = rival.tradeable_luxuries.as_deref() else {
            continue;
        };
        let Some((first, flexible)) = round[..i].iter().enumerate().find_map(|(j, ask)| {
            let other = seller(ask)?;
            let menu = other.tradeable_luxuries.as_ref()?;
            menu.contains(only).then_some((j, menu.len() > 1))
        }) else {
            continue;
        };
        if flexible {
            round[first..=i].rotate_right(1);
        }
    }
}


fn main(){
for line in io::stdin().lock().lines(){
 let mut asks=Vec::new();let mut rivals=Vec::new();
 for part in line.unwrap().split_whitespace(){
  let mut items=part.split('/');
  let p:usize=items.next().unwrap().parse().unwrap();
  let unpriced=items.next()==Some("1");
  let menu=items.next().unwrap().split(',').filter(|s|!s.is_empty()).map(String::from).collect();
  rivals.push(mirror::StateRival{player:p,tradeable_luxuries:Some(menu),luxury_asks_unpriced:unpriced});
  asks.push(Order{subject:Some(p as i64)});
 }
 order_luxury_round(&mirror::StateSnapshot{rivals},&mut asks);
 println!("{}",asks.iter().map(|a|a.subject.unwrap().to_string()).collect::<Vec<_>>().join(" "));
}
}