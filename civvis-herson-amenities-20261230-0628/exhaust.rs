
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



fn variants(remaining:&[usize],sofar:&mut Vec<String>,out:&mut Vec<Vec<String>>){
    if !sofar.is_empty(){ out.push(sofar.clone()); }
    for &e in remaining{
        sofar.push(e.to_string());
        variants(&remaining.iter().copied().filter(|&x|x!=e).collect::<Vec<_>>(),sofar,out);
        sofar.pop();
    }
}
fn score(state:&mirror::StateSnapshot, asks:&[Order])->u32{
    let mut claimed=0u32;
    for a in asks{
        let s=&state.rivals[a.subject.unwrap() as usize];
        for x in s.tradeable_luxuries.as_ref().unwrap(){
            let mask=1u32<<(x.as_bytes()[0]-b'0');
            if claimed & mask==0 {claimed|=mask;break;}
        }
    }
    claimed.count_ones()
}
fn main(){
    let mut menus=vec![];variants(&[0,1,2,3],&mut vec![],&mut menus);
    let mut state=mirror::StateSnapshot{rivals:(0..4).map(|player|mirror::StateRival{player,luxury_asks_unpriced:false,tradeable_luxuries:None}).collect()};
    let mut delta=[0usize;5];let mut reordered=0;let mut n=0;
    for i in 0..menus.len().pow(4){
        let mut asks=[0,1,2,3].map(|p|Order{subject:Some(p)});
        for (j,r) in state.rivals.iter_mut().enumerate(){
            let radix=menus.len().pow(j as u32);
            if i%radix==0 {r.tradeable_luxuries=Some(menus[(i/radix)%menus.len()].clone());}
        }
        let before=score(&state,&asks);
        order_luxury_round(&state,&mut asks);
        let after=score(&state,&asks);
        let ids=asks.map(|a|a.subject.unwrap());let mut keys=ids;keys.sort_unstable();
        assert_eq!(keys,[0,1,2,3]);reordered+=usize::from(ids!=keys);
        assert!(after>=before, "case {i}: {before} -> {after}");delta[(after-before)as usize]+=1;n+=1;
    }
    println!("{n} cases, {reordered} reorders, gains by count {delta:?}");
}
