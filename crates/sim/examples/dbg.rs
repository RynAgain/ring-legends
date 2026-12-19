fn main() {
    let a = sim::Atlas::generate_with(1, 101, 129, 250);
    println!("realms {} rel:", a.factions.len());
    for i in 0..a.factions.len() as u16 { let r: Vec<i8> = (0..a.factions.len() as u16).map(|j| a.relations.get(i,j)).collect(); println!("{} {:?} {:?} towns {}", a.factions[i as usize].name, a.factions[i as usize].folk, r, a.factions[i as usize].towns.len()); }
    println!("{:?}", a.people.lore.goals.len());
    println!("grudges {} wars {} ruins {} art {}", a.people.lore.grudges.len(), a.people.lore.wars.len(), a.people.lore.ruins.len(), a.people.lore.artifacts.len());
}
