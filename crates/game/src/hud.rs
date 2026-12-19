//! Text the HUD shows: the top line, the box about what is under the
//! pointer and who is selected, and the side panels.

use super::*;
use sim::{Citizen, MaterialId, Tile};

/// The big date at the top left, for example "Spring 4, Year 251".
pub(crate) fn date_label(world: &World) -> String {
    format!(
        "{} {}, Year {}",
        season_name(world.season()),
        world.day(),
        world.year()
    )
}

/// The line along the top of the window, after the date.
pub(crate) fn top_line(sim: &Sim, view: &View) -> String {
    let world = &sim.world;
    let depth = match view.z - sim.surface {
        0 => "Surface".to_string(),
        d if d < 0 => format!("{} below the surface", -d),
        d => format!("{d} above the surface"),
    };
    let supply = |need: Need| -> u32 { need.relief().iter().map(|&m| world.stock(m)).sum() };
    let drink = match world.water_in_reach() {
        true => format!("{} and water", supply(Need::Thirst)),
        false => supply(Need::Thirst).to_string(),
    };
    format!(
        "{depth}     Citizens {}     Food {}     Drink {drink}",
        world.citizens().len(),
        supply(Need::Hunger),
    )
}

/// What the box above the toolbar says, or nothing when it has nothing
/// to say.
pub(crate) fn info_text(sim: &Sim, view: &View) -> String {
    let world = &sim.world;
    let mut lines = Vec::new();
    if view.tool != Tool::Select {
        lines.push(view.tool.name().to_string());
    }
    if let (Some(a), Some(b)) = (view.drag_start, view.hover) {
        let size = |a: i32, b: i32| (a - b).abs() + 1;
        lines.push(format!(
            "Box {} x {} x {} levels",
            size(a.x, b.x),
            size(a.y, b.y),
            size(a.z, b.z)
        ));
    }
    if view.tool == Tool::Stamp
        && let Some(stamp) = view.current_stamp()
    {
        let (w, h, d) = stamp.size();
        let n = match (view.drag_start, view.hover) {
            (Some(a), Some(b)) => stamps::copies(stamp, Area::new(a, b)).len(),
            _ => 1,
        };
        lines.push(format!(
            "Stamp {}: {w} x {h}, {d} level{}, {n} cop{}",
            stamp.name(),
            if d == 1 { "" } else { "s" },
            if n == 1 { "y" } else { "ies" }
        ));
    }
    if let Some(status) = &view.status {
        lines.push(status.clone());
    }
    if let Some(p) = view.hover
        && let Some(tile) = world.map().get(p)
    {
        lines.push(tile_text(world, view, p, tile));
    }
    if let Some((id, c)) = view
        .selected
        .and_then(|id| world.citizens().get(id).map(|c| (id, c)))
    {
        let age = c.person.map_or(String::new(), |p| {
            let p = world.people().get(p);
            let stage = match p.stage(world.year()) {
                sim::LifeStage::Baby => ", baby",
                sim::LifeStage::Child => ", child",
                sim::LifeStage::Adult => "",
                sim::LifeStage::Elder => ", elder",
            };
            let expecting = if c.expecting.is_some() {
                ", expecting"
            } else {
                ""
            };
            format!(", {}{stage}{expecting}", p.age(world.year()))
        });
        lines.push(format!(
            "{}{age} at ({}, {}, {}): {}",
            citizen_name(world, c),
            c.pos.x,
            c.pos.y,
            c.pos.z,
            doing(world, id, c)
        ));
        if let Some(person) = c.person {
            lines.push(world.people().get(person).folk.name().to_owned());
        }
        if let Some(kin) = kin_line(world, c) {
            lines.push(kin);
        }
        lines.push(skills_line(c));
        lines.push(format!(
            "{}   {}",
            if world.bedroom_of(id).is_some() {
                "Has a bedroom"
            } else {
                "No bedroom"
            },
            Need::ALL
                .map(|need| {
                    format!(
                        "{} {} ({} ticks to next)",
                        need_name(need),
                        stage_name(c.needs.stage(need)),
                        c.needs.ticks_to_next(need)
                    )
                })
                .join("   ")
        ));
    }
    lines.join("\n")
}

/// Everything known about one tile.
fn tile_text(world: &World, view: &View, p: Pos, tile: Tile) -> String {
    let lost = world.unreachable_jobs();
    let mut s = String::new();
    let shape = match tile.shape() {
        Shape::Open => "open space",
        Shape::Wall => "wall",
        Shape::Floor => "floor",
        Shape::Stair => "stairs",
        Shape::Ramp => "ramp",
        Shape::Liquid => "water",
    };
    let what = if !tile.revealed() {
        "unexplored rock".to_string()
    } else if matches!(tile.shape(), Shape::Open | Shape::Liquid) {
        shape.to_string()
    } else {
        format!("{} {shape}", render::material_name(tile.material()))
    };
    s += &format!("{what} at ({}, {}, {})", p.x, p.y, p.z);
    if world.stockpile().contains(&p) {
        s += ", stockpile";
    }
    if world.gather_zone().contains(&p) {
        s += ", gather zone";
    }
    for (_, c) in world.citizens().iter().filter(|(_, c)| c.pos == p) {
        s += &format!(", {}", citizen_name(world, c));
        if let Some(person) = c.person {
            s += &format!(" ({})", world.people().get(person).age(world.year()));
        }
    }
    for (_, a) in world.animals().iter().filter(|(_, a)| a.pos == p) {
        s += &format!(
            ", a {}{}{}{}{}",
            if a.tame() { "tame " } else { "" },
            a.species.name(),
            if a.fleeing { " running away" } else { "" },
            match a.order {
                Some(AnimalOrder::Tame) => ", to tame",
                Some(AnimalOrder::Slaughter) => ", to slaughter",
                None => "",
            },
            match (a.hunter, a.lured()) {
                (Some(_), true) => ", being tamed",
                (Some(_), false) => ", hunted",
                (None, _) => "",
            }
        );
    }
    if let Some(plot) = world.farms().get(&p) {
        let kind = world.crop_for(p);
        let crop = kind.map_or("", crop_name);
        s += &match plot.crop {
            None if kind.is_some_and(|k| !k.plants_in(world.season())) => {
                format!(", farm plot for {crop}, planted in spring and summer")
            }
            None if kind.is_some_and(|k| world.stock(k.seed()) == 0) => {
                format!(", farm plot for {crop}, no seed")
            }
            None => format!(", farm plot for {crop}, to plant"),
            Some(c) if c.ripe() => format!(", ripe {}", crop_name(c.kind)),
            Some(c) if world.crop_stalled(p) => format!(
                ", {} stalled {}",
                crop_name(c.kind),
                match c.kind {
                    sim::CropKind::Sunroot => "under a roof",
                    sim::CropKind::Dimcap => "in the open",
                }
            ),
            Some(c) => format!(
                ", {} growing ({}%)",
                crop_name(c.kind),
                u32::from(c.growth) * 100 / u32::from(c.kind.ripe_at())
            ),
        };
        if plot.farmer.is_some() || plot.spreader.is_some() {
            s += ", being worked";
        }
        let left = world.fertilized_left(p);
        if left > 0 {
            s += &format!(", fertilized ({} days)", left.div_ceil(sim::DAY_TICKS));
        } else if plot.fertilize {
            s += if world.compost_stock().0 > 0 {
                ", to fertilize"
            } else {
                ", needs fertilizer"
            };
        }
    }
    if let Some(who) = world.soil_orders().get(&p) {
        s += match who {
            Some(_) => ", soil being spread",
            None if world.compost_stock().1 > 0 => ", to spread soil",
            None => ", needs soil",
        };
    }
    if let Some(bin) = world.bins().get(&p) {
        s += &format!(
            ", compost bin: {} rotted, {} fertilizer, {} soil",
            bin.rotted, bin.fertilizer, bin.soil
        );
    }
    if let Some(scraps) = world.scraps().get(&p) {
        s += &format!(", {} rotted scraps", scraps.amount);
    }
    if let Some(plant) = world.plants().get(&p) {
        s += &plant_text(world, p, plant);
    }
    if let Some(tree) = world.trees().get(&p) {
        s += if tree.grown() { ", tree" } else { ", sapling" };
        if tree.marked {
            s += if tree.feller.is_some() {
                " being felled"
            } else {
                " marked for felling"
            };
        }
    }
    let items: Vec<String> = world
        .items_at(p)
        .iter()
        .filter_map(|&id| world.items().get(id))
        .map(|i| {
            format!(
                "{} {} {}",
                quality_name(i.quality),
                render::material_name(i.material),
                item_name(i.kind)
            )
        })
        .collect();
    if !items.is_empty() {
        s += &format!(", {}", items.join(", "));
    }
    let bench = world.workshop_at(p);
    match (
        world.furniture().get(&bench.unwrap_or(p)),
        bench.and_then(|at| world.workshops().get(&at)),
    ) {
        (Some(&Furniture::Bed), _) => s += ", bed",
        (Some(&piece @ (Furniture::Chair | Furniture::Table)), _) => {
            let made = world
                .placed_items()
                .get(&p)
                .and_then(|&id| world.items().get(id))
                .map_or(String::new(), |i| {
                    format!(
                        " ({} {})",
                        quality_name(i.quality),
                        render::material_name(i.material)
                    )
                });
            s += &format!(", {}{made}", piece_name(Piece::Furniture(piece)));
        }
        (Some(&piece), Some(shop)) => {
            let recipe = shop.recipe();
            let recipes = shop.kind.recipes().len();
            let product = product_text(recipe);
            let (_, kept) = product.split_once(' ').expect("count then name");
            s += &format!(
                ", {}: {product} from {} {}{}, {} orders, {}, {}, input from {}, products to {}{}",
                piece_name(Piece::Furniture(piece)),
                recipe.cost,
                render::material_name(recipe.input),
                if recipes > 1 {
                    format!(" (recipe {} of {recipes})", shop.recipe + 1)
                } else {
                    String::new()
                },
                shop.orders,
                match shop.keep {
                    0 => "no standing order".to_string(),
                    n => format!("keep {n} {kept}"),
                },
                match shop.allowed.len() {
                    0 => "any crafter".to_string(),
                    1 => "1 citizen allowed".to_string(),
                    n => format!("{n} citizens allowed"),
                },
                linked_text(shop.links(Link::TakeFrom).len()),
                linked_text(shop.links(Link::GiveTo).len()),
                if shop.worker.is_some() {
                    ", being worked"
                } else {
                    ""
                }
            );
            if shop.min_skill > 0 || shop.max_skill < sim::MAX_LEVEL {
                s += &format!(", skill {} to {}", shop.min_skill, shop.max_skill);
            }
            if shop.burrow_input {
                s += ", input from its burrow only";
            }
            if let Some(at) = bench
                && shop.orders > 0
                && world.qualified_crafters(at) == 0
            {
                s += ", nobody qualifies";
            }
        }
        _ => {}
    }
    if world.stockpile().contains(&p)
        && let Some(SitePage::Workshop(at)) = view.site_page
        && let (Some(&piece), Some(shop)) = (world.furniture().get(&at), world.workshops().get(&at))
    {
        let name = piece_name(Piece::Furniture(piece));
        if shop.links(Link::TakeFrom).contains(&p) {
            s += &format!(", input for the {name} at ({}, {}, {})", at.x, at.y, at.z);
        }
        if shop.links(Link::GiveTo).contains(&p) {
            s += &format!(", products of the {name} at ({}, {}, {})", at.x, at.y, at.z);
        }
    }
    if let Some(mech) = world.mechanisms().get(&p) {
        s += &match mech {
            sim::Mech::Lever(l) => format!(", lever driving {}", l.links.len()),
            sim::Mech::Bridge(b) if b.raised => ", bridge, raised".to_string(),
            sim::Mech::Bridge(_) => ", bridge".to_string(),
            sim::Mech::Trap(t) if t.ready_at > world.tick() => {
                ", spike trap, resetting".to_string()
            }
            sim::Mech::Trap(_) => ", spike trap".to_string(),
            sim::Mech::Piston(p) if p.extended => ", piston wall, extended".to_string(),
            sim::Mech::Piston(_) => ", piston wall".to_string(),
        };
    }
    if let Some(site) = world.sites().get(&p) {
        let brought = match (site.piece.item(), site.item) {
            (Some(_), Some(_)) => "brought".to_string(),
            (Some(_), None) => "waiting".to_string(),
            (None, _) => format!("{} of {} brought", site.brought(), site.piece.units()),
        };
        s += &format!(
            ", {} to build ({brought}: {}{})",
            piece_name(site.piece),
            cost_text(site.piece),
            if site.builder.is_some() {
                ", being worked"
            } else {
                ""
            }
        );
    }
    if let Some((_, zone)) = world.zone_at(p) {
        s += match (zone.kind, zone.owner) {
            (ZoneKind::Bedroom, Some(o)) if view.selected == Some(o) => {
                if zone.locked {
                    ", bedroom (selected citizen's, given by hand)"
                } else {
                    ", bedroom (selected citizen's)"
                }
            }
            (ZoneKind::Bedroom, Some(_)) if zone.locked => ", bedroom (taken, given by hand)",
            (ZoneKind::Bedroom, Some(_)) => ", bedroom (taken)",
            (ZoneKind::Bedroom, None) => ", bedroom (free)",
            (ZoneKind::Dormitory, _) => ", dormitory",
        };
    } else if world.furniture().get(&p) == Some(&Furniture::Bed) {
        s += " (not in a bedroom or dormitory, so unused)";
    }
    if let Some(pile) = world.piles().get(&p).filter(|pile| pile.amount > 0) {
        s += &format!(
            "   {} {} on the ground",
            pile.amount,
            render::material_name(pile.material)
        );
    }
    if let Some((id, job)) = world.jobs().iter().find(|(_, j)| j.target == p) {
        s += &format!(
            "   designated: {}, priority {}{}",
            dig_name(job.kind),
            job.priority.level(),
            if lost.contains(&id) {
                ", no citizen can reach it".to_string()
            } else if let Some((kind, free)) =
                world.step_needed(id).filter(|_| job.worker.is_none())
            {
                let name = if kind == ItemKind::Stool {
                    "stool"
                } else {
                    "ladder"
                };
                if free {
                    format!(", needs a {name}")
                } else {
                    format!(", needs a {name}, none free, waits")
                }
            } else if job.blueprint {
                ", planned only".to_string()
            } else if job.worker.is_some() {
                ", being worked".to_string()
            } else {
                String::new()
            }
        );
    }
    s
}

/// What a citizen is busy with, in a few words.
pub(crate) fn doing(world: &World, id: CitizenId, c: &Citizen) -> String {
    let mut s = String::new();
    match c.job.and_then(|j| world.jobs().get(j)) {
        _ if world.asleep(id) => {
            s += if world.furniture().get(&c.pos) == Some(&Furniture::Bed) {
                "Sleeping in a bed"
            } else {
                "Sleeping on the ground"
            }
        }
        _ if c.perch.is_some() => s += "Up a tree",
        _ if c.errand.is_some() => {
            let e = c.errand.expect("checked");
            let verb = match e.need {
                Need::Hunger => "eat",
                Need::Thirst => "drink",
                Need::Sleep => "sleep",
            };
            s += &format!(
                "Going to {verb} at ({}, {}, {}), {} steps away",
                e.at.x,
                e.at.y,
                e.at.z,
                c.path.len()
            );
        }
        Some(job) => {
            s += &format!(
                "{} at ({}, {}, {}), {}",
                dig_name(job.kind),
                job.target.x,
                job.target.y,
                job.target.z,
                if c.path.is_empty() {
                    format!("working {}%", job.progress * 100 / sim::DIG_TICKS)
                } else {
                    format!("{} steps away", c.path.len())
                }
            );
            if let Some(k) = c.climb {
                let name = world.items().get(k.item).map_or("step", |i| match i.kind {
                    ItemKind::Stool => "stool",
                    _ => "ladder",
                });
                s += &match (k.up, k.carrying) {
                    (true, _) => format!(", up on a {name}"),
                    (false, true) => format!(", carrying a {name}"),
                    (false, false) => format!(", fetching a {name}"),
                };
            }
        }
        None => match c.haul {
            Some(h) => {
                let (verb, at) = if h.carrying {
                    ("Carrying", h.to)
                } else {
                    ("Fetching", h.from)
                };
                s += &format!(
                    "{verb} {} {} to ({}, {}, {})",
                    h.amount,
                    render::material_name(h.material),
                    at.x,
                    at.y,
                    at.z
                );
            }
            None => match c.build {
                Some(b) => {
                    let site = b.site;
                    let piece = world
                        .sites()
                        .get(&site)
                        .map_or("piece", |s| piece_name(s.piece));
                    s += &match b.fetch {
                        Some(f) => format!(
                            "{} {} {} for a {piece} at ({}, {}, {})",
                            if f.carrying { "Carrying" } else { "Fetching" },
                            f.amount,
                            render::material_name(f.material),
                            site.x,
                            site.y,
                            site.z
                        ),
                        None => format!(
                            "Building a {piece} at ({}, {}, {}), {}",
                            site.x,
                            site.y,
                            site.z,
                            match world.sites().get(&site) {
                                Some(st) if c.path.is_empty() => {
                                    format!("{}%", st.progress * 100 / BUILD_TICKS)
                                }
                                _ => format!("{} steps away", c.path.len()),
                            }
                        ),
                    };
                }
                None => match (
                    c.craft,
                    c.craft.and_then(|k| world.workshops().get(&k.shop)),
                ) {
                    (Some(k), Some(shop)) => {
                        let at = k.shop;
                        let name = piece_name(Piece::Furniture(Furniture::Workshop(shop.kind)));
                        s += &match k.fetch {
                            Some(f) => format!(
                                "{} {} {} for the {name} at ({}, {}, {})",
                                if f.carrying { "Carrying" } else { "Fetching" },
                                f.amount,
                                render::material_name(f.material),
                                at.x,
                                at.y,
                                at.z
                            ),
                            None if c.path.is_empty() => format!(
                                "Working at the {name} at ({}, {}, {}), {}%",
                                at.x,
                                at.y,
                                at.z,
                                shop.progress * 100 / shop.recipe().ticks
                            ),
                            None => format!(
                                "Going to the {name} at ({}, {}, {}), {} steps away",
                                at.x,
                                at.y,
                                at.z,
                                c.path.len()
                            ),
                        };
                    }
                    _ => s += "idle",
                },
            },
        },
    }
    s
}

/// A page the world panel opens from its list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum WorldPage {
    Faction(sim::FactionId),
    Town(sim::SettlementId),
}

/// A page the side panel opens when a workshop or a bedroom is clicked
/// on the map.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SitePage {
    Workshop(Pos),
    Lever(Pos),
    Piston(Pos),
    Bedroom(sim::ZoneId),
}

/// "8 days north-east", or "across water".
pub(crate) fn way_text(map: &sim::WorldMap, t: sim::SettlementId) -> String {
    let town = &map.settlements[usize::from(t)];
    match map.days_away[usize::from(t)] {
        Some(d) => format!(
            "{d} day{} {}",
            if d == 1 { "" } else { "s" },
            sim::direction(map.site, (town.x, town.y))
        ),
        None => "across water".to_owned(),
    }
}

/// Towns nearest first, with the days to walk there, which way and how
/// many live there; each faction and town opens its page.
pub(crate) fn world_lines(world: &World) -> Vec<(Option<WorldPage>, String)> {
    let map = world.world_map();
    if map.settlements.is_empty() {
        return vec![(None, "This colony has no map of the world".to_owned())];
    }
    let days = |t: &sim::SettlementId| map.days_away[usize::from(*t)].unwrap_or(u32::MAX);
    let mut factions: Vec<(usize, Vec<sim::SettlementId>)> = map
        .factions
        .iter()
        .enumerate()
        .map(|(f, faction)| {
            let mut towns = faction.towns.clone();
            towns.sort_by_key(days);
            (f, towns)
        })
        .collect();
    factions.sort_by_key(|(_, towns)| towns.first().map_or(u32::MAX, days));
    let mut lines: Vec<(Option<WorldPage>, String)> =
        party_lines(world).into_iter().map(|l| (None, l)).collect();
    for (f, towns) in factions {
        let plural = |n: usize, noun: &str| format!("{n} {noun}{}", if n == 1 { "" } else { "s" });
        let places = if map.factions[f].is_warren() {
            let camps = towns
                .iter()
                .filter(|&&t| map.settlements[usize::from(t)].kind == sim::SettlementKind::Camp)
                .count();
            let mut said = plural(towns.len() - camps, "warren");
            if camps > 0 {
                said += &format!(", {}", plural(camps, "camp"));
            }
            said
        } else {
            plural(towns.len(), "town")
        };
        lines.push((
            Some(WorldPage::Faction(f as sim::FactionId)),
            format!(
                "{}: {}, {places}{}",
                map.factions[f].name,
                sim::standing(map.standing[f]),
                ruler_words(world, map.factions[f].ruler)
            ),
        ));
        for t in towns {
            lines.push((Some(WorldPage::Town(t)), town_row(world, t)));
        }
    }
    lines
}

/// "  Town of Name: 8 days north, 40 living", or "Warren of Name".
pub(crate) fn town_row(world: &World, t: sim::SettlementId) -> String {
    let map = world.world_map();
    let town = &map.settlements[usize::from(t)];
    format!(
        "  {} of {}: {}, {} living",
        town.kind.name(),
        town.name,
        way_text(map, t),
        world.people().living_at(sim::Home::Town(t))
    )
}

/// "40 days left" for a treaty.
pub(crate) fn time_left(world: &World, treaty: &sim::Treaty) -> String {
    let days = treaty.ends.saturating_sub(world.tick()) / sim::DAY_TICKS;
    format!("{days} day{} left", if days == 1 { "" } else { "s" })
}

/// ", ruled by Name" for a faction's ruler, a demon marked as one.
fn ruler_words(world: &World, ruler: Option<sim::PersonId>) -> String {
    let Some(id) = ruler else {
        return String::new();
    };
    let person = world.people().get(id);
    let demon = if person.demon { ", a demon" } else { "" };
    format!(", ruled by {}{demon}", person.name())
}

/// Parties on the road, soonest there first.
fn party_lines(world: &World) -> Vec<String> {
    let map = world.world_map();
    let mut parties: Vec<_> = map.parties.iter().map(|p| (p.days_to_go(map), p)).collect();
    parties.sort_by_key(|&(days, p)| (days, p.id));
    parties
        .into_iter()
        .map(|(days, p)| {
            let town = &map.settlements[usize::from(p.from)].name;
            let n = p.members.len();
            let (who, going) = match p.purpose {
                sim::Purpose::Migrants => {
                    let going = if let Some(to) = p.bound_for {
                        format!(
                            "from {town}, passing the colony on to {}",
                            map.settlements[usize::from(to)].name
                        )
                    } else if p.homeward {
                        format!("going home to {town}")
                    } else {
                        format!("from {town}")
                    };
                    ("Migrants", going)
                }
                sim::Purpose::Raid => {
                    let going = if p.homeward {
                        format!("from {town}, going home")
                    } else {
                        format!("from {town}, marching on the colony")
                    };
                    ("Raiders", going)
                }
                sim::Purpose::Defectors(shelter) => {
                    let destination = match shelter {
                        sim::Shelter::Wandering => "seeking a home".to_owned(),
                        sim::Shelter::Colony => "heading here".to_owned(),
                        sim::Shelter::Town(t) => {
                            format!("heading to {}", map.settlements[usize::from(t)].name)
                        }
                    };
                    ("Defectors", format!("from {town}, {destination}"))
                }
                sim::Purpose::Envoy => (
                    "Envoy",
                    if p.homeward {
                        format!("home from {town}")
                    } else {
                        format!("to {town}")
                    },
                ),
                sim::Purpose::Caravan => (
                    "Caravan",
                    if p.homeward {
                        format!("going home to {town}")
                    } else {
                        format!("from {town}")
                    },
                ),
            };
            let way = sim::direction(map.site, p.at());
            format!(
                "{who} {going}: {n} {}, {days} day{} away, {way}",
                if n == 1 { "person" } else { "people" },
                if days == 1 { "" } else { "s" },
            )
        })
        .collect()
}

/// The register name, or the arrival number for a colony without people.
pub(crate) fn citizen_name(world: &World, c: &Citizen) -> String {
    c.person.map_or_else(
        || format!("Citizen {}", c.arrived + 1),
        |p| world.people().get(p).name(),
    )
}

/// Their best three skills in plain words, such as "Skills: Miner 7, Farmer 3".
pub(crate) fn skills_line(c: &Citizen) -> String {
    let best = c.skills.best(3);
    if best.is_empty() {
        return "Skills: none yet".to_owned();
    }
    let words: Vec<String> = best
        .iter()
        .map(|&(labor, level)| format!("{} {level}", sim::trade(labor)))
        .collect();
    format!("Skills: {}", words.join(", "))
}

/// Parents and partner, from the register.
pub(crate) fn kin_line(world: &World, c: &Citizen) -> Option<String> {
    let people = world.people();
    let p = people.get(c.person?);
    let child = match p.sex {
        sim::Sex::Female => "Daughter",
        sim::Sex::Male => "Son",
    };
    let name =
        |id: Option<sim::PersonId>| id.map_or("unknown".to_owned(), |id| people.get(id).name());
    let mut line = if p.genesis() {
        "Of the first people".to_owned()
    } else {
        format!("{child} of {} and {}", name(p.mother), name(p.father))
    };
    if let Some(partner) = p.partner {
        line += &format!(", partner of {}", people.get(partner).name());
    }
    Some(line)
}

/// One line per citizen for the citizen panel, in arrival order.
pub(crate) fn citizen_lines(world: &World) -> Vec<(CitizenId, String)> {
    let mut all: Vec<_> = world.citizens().iter().collect();
    all.sort_by_key(|(_, c)| c.arrived);
    all.into_iter()
        .map(|(id, c)| {
            let mut line = format!("{}: {}", citizen_name(world, c), doing(world, id, c));
            for need in Need::ALL {
                let stage = c.needs.stage(need);
                if stage != Stage::Fine {
                    line += &format!(", {} {}", need_name(need), stage_name(stage));
                }
            }
            (id, line)
        })
        .collect()
}

/// The stock panel: goods first, then the state of the colony.
pub(crate) fn stock_text(sim: &Sim) -> String {
    let world = &sim.world;
    let count = |list: &[(&str, &[MaterialId])]| {
        list.iter()
            .map(|(name, ms)| {
                let n: u32 = ms.iter().map(|&m| world.stock(m)).sum();
                format!("  {name:<12} {n:>5}")
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let food = count(&[
        ("Meals", &[material::MEAL]),
        ("Food", &[material::FOOD]),
        ("Cured meat", &[material::CURED]),
        ("Meat", &[material::MEAT]),
        ("Carcasses", &[material::CARCASS]),
        ("Crops", &[material::SUNROOT, material::DIMCAP]),
        ("Berries", &[material::BERRIES]),
        ("Fruit", &[material::APPLES, material::PEARS]),
        ("Seeds", &[material::SUNROOT_SEED, material::DIMCAP_SEED]),
        ("Drink", &[material::DRINK]),
        ("Brew", &[material::BREW]),
    ]);
    let water = format!(
        "  {:<12} {:>5}",
        "Water",
        if world.water_in_reach() { "yes" } else { "no" }
    );
    let food = format!("{food}\n{water}");
    let goods = count(&[
        ("Wood", &[material::WOOD]),
        ("Blocks", &[material::BLOCK]),
        ("Metal", &[material::METAL]),
        (
            "Fine stone",
            &[material::ALABASTER, material::MARBLE, material::OBSIDIAN],
        ),
        (
            "Gems",
            &[
                material::AMETHYST,
                material::GARNET,
                material::SAPPHIRE,
                material::RUBY,
                material::DIAMOND,
            ],
        ),
        ("Silver", &[material::SILVER]),
        ("Gold", &[material::GOLD]),
        ("Mythril", &[material::MYTHRIL]),
    ]);
    let stored: u32 = world
        .stockpile()
        .iter()
        .filter_map(|p| world.piles().get(p))
        .map(|pile| u32::from(pile.amount))
        .sum();
    let beds = world
        .furniture()
        .values()
        .filter(|&&f| f == Furniture::Bed)
        .count();
    let rooms = world
        .zones()
        .iter()
        .filter(|(_, z)| z.kind == ZoneKind::Bedroom);
    let (bedrooms, taken) = rooms.fold((0, 0), |(n, t), (_, z)| {
        (n + 1, t + usize::from(z.owner.is_some()))
    });
    let lines = [
        "Food and drink".to_string(),
        food,
        "\nMaterials".to_string(),
        goods,
        format!("  {:<12} {:>5}", "Items", world.items().len()),
        format!(
            "  {:<12} {:>5}   {stored} in {} stockpile tiles",
            "Loose goods",
            world.loose_goods(),
            world.stockpile().len()
        ),
        "\nColony".to_string(),
        format!("  {:<12} {:>5}", "Wealth", world.wealth()),
        format!(
            "  Dig jobs {} ({} waiting, {} planned, {} unreachable)",
            world.jobs().len(),
            world.open_jobs(),
            world.jobs().iter().filter(|(_, j)| j.blueprint).count(),
            world.unreachable_jobs().len()
        ),
        format!(
            "  Beds {beds} built, {} to build   Bedrooms {taken} of {bedrooms} taken",
            world.sites().values().filter(|s| s.piece == BED).count()
        ),
        format!(
            "  Workshops {}, {} orders   Farm plots {}",
            world.workshops().len(),
            world
                .workshops()
                .values()
                .map(|w| u32::from(w.orders))
                .sum::<u32>(),
            world.farms().len()
        ),
        format!(
            "  Trees {}   Animals {} ({} tame)   Deaths {}",
            world.trees().len(),
            world.animals().len(),
            world.animals().iter().filter(|(_, a)| a.tame()).count(),
            sim.deaths
        ),
    ];
    lines.join("\n")
}

pub(crate) fn need_name(need: Need) -> &'static str {
    match need {
        Need::Hunger => "hunger",
        Need::Thirst => "thirst",
        Need::Sleep => "exhaustion",
    }
}

pub(crate) fn stage_name(stage: Stage) -> &'static str {
    match stage {
        Stage::Fine => "fine",
        Stage::Seek => "rising",
        Stage::Urgent => "urgent",
        Stage::Critical => "critical",
    }
}

/// What the hover box says of a wild plant: its kind, how grown it is and
/// whether its fruit is ripe, and whether it is picked by climbing (in
/// the Gather zone) or falls in autumn.
pub(crate) fn plant_text(world: &World, at: sim::Pos, plant: &sim::Plant) -> String {
    let mut s = format!(", {}", plant.kind.name());
    if !plant.grown() {
        return s + ", young";
    }
    let season = world.season();
    let fruiting = !matches!(plant.kind, sim::PlantKind::Grass | sim::PlantKind::Shrub);
    if plant.kind.bears_in(season) {
        s += if plant.ripe { ", ripe" } else { ", not ripe" };
    } else if fruiting {
        s += if season == sim::Season::Winter {
            ", bare"
        } else {
            ", no fruit yet"
        };
    } else if season == sim::Season::Winter {
        s += ", brown";
    }
    if plant.ripe && plant.kind.windfall().is_some() {
        s += if world.gather_zone().contains(&at) {
            ", picked by climbing"
        } else {
            ", fruit falls in autumn"
        };
    }
    if plant.picker.is_some() {
        s += ", being picked";
    }
    s
}
