//! Surnames stay spread out through history (issue #150).

use std::collections::HashMap;

use sim::{Atlas, Folk, Home};

/// A town counts once this many of a folk live in it.
const TOWN: usize = 10;

/// The share in a hundred of `names` that bear the most common one.
fn top_share(names: &[&str]) -> usize {
    let mut count: HashMap<&str, usize> = HashMap::new();
    for name in names {
        *count.entry(name).or_default() += 1;
    }
    100 * count.values().max().copied().unwrap_or(0) / names.len()
}

fn median(mut v: Vec<usize>) -> usize {
    v.sort_unstable();
    (v[(v.len() - 1) / 2] + v[v.len() / 2]) / 2
}

/// In the median of the worlds, of forty, that hold a folk, no more than a fifth of a folk share one
/// surname, and no more than three in five of them in the town where one is most common. A small
/// wildblood town is a few families, and ten worlds are too few to tell its
/// median from chance.
#[test]
fn no_surname_takes_over_a_folk_or_its_towns() {
    let worlds: Vec<Atlas> = (1..=40).map(|seed| Atlas::generate(seed, 129)).collect();
    for folk in [
        Folk::Men,
        Folk::Elf,
        Folk::Dwarf,
        Folk::Orc,
        Folk::StagWildblood,
        Folk::HareWildblood,
        Folk::BoarWildblood,
    ] {
        let (mut shares, mut towns) = (Vec::new(), Vec::new());
        for world in &worlds {
            let living: Vec<_> = world
                .people
                .living()
                .into_iter()
                .map(|id| world.people.get(id))
                .filter(|p| p.folk == folk && !p.demon)
                .collect();
            if living.is_empty() {
                continue;
            }
            let names: Vec<&str> = living.iter().map(|p| p.family.as_str()).collect();
            shares.push(top_share(&names));
            let mut by_town: HashMap<_, Vec<&str>> = HashMap::new();
            for p in &living {
                if let Home::Town(town) = p.home {
                    by_town.entry(town).or_default().push(&p.family);
                }
            }
            let worst = by_town
                .values()
                .filter(|names| names.len() >= TOWN)
                .map(|names| top_share(names))
                .max();
            towns.extend(worst);
        }
        let (share, town) = (median(shares), median(towns));
        assert!(share <= 20, "{folk:?}: one surname on {share}% of the folk");
        assert!(town <= 60, "{folk:?}: one surname on {town}% of a town");
    }
}
