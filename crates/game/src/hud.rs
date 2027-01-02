//! Text the HUD shows: the top line, the box about what is under the
//! pointer and who is selected, and the side panels.

use super::*;
use crate::land::Lands;
use crate::render::flora;
use crate::systems::wet_digs;
use sim::{Citizen, FLOOD_WARNING, NEAR_MAGMA, RingWish, Tile};

/// The big date at the top left, for example "Spring 4, Year 251".
pub(crate) fn date_label(world: &World) -> String {
    format!(
        "{} {}, Year {}",
        season_name(world.season()),
        world.day(),
        world.year()
    )
}

/// The day of the year a tick fell on, as "Autumn 12".
pub(crate) fn season_day(tick: u64) -> String {
    let day = tick % sim::SEASON_TICKS / sim::DAY_TICKS + 1;
    format!("{} {day}", season_name(sim::Season::at(tick)))
}

/// The day's weather in words, for the top line.
fn weather_words(world: &World) -> String {
    let words = world.weather().words();
    match world.frozen() {
        true => format!("{words}, frozen"),
        false => words.to_string(),
    }
}

/// The banner on the top line while the alert is raised.
fn alert_banner(world: &World) -> String {
    let alert = world.alert();
    match alert.shelter.filter(|_| alert.raised) {
        Some(b) => format!("     ALERT: shelter in burrow {}", b + 1),
        None => String::new(),
    }
}

/// What the colony has to eat or drink, as the chips count it.
fn supply(world: &World, need: Need) -> u32 {
    need.relief().iter().map(|&m| world.stock(m)).sum()
}

/// The words of a top bar chip.
pub(crate) fn chip_text(sim: &Sim, chip: Chip) -> String {
    let world = &sim.world;
    match chip {
        Chip::Citizens => format!("Citizens {}", world.citizens().len()),
        Chip::Food => format!("Food {}", supply(world, Need::Hunger)),
        Chip::Drink => match world.water_in_reach() {
            true => format!("Drink {} + water", supply(world, Need::Thirst)),
            false => format!("Drink {}", supply(world, Need::Thirst)),
        },
        Chip::Alerts => format!("Alerts {}", sim.watch.stacked(world).len()),
    }
}

/// The top bar after the chips: the colony, the weather and the alert banner.
pub(crate) fn status_line(sim: &Sim) -> String {
    format!(
        "{}     {}{}",
        sim.colony,
        weather_words(&sim.world),
        alert_banner(&sim.world),
    )
}

/// The whole top bar as one line, the chips and the status line together.
#[cfg(test)]
pub(crate) fn top_line(sim: &Sim, _view: &View) -> String {
    let n = sim.world.citizens().len();
    format!(
        "{}     {n} citizen{}     {}     {}     {}{}",
        sim.colony,
        if n == 1 { "" } else { "s" },
        chip_text(sim, Chip::Food),
        chip_text(sim, Chip::Drink),
        weather_words(&sim.world),
        alert_banner(&sim.world),
    )
}

/// What the box above the tray says: the tool, the size of a drag, the
/// stamp and the last thing that happened. Empty when there is nothing.
pub(crate) fn status_text(world: &World, view: &View) -> String {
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
        lines.extend(stamp_counts(world, view));
    }
    if let Some(status) = &view.status {
        lines.push(status.clone());
    }
    lines.join("\n")
}

/// The steps the stamp being placed would take, summed over its copies
/// ("Dig 18, walls 12, door 1, floor 9, roof 9, beds 3").
pub(crate) fn stamp_counts(world: &World, view: &View) -> Option<String> {
    let stamp = view.current_stamp()?;
    let hover = view.hover?;
    let area = Area::new(view.drag_start.unwrap_or(hover), hover);
    let mut total = sim::StepCounts::default();
    let stamp = stamps::stacked(stamp, area);
    for at in stamps::copies(&stamp, area) {
        let n = world.plan_stamp(&stamp, at).counts;
        total.dig += n.dig;
        total.walls += n.walls;
        total.doors += n.doors;
        total.floors += n.floors;
        total.roofs += n.roofs;
        total.beds += n.beds;
        total.furniture += n.furniture;
        total.stairs += n.stairs;
    }
    Some(total.text())
}

/// A book on the ground: its title, author, medium, how much it holds and
/// whether it is wet.
pub(crate) fn book_text(world: &World, id: sim::BookId) -> String {
    let b = &world.people().lore.books[id as usize];
    let by = b.author.map_or(String::new(), |a| {
        format!(" by {}", world.people().get(a).name())
    });
    let wet = world
        .wetness(id)
        .map_or(String::new(), |w| format!(", {}", w.word()));
    format!(
        "{} \"{}\"{by} ({} entries){wet}",
        b.medium.name(),
        b.title,
        b.contents.len()
    )
}

pub(crate) fn item_text(world: &World, id: sim::ItemId) -> String {
    let Some(item) = world.items().get(id) else {
        return String::new();
    };
    match item.book {
        Some(book) => book_text(world, book),
        None if item.kind == sim::ItemKind::Ring => "The First Star".to_string(),
        None => format!(
            "{} {}{}",
            crate::names::quality_name(item.quality),
            crate::names::made_item(item.material, item.kind),
            crate::names::set_with(world.gem_in(id))
        ),
    }
}

/// The words about the tile under the pointer, one phrase a line. Only
/// the debug toggle adds where the tile is.
pub(crate) fn hover_text(sim: &Sim, view: &View) -> String {
    let world = &sim.world;
    let Some(p) = view.hover else {
        return String::new();
    };
    let Some(tile) = world.map().get(p) else {
        return String::new();
    };
    let mut lines = phrases(&tile_text(world, view, p, tile));
    lines.extend(place_reason(world, view, p));
    if view.debug {
        lines.push(format!("Debug: tile {}, {}, {}", p.x, p.y, p.z));
    }
    lines.join("\n")
}

/// Why the stamp or workshop being placed cannot build on the hovered
/// tile, if the preview shows it red there. Water getting into a dig, or
/// magma or a cavern by a stamp, is said wherever the pointer is.
pub(crate) fn place_reason(world: &World, view: &View, p: Pos) -> Option<String> {
    if let Tool::Build(Piece::Furniture(Furniture::Workshop(kind))) = view.tool {
        let why = world.bench_misfit(p, kind)?;
        return Some(format!("Workshop cannot go here: {why}"));
    }
    if let Tool::Build(Piece::Furniture(Furniture::Ballista)) = view.tool {
        let why = world.piece_misfit(p, Furniture::Ballista)?;
        return Some(format!("Ballista cannot go here: {why}"));
    }
    let from = view.drag_start.unwrap_or(p);
    if let Tool::Dig(kind) = view.tool {
        return wet_digs(world, kind, from, p, view.z)
            .next()
            .map(|_| FLOOD_WARNING.to_string());
    }
    if view.tool != Tool::Stamp {
        return None;
    }
    let stamp = view.current_stamp()?;
    let (mut magma, mut here) = (false, None);
    for at in stamps::copies(stamp, Area::new(from, p)) {
        let plan = world.plan_stamp(stamp, at);
        for &(q, why) in plan.refused() {
            if why == FLOOD_WARNING {
                return Some(why.to_string());
            }
            magma |= why == NEAR_MAGMA;
            if q == p {
                here = here.or(Some(why));
            }
        }
    }
    if magma {
        return Some(NEAR_MAGMA.to_string());
    }
    here.map(|why| format!("Stamp cannot go here: {why}"))
}

/// Splits a comma-joined description into phrases, keeping what sits in
/// brackets whole, so a box never breaks a phrase across lines.
fn phrases(text: &str) -> Vec<String> {
    let text = text.replace("   ", ", ");
    let mut out = Vec::new();
    let mut now = String::new();
    let mut depth = 0;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth == 0 && ch == ',' && chars.peek() == Some(&' ') {
            chars.next();
            out.push(std::mem::take(&mut now));
        } else {
            now.push(ch);
        }
    }
    out.push(now);
    out.into_iter()
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut c = p.chars();
            c.next()
                .map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
        })
        .collect()
}

/// Everything the citizen card shows about the selected citizen.
pub(crate) struct Card {
    pub name: String,
    /// Folk and age, such as "Dwarf, 63, elder".
    pub who: String,
    pub state: String,
    /// Past offences judged, empty for none.
    pub record: String,
    /// Injuries in words, and what is missing to treat them.
    pub injuries: String,
    pub kin: String,
    /// "Friends: A, B; rival: C; married to D".
    pub bonds: String,
    /// "Mood: content", and the heaviest thoughts in words.
    pub mood: String,
    pub thoughts: String,
    /// What the First Star has done to them, and why they want it, or empty.
    pub ring: String,
    /// The curse they bear and their corruption, or empty.
    pub curse: String,
    /// "Worships: Aldric, keeper of the sun", or empty.
    pub faith: String,
    /// "Performed: the Silver Reel (dance) for 3, today", or empty.
    pub show: String,
    /// Each need's bar, from full to empty, and its word.
    pub needs: [(Need, f32, &'static str); 3],
    pub bedroom: String,
    /// "Clothes: cloth, 43 days left, 5 spares".
    pub clothes: String,
    /// "Winter clothes: cloth, 90 days left, in the wardrobe", or empty
    /// where it never gets cold.
    pub winter_clothes: String,
    /// It gets cold here, and they have no winter clothes.
    pub no_winter_clothes: bool,
    /// "Own things: bone carving, copper coin", or empty.
    pub things: String,
    pub tattered: bool,
    pub skills: String,
    /// "Fame: 2 masterworks", or empty before the first.
    pub fame: String,
    /// Attributes, personality and tastes in words.
    pub nature: String,
    /// Empty unless the debug toggle is on.
    pub debug: String,
}

/// The card of the selected citizen, if one is selected and alive.
pub(crate) fn card(sim: &Sim, view: &View) -> Option<Card> {
    let world = &sim.world;
    let id = view.selected?;
    let c = world.citizens().get(id)?;
    let mut who = String::new();
    if let Some(person) = c.person {
        let p = world.people().get(person);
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
        who = format!(
            "{}, {}{stage}{expecting}",
            p.folk.name(),
            p.age(world.year())
        );
    }
    if let Some(post) = world.post_of(id) {
        who = if who.is_empty() {
            post.name().to_owned()
        } else {
            format!("{who}, {}", post.name().to_lowercase())
        };
    }
    if world.is_keeper(id) {
        who = if who.is_empty() {
            "Keeper".to_owned()
        } else {
            format!("{who}, Keeper")
        };
    }
    if world.is_master(id) {
        who = if who.is_empty() {
            "Master wizard".to_owned()
        } else {
            format!("{who}, master wizard")
        };
    }
    let kin = kin_line(world, c)
        .unwrap_or_default()
        .replacen(", partner of ", "\nPartner: ", 1);
    let needs = Need::ALL.map(|need| {
        let left = 1.0 - f32::from(c.needs.get(need)) / f32::from(need.def().limit);
        (
            need,
            left.clamp(0.0, 1.0),
            need_word(need, c.needs.stage(need)),
        )
    });
    let skills = skills_line(c);
    let debug = if view.debug {
        let ticks = Need::ALL.map(|need| {
            format!(
                "{} {} ticks to next",
                need_title(need),
                c.needs.ticks_to_next(need)
            )
        });
        format!(
            "Debug: {id:?} at {}, {}, {}\n{}",
            c.pos.x,
            c.pos.y,
            c.pos.z,
            ticks.join(", ")
        )
    } else {
        String::new()
    };
    let who = if c.languages.is_empty() {
        who
    } else {
        let tongues: Vec<&str> = c.languages.iter().map(|f| f.name()).collect();
        format!("{who}. Speaks: {}", tongues.join(", "))
    };
    Some(Card {
        name: citizen_name(world, c),
        who,
        state: doing(world, id, c),
        record: match world.offences(id) {
            0 => String::new(),
            n => format!("Offences: {n}"),
        },
        injuries: injury_words(world, c),
        kin,
        bonds: bonds_line(world, c),
        mood: format!("Mood: {}", c.mood().words()),
        thoughts: thoughts_line(c),
        ring: ring_line(world, id, c),
        curse: curse_line(c),
        faith: faith_line(world, c),
        show: show_line(world, c),
        needs,
        bedroom: format!(
            "Bedroom: {}",
            if world.bedroom_of(id).is_some() {
                "yes"
            } else {
                "none"
            }
        ),
        clothes: clothes_line(
            set_of(world, id, false),
            world.pack_sets(id),
            world.hangs_clothes(id),
        ),
        winter_clothes: match set_of(world, id, true) {
            SetOf { days: 0, .. } if !world.gets_cold() => String::new(),
            set => winter_line(set, world.hangs_clothes(id)),
        },
        no_winter_clothes: world.gets_cold() && world.winter_left(id) == 0,
        things: match world.things_of(id) {
            [] => String::new(),
            own => format!("Own things: {}", things_text(world, own)),
        },
        tattered: world.tattered(id),
        skills: format!(
            "{}{}",
            skills.strip_prefix("Skills: ").unwrap_or(&skills),
            arcane_lines(world, c)
        ),
        fame: fame_line(world, c),
        nature: c.mind.words(),
        debug,
    })
}

/// Small things by name, one of each: "bone carving, copper coin".
pub(crate) fn things_text(world: &World, own: &[sim::MaterialId]) -> String {
    let names: Vec<String> = own
        .iter()
        .map(|&m| render::goods_name(world, m).replacen("coins", "coin", 1))
        .collect();
    names.join(", ")
}

/// "1 spare", "5 spares", or "no spares".
pub(crate) fn spares_text(spares: usize) -> String {
    match spares {
        0 => "no spares".to_string(),
        1 => "1 spare".to_string(),
        n => format!("{n} spares"),
    }
}

/// One of the two sets of clothes someone has.
#[derive(Clone, Copy)]
struct SetOf {
    days: u16,
    warm: bool,
    on: bool,
}

fn set_of(world: &World, id: CitizenId, winter: bool) -> SetOf {
    let on = world.in_winter_clothes(id) == winter;
    let (days, warm) = if on {
        (world.clothes_left(id), world.clad_warm(id))
    } else {
        let away = world.set_away(id);
        away.map_or((0, false), |a| (a.left, a.made == material::LEATHER))
    };
    SetOf { days, warm, on }
}

fn days_left(days: u16) -> String {
    match days {
        1 => "1 day left".to_string(),
        n => format!("{n} days left"),
    }
}

/// Where a set that is not on is kept.
fn kept(hung: bool) -> &'static str {
    if hung {
        "in the wardrobe"
    } else {
        "in the pack"
    }
}

/// Their normal set, how long it lasts and the spare ones they have.
fn clothes_line(set: SetOf, spares: usize, hung: bool) -> String {
    let made_of = if set.warm { "warm leather" } else { "cloth" };
    let normal = match (set.days, set.on) {
        (0, true) => "rags".to_string(),
        (0, false) => "none".to_string(),
        (n, true) => format!("{made_of}, {}", days_left(n)),
        (n, false) => format!("{made_of}, {}, {}", days_left(n), kept(hung)),
    };
    let spares = spares_text(spares)
        + if hung && spares > 0 {
            " in the wardrobe"
        } else {
            ""
        };
    format!("Clothes: {normal}, {spares}")
}

fn winter_line(set: SetOf, hung: bool) -> String {
    if set.days == 0 {
        return "Winter clothes: none".to_string();
    }
    let made_of = if set.warm { "leather" } else { "cloth" };
    let place = if set.on { "worn" } else { kept(hung) };
    format!(
        "Winter clothes: {made_of}, {}, {place}",
        days_left(set.days)
    )
}

/// How many masterworks they made, as the history tells it.
fn fame_line(world: &World, c: &Citizen) -> String {
    let made = c
        .person
        .map_or(0, |p| world.people().history.masterworks_by(p));
    match made {
        0 => String::new(),
        1 => "Fame: 1 masterwork".to_string(),
        n => format!("Fame: {n} masterworks"),
    }
}

/// "Friends: A, B; rival: C; married to D", whichever there are.
fn bonds_line(world: &World, c: &Citizen) -> String {
    let people = world.people();
    let names = |ids: Vec<sim::PersonId>| {
        ids.into_iter()
            .map(|id| people.get(id).name())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut parts = Vec::new();
    let friends: Vec<_> = c.bonds.friends().collect();
    if !friends.is_empty() {
        parts.push(format!("Friends: {}", names(friends)));
    }
    let rivals: Vec<_> = c.bonds.rivals().collect();
    if !rivals.is_empty() {
        parts.push(format!("rival: {}", names(rivals)));
    }
    if let Some(partner) = c.person.and_then(|p| people.get(p).partner) {
        parts.push(format!("married to {}", people.get(partner).name()));
    }
    parts.join("; ")
}

/// "Thinks: hungry, slept on the bare ground", the three heaviest thoughts.
fn thoughts_line(c: &Citizen) -> String {
    let words = c.thought_words();
    if words.is_empty() {
        return String::new();
    }
    format!("Thinks: {}", words.join(", "))
}

/// "Anisylu, the First Star: worn 40 days (months): refuses to take it off, toll 12%", or
/// why they long for it. Empty for one the ring has not touched.
fn ring_line(world: &World, id: CitizenId, c: &Citizen) -> String {
    let mark = c.ring_mark;
    if world.first_star().wearer == Some(id) {
        return format!(
            "{}: worn {} days ({}), {}. Toll {}%",
            sim::FIRST_STAR_TITLE,
            mark.days,
            mark.stage().words(),
            mark.stage().effect(),
            mark.toll / 10
        );
    }
    match world.ring_wish(id) {
        Some(RingWish::Longs) => format!(
            "Longs for the First Star: wore it {} days. Toll {}%, easing slowly",
            mark.days,
            mark.toll / 10
        ),
        Some(RingWish::Covets) => {
            "Covets the First Star: greedy, and the ring would lift a skill".into()
        }
        None if mark.days > 0 => format!(
            "Wore the First Star for {} days. Toll {}%",
            mark.days,
            mark.toll / 10
        ),
        None => String::new(),
    }
}

/// "Cursed: vampire for 12 days, works 20% slower. Wardings 2/5" and
/// "Corruption 35%, sours mood and slows work". Empty for a clean body.
fn curse_line(c: &Citizen) -> String {
    let mut parts = Vec::new();
    if let Some(k) = c.curse {
        let cure = if k.kind.lifts() {
            format!(". Wardings lift it: {}/{}", k.cure, sim::LIFT_CASTS)
        } else {
            ". Wardings only ease the rot".to_owned()
        };
        let what = if k.raised_from.is_some() {
            "Thrall"
        } else {
            "Cursed"
        };
        parts.push(format!(
            "{what}: {} for {} days, {}{cure}",
            k.kind.name(),
            k.days,
            k.kind.effect()
        ));
    }
    if c.corruption > 0 {
        let stage = if c.corruption >= sim::WASTING_AT {
            ", wasting: a point of harm a week"
        } else if c.corruption >= sim::CORRUPTED_AT {
            ", sours mood and slows work 10%"
        } else {
            ""
        };
        parts.push(format!(
            "Corruption {}/{}{stage}",
            c.corruption,
            sim::MAX_CORRUPTION
        ));
    }
    parts.join("\n")
}

/// Why neighbours of `f` think less of the colony each week, or empty.
pub(crate) fn opinion_line(world: &World, f: sim::FactionId) -> String {
    let shift = world.pressure_on(f);
    if shift == 0 {
        return String::new();
    }
    let p = world.pressure();
    let mut why = Vec::new();
    if p.casters > sim::MANY_CASTERS {
        why.push(format!(
            "{} casters (over {})",
            p.casters,
            sim::MANY_CASTERS
        ));
    }
    if p.dark > 0 {
        why.push(format!("{} dark: Rot, necromancers, undead", p.dark));
    }
    format!("Opinion falls {} a week: {}", -shift, why.join(", "))
}

/// "Worships: Aldric, keeper of the sun". Empty for one with no god.
fn faith_line(world: &World, c: &Citizen) -> String {
    match c.faith.deity {
        Some(d) => format!(
            "Worships: {}",
            world.people().pantheon[usize::from(d)].title()
        ),
        None => String::new(),
    }
}

/// "Performed: the Silver Reel (dance) for 3, today". Empty for one who
/// has not performed.
fn show_line(world: &World, c: &Citizen) -> String {
    let Some(s) = c.revelry.show else {
        return String::new();
    };
    let days = world.tick().saturating_sub(s.tick) / sim::DAY_TICKS;
    let when = match days {
        0 => "today".to_owned(),
        1 => "a day ago".to_owned(),
        n => format!("{n} days ago"),
    };
    format!(
        "Performed: {} for {}, {when}",
        world.people().arts[usize::from(s.form)].title(),
        s.audience
    )
}

/// "Hurt: bleeding leg, broken arm", and why no care is coming. Empty for
/// a whole body that is not sick.
pub(crate) fn injury_words(world: &World, c: &Citizen) -> String {
    if c.body.is_whole() && !c.sick() {
        return String::new();
    }
    let hurts: Vec<String> = c.body.injuries().iter().map(|i| i.words()).collect();
    let mut missing = Vec::new();
    if c.needs_doctor() && !world.has_doctor() {
        missing.push("no doctor");
    }
    if c.needs_care() && !world.has_hospital_bed() {
        missing.push("no hospital bed");
    }
    care_words(hurts, c.sick(), &missing)
}

/// "Hurt: ..." or, with no injury, "Sick: the rot", then what is missing.
fn care_words(mut hurts: Vec<String>, sick: bool, missing: &[&str]) -> String {
    let head = if hurts.is_empty() { "Sick" } else { "Hurt" };
    if sick {
        hurts.push("the rot".to_string());
    }
    let mut s = format!("{head}: {}", hurts.join(", "));
    if !missing.is_empty() {
        s += &format!(" ({})", missing.join(", "));
    }
    s
}

/// What a tile is made of and shaped like, in a few words.
pub(crate) fn tile_what(tile: Tile) -> String {
    let shape = match tile.shape() {
        Shape::Open => "open space",
        Shape::Wall => "wall",
        Shape::Floor => "floor",
        Shape::Stair => "stairs",
        Shape::Ramp => "ramp",
        Shape::Liquid => "water",
    };
    if !tile.revealed() {
        "unexplored rock".to_string()
    } else if matches!(tile.shape(), Shape::Open | Shape::Liquid) {
        shape.to_string()
    } else {
        format!("{} {shape}", render::made_of(tile.material()))
    }
}

/// How deep the water on `p` is: flowing water in units of 7, a lake or
/// river in levels down to its bed.
pub(crate) fn water_words(world: &World, p: Pos, tile: Tile) -> Option<String> {
    if !tile.revealed() {
        return None;
    }
    if tile.shape() == Shape::Liquid {
        let map = world.map();
        let levels = (0..p.z + 1)
            .take_while(|&d| {
                map.get(Pos::new(p.x, p.y, p.z - d))
                    .is_some_and(|t| t.shape() == Shape::Liquid)
            })
            .count();
        let word = if levels == 1 { "level" } else { "levels" };
        return Some(format!("{levels} {word} deep"));
    }
    match world.water_depth(p) {
        0 => None,
        d => Some(format!("water {d} of 7 deep")),
    }
}

/// Everything known about one tile.
fn tile_text(world: &World, view: &View, p: Pos, tile: Tile) -> String {
    let lost = world.unreachable_jobs();
    let mut s = String::new();
    s += &tile_what(tile);
    if tile.revealed() && matches!(tile.shape(), Shape::Wall | Shape::Floor) {
        s += &format!(
            ", sturdiness {}",
            sim::material::sturdiness(tile.material())
        );
    }
    if let Some(m) = world.door_material(p) {
        s += &format!(
            ", door of {}, sturdiness {}",
            render::material_name(m),
            sim::material::sturdiness(m)
        );
    }
    if let Some(e) = world.engraving(p) {
        s += &format!(", engraved ({}: {})", quality_name(e.quality), e.subject);
    } else if world.engrave_marks().contains(&p) {
        s += ", to be engraved";
    }
    if world.is_smoothed(p) {
        s += ", smoothed";
    } else if world.smooth_marks().contains(&p) {
        s += ", to be smoothed";
    }
    let digging = tile.designated() || matches!(view.tool, crate::Tool::Dig(_));
    if tile.revealed()
        && tile.shape() == Shape::Wall
        && tile.aquifer() != sim::Aquifer::None
        && digging
    {
        s += ", Aquifer: digging here lets water in";
    }
    if let Some(words) = water_words(world, p, tile) {
        s += &format!(", {words}");
    }
    if world.magma_depth(p) > 0 {
        s += ", magma";
    }
    if tile.revealed() {
        s += &format!(", {} C", world.temperature_at(p));
    }
    if world.stockpile().contains(&p) {
        s += ", stockpile";
        match world.store_bin(p) {
            Some(sim::StoreBin::Box) => s += " in a box",
            Some(sim::StoreBin::Barrel) => s += " in a barrel",
            None => {}
        }
    }
    if world.gather_zone().contains(&p) {
        s += ", gather zone";
    }
    for (_, c) in world.citizens().iter().filter(|(_, c)| c.pos == p) {
        s += &format!(", {}", citizen_name(world, c));
        if let Some(person) = c.person {
            s += &format!(" ({})", world.people().get(person).age(world.year()));
        }
        if !c.body.is_whole() {
            s += &format!(", {}", injury_words(world, c).to_lowercase());
        }
        s += &format!(", {}", c.mood().words());
    }
    for pr in world.prisoners().iter().filter(|pr| pr.cell == p) {
        let who = world.people().get(pr.person);
        s += &format!(", prisoner {} {}", who.given, who.family);
    }
    for (_, r) in world.raiders().iter().filter(|(_, r)| r.pos == p) {
        if let Some(b) = world.bands().iter().find(|b| b.party == r.band) {
            let town = &world.world_map().settlements[usize::from(b.from)].name;
            s += &match b.sneak {
                Some(sneak) if sneak.hidden => {
                    format!(", {} of {town} (sneaking)", sneak.threat.name())
                }
                Some(sneak) => format!(", {} of {town} ({})", sneak.threat.name(), b.words()),
                None => format!(", Raider of {town} ({})", b.words()),
            };
        }
    }
    for m in world.monsters().iter().filter(|m| m.pos == p) {
        s += &format!(", {} ({})", m.name, m.breed.name());
        if !m.body.is_whole() {
            s += &format!(", harm {} of {}", m.body.harm(), m.size);
        }
    }
    for b in world
        .bands()
        .iter()
        .filter(|b| b.siege.as_ref().is_some_and(|s| s.camp == p))
    {
        let town = &world.world_map().settlements[usize::from(b.from)].name;
        s += &format!(", Siege camp of {town} ({})", b.words());
    }
    for (_, a) in world.animals().iter().filter(|(_, a)| a.pos == p) {
        s += &format!(
            ", a {}{}{}{}{}{}{}",
            if a.tame() { "tame " } else { "" },
            a.species.name(),
            if a.fleeing && !a.fights() {
                " running away"
            } else {
                ""
            },
            match a.order {
                Some(AnimalOrder::Tame) => ", to tame",
                Some(AnimalOrder::Slaughter) => ", to slaughter",
                None => "",
            },
            match (a.hunter, a.lured()) {
                (Some(_), true) => ", being tamed",
                (Some(_), false) => ", hunted",
                (None, _) => "",
            },
            world.animal_words(a),
            a.owner
                .and_then(|o| world.citizens().get(o))
                .map_or(String::new(), |c| format!(
                    ", pet of {}",
                    citizen_name(world, c)
                ))
        );
    }
    if let Some(plot) = world.farms().get(&p) {
        let kind = world.plot_crop(p);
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
                if c.kind.surface() {
                    "under a roof"
                } else {
                    "in the open"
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
    if let Some(tree) = world.tree_base_at(p).and_then(|b| world.trees().get(&b)) {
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
        .filter_map(|&id| Some((id, world.items().get(id)?)))
        .map(|(id, i)| {
            let mut text = item_text(world, id);
            if i.book.is_none() && i.kind != ItemKind::Ring {
                if let Some(magic) = i.magic {
                    text += &format!(" ({})", magic.describe());
                }
                if let Some(statue) = world.statue(id) {
                    text += &format!(" ({})", statue.line);
                } else if let Some(artifact) = world.artifact_text(id) {
                    text += &format!(" [{artifact}]");
                }
            }
            text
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
        (
            Some(
                &piece @ (Furniture::Chair
                | Furniture::Table
                | Furniture::Coffin
                | Furniture::Statue
                | Furniture::Chest
                | Furniture::Wardrobe),
            ),
            _,
        ) => {
            let made = world
                .placed_items()
                .get(&p)
                .and_then(|&id| world.items().get(id))
                .map_or(String::new(), |i| {
                    format!(
                        " ({} {}){}",
                        quality_name(i.quality),
                        render::made_of(i.material),
                        crate::names::set_with(world.gem_at(p))
                    )
                });
            s += &format!(", {}{made}", piece_name(Piece::Furniture(piece)));
            if let Some(statue) = world.statue_at(p) {
                s += &format!(" ({})", statue.line);
            }
            match world.seat_free(p) {
                Some(true) => s += ", Seat (free)",
                Some(false) => s += ", Seat (taken)",
                None => {}
            }
        }
        (Some(&piece), Some(shop)) => {
            let recipe = shop.recipe();
            let recipes = shop.kind.base_recipes();
            let product = product_text(recipe);
            let (_, kept) = product.split_once(' ').expect("count then name");
            s += &format!(
                ", {}: {}{}, {} orders, {}, {}, input from {}, products to {}{}",
                piece_name(Piece::Furniture(piece)),
                recipe_text(&product, recipe),
                if recipes.len() > 1 {
                    let base = shop.kind.base_of(usize::from(shop.recipe));
                    let at = recipes.iter().position(|&r| r == base);
                    format!(" (recipe {} of {})", at.map_or(1, |i| i + 1), recipes.len())
                } else {
                    String::new()
                },
                shop.queue.iter().map(|l| l.left()).sum::<u16>(),
                match shop.keep_of(shop.recipe) {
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
            s += &format!(", input for the {name}");
        }
        if shop.links(Link::GiveTo).contains(&p) {
            s += &format!(", products of the {name}");
        }
    }
    if let Some(mech) = world.mechanisms().get(&p) {
        s += &match mech {
            sim::Mech::Lever(l) => format!(", lever driving {}", l.links.len()),
            sim::Mech::Bridge(b) if b.raised => ", bridge, raised".to_string(),
            sim::Mech::Bridge(_) => ", bridge".to_string(),
            sim::Mech::Trap(t) => match world.trap_status(p) {
                "Ready" => format!(", {}", t.kind.trap_name()),
                status => format!(", {}, {}", t.kind.trap_name(), status.to_lowercase()),
            },
            sim::Mech::Piston(p) if p.extended => ", piston wall, extended".to_string(),
            sim::Mech::Piston(_) => ", piston wall".to_string(),
            sim::Mech::PlumbPipe if world.pipe_wet(p) => ", pipe, full".to_string(),
            sim::Mech::PlumbPipe => ", pipe, dry".to_string(),
            sim::Mech::Floodgate(g) if g.shut => ", floodgate, shut".to_string(),
            sim::Mech::Floodgate(_) => ", floodgate, open".to_string(),
            sim::Mech::Grate(_) => ", grate".to_string(),
            sim::Mech::Door(g) if g.shut => ", door, locked".to_string(),
            sim::Mech::Door(_) => ", door".to_string(),
            sim::Mech::Hatch(g) if g.shut => ", hatch, locked".to_string(),
            sim::Mech::Hatch(_) => ", hatch".to_string(),
            sim::Mech::Plate(pl) if pl.down => ", pressure plate, pressed".to_string(),
            sim::Mech::Plate(_) => ", pressure plate".to_string(),
            sim::Mech::Sensor(s) => format!(
                ", {}, {}",
                piece_name(Piece::Mechanism(s.kind)),
                if s.on { "on" } else { "off" }
            ),
        };
    }
    if let Some(site) = world.sites().get(&p) {
        let brought = match (site.piece.item(), site.item) {
            (Some(_), Some(_)) => "brought".to_string(),
            (Some(_), None) => "waiting".to_string(),
            (None, _) => format!("{} of {} brought", site.brought(), site.piece.units()),
        };
        s += &format!(
            ", {}{} to build ({brought}: {}{})",
            if world.replacing().contains(&p) {
                "swap for new "
            } else {
                ""
            },
            piece_name(site.piece),
            cost_text(site.piece),
            site_note(world, p)
        );
    }
    if let Some((zone_id, zone)) = world.zone_at(p) {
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
            (ZoneKind::Hospital, _) => ", hospital",
            (ZoneKind::Pasture, _) => ", pasture",
            (ZoneKind::Temple, _) => ", temple",
            (ZoneKind::Tavern, _) => ", tavern",
            (ZoneKind::Jail, _) => ", jail cells",
            (ZoneKind::Guildhall, _) => ", guildhall",
            (ZoneKind::Vault, _) => ", vault (nothing here is stolen)",
            (ZoneKind::Tomb, _) => ", tomb",
            (ZoneKind::Library, _) => ", library",
            (ZoneKind::Office, Some(_)) => ", office (taken)",
            (ZoneKind::Office, None) => ", office (free)",
            (ZoneKind::Armory, _) => ", armory",
            (ZoneKind::Barracks, _) => ", barracks",
            (ZoneKind::ArcheryRange, _) => ", archery range",
            (ZoneKind::Warehouse, _) => ", warehouse",
            (ZoneKind::ThroneRoom, _) => ", throne room",
            (ZoneKind::BurialPit, _) => ", burial pit",
        };
        if zone.kind == ZoneKind::Library {
            s += &format!(" (value {})", world.library_value(zone_id));
        }
        if zone.kind == ZoneKind::Vault {
            let held = world.vault_artifacts().len();
            if held > 0 {
                s += &format!(
                    " (holds {held} artifact{})",
                    if held == 1 { "" } else { "s" }
                );
            }
        }
    } else if world.furniture().get(&p) == Some(&Furniture::Bed) {
        s += " (not in a bedroom or dormitory, so unused)";
    }
    if let Some(who) = world.buried_at(p) {
        s += &format!("   {}{}", RESTING_PLACE, dead_words(world, who));
    } else if world.furniture().get(&p) == Some(&Furniture::Coffin)
        && world
            .zone_at(p)
            .is_none_or(|(_, z)| z.kind != ZoneKind::Tomb)
    {
        s += " (not in a tomb, so unused)";
    }
    if let Some(held) = world.pits().get(&p) {
        s += &format!("   {} of {} buried here", held.len(), sim::PIT_HOLDS);
    }
    for who in world.bodies_at(p).take(BODIES_TOLD) {
        s += &format!("   {}", body_words(world, who));
    }
    let more = world.bodies_at(p).count().saturating_sub(BODIES_TOLD);
    if more > 0 {
        s += &format!(" and {more} more");
    }
    if let Some(pile) = world.piles().get(&p).filter(|pile| pile.amount > 0) {
        s += &format!(
            "   {} {} on the ground",
            pile.amount,
            render::goods_name(world, pile.material)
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
            } else if job.worker.is_none() && !job.blueprint && world.lacks_tool(ItemKind::Pick) {
                ", no pick available, waits".to_string()
            } else if job.blueprint {
                ", planned only".to_string()
            } else if job.worker.is_some() {
                ", being worked".to_string()
            } else {
                String::new()
            }
        );
    }
    if let Some(note) = world.flatten_note(p) {
        s += &format!("   {note}");
    }
    s
}

/// What a coffin or grave with somebody in it is called, before the name.
pub(crate) const RESTING_PLACE: &str = "Final resting place of ";

/// Who it is and the year they died.
pub(crate) fn dead_words(world: &World, who: sim::PersonId) -> String {
    let person = world.people().get(who);
    match person.gone {
        Some((year, _)) => format!("{} (died in year {year})", person.name()),
        None => person.name(),
    }
}

/// Bodies on one tile the hover names.
const BODIES_TOLD: usize = 3;

/// Somebody who lies out: "body of Ida (died in year 3)", with the folk of
/// one who never lived here.
pub(crate) fn body_words(world: &World, who: sim::PersonId) -> String {
    let what = if world.only_bones(who) {
        "bones"
    } else {
        "body"
    };
    let folk = world
        .is_stranger(who)
        .then(|| format!(", {}", world.people().get(who).folk.name()));
    format!(
        "{what} of {}{}",
        dead_words(world, who),
        folk.unwrap_or_default()
    )
}

/// The end of a site's tile text: the one material it is limited to, and
/// that none is left to bring, else whether it is being worked.
pub(crate) fn site_note(world: &World, p: Pos) -> String {
    let Some(site) = world.sites().get(&p) else {
        return String::new();
    };
    let picks: Vec<_> = site.material.iter().map(render::material_name).collect();
    let only = if picks.is_empty() {
        String::new()
    } else {
        format!(", only {}", picks.join(" and "))
    };
    if let Some(m) = world.site_short_of(p) {
        return format!("{only}, no {} available, waits", render::material_name(m));
    }
    if site.builder.is_some() {
        return format!("{only}, being worked");
    }
    only
}

/// What a citizen is busy with, in a few words.
pub(crate) fn doing(world: &World, id: CitizenId, c: &Citizen) -> String {
    let mut s = String::new();
    match c.job.and_then(|j| world.jobs().get(j)) {
        _ if c.feelings.sulk > 0 => s += "Sulking, refusing work",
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
            s += &format!("Going to {verb}");
        }
        Some(job) => {
            s += &format!(
                "{}, {}",
                dig_name(job.kind),
                if c.path.is_empty() {
                    format!("working {}%", job.progress * 100 / sim::DIG_TICKS)
                } else {
                    "on the way".to_string()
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
                let verb = if h.carrying { "Carrying" } else { "Fetching" };
                s += &format!(
                    "{verb} {} {}",
                    h.amount,
                    render::goods_name(world, h.material)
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
                            "{} {} {} for a {piece}",
                            if f.carrying { "Carrying" } else { "Fetching" },
                            f.amount,
                            render::material_name(f.material),
                        ),
                        None => format!(
                            "Building a {piece}, {}",
                            match world.sites().get(&site) {
                                Some(st) if c.path.is_empty() => {
                                    format!("{}%", st.progress * 100 / BUILD_TICKS)
                                }
                                _ => "on the way".to_string(),
                            }
                        ),
                    };
                }
                None => match (
                    c.craft,
                    c.craft.and_then(|k| world.workshops().get(&k.shop)),
                ) {
                    (Some(k), Some(shop)) => {
                        let name = piece_name(Piece::Furniture(Furniture::Workshop(shop.kind)));
                        s += &match k.fetch {
                            Some(f) => format!(
                                "{} {} {} for the {name}",
                                if f.carrying { "Carrying" } else { "Fetching" },
                                f.amount,
                                render::material_name(f.material),
                            ),
                            None if k.writing && c.path.is_empty() => write_words(world, shop),
                            None if c.path.is_empty() => format!(
                                "Working at the {name}, {}%",
                                shop.progress * 100 / shop.recipe().ticks
                            ),
                            None => format!("Going to the {name}"),
                        };
                    }
                    _ => s += &idle_words(world, id, c),
                },
            },
        },
    }
    if let Some(kind) = world.tool_kind(id) {
        s += &has_words(kind);
    }
    if let Some(why) = c.skipped {
        s += &format!(", {}", why.words());
    }
    s
}

/// The tool in hand at the end of a state line.
fn has_words(tool: sim::ItemKind) -> String {
    format!(", has {}", crate::beastlore::a_or_an(tool.name()))
}

/// "Writing <title>" for the order a scribe is at; a book not yet
/// written has no title, so it is named by what it is about.
fn write_words(world: &World, shop: &sim::Workshop) -> String {
    use sim::WriteKind;
    let Some(order) = shop.writes.first() else {
        return "Writing".to_string();
    };
    let what = match order.kind {
        WriteKind::Copy(b) => world
            .people()
            .lore
            .books
            .get(b as usize)
            .map_or("a book", |b| b.title.as_str()),
        WriteKind::Translate(b, _) => world
            .people()
            .lore
            .books
            .get(b as usize)
            .map_or("a book", |b| b.title.as_str()),
        WriteKind::History => "a history",
        WriteKind::Lore => "a book of lore",
        WriteKind::Belief => "hymns",
        WriteKind::Map => "a map",
        WriteKind::Spells => "a book of spells",
        WriteKind::Own(_) => world.open_wish().map_or("a book", |w| w.1),
    };
    format!("Writing {what}")
}

/// What someone with no job does: takes a body to its grave, mourns,
/// reads, or nothing.
fn idle_words(world: &World, id: CitizenId, c: &Citizen) -> String {
    if let Some(who) = c.bears {
        let trip = world.remains().get(&who).and_then(|r| r.trip);
        let verb = if trip.is_some_and(|t| t.lifted) {
            "Carrying"
        } else {
            "Fetching"
        };
        let what = if world.only_bones(who) {
            "bones"
        } else {
            "body"
        };
        return format!("{verb} the {what} of {}", world.people().get(who).name());
    }
    if let Some(dead) = world.mourning_for(id) {
        let verb = if world.mourning_at(id).is_some() {
            "Mourning at"
        } else {
            "Going to"
        };
        return format!("{verb} {}'s grave", world.people().get(dead).name());
    }
    if let Some(r) = c.reading {
        let books = &world.people().lore.books;
        return books
            .get(r.book as usize)
            .map_or("Reading".to_string(), |b| format!("Reading {}", b.title));
    }
    "Idle".to_string()
}

/// A page the world panel opens from its list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum WorldPage {
    Faction(sim::FactionId),
    Town(sim::SettlementId),
    Diplomacy,
}

/// A page the side panel opens when a workshop or a bedroom is clicked
/// on the map.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SitePage {
    Workshop(Pos),
    Lever(Pos),
    Piston(Pos),
    Gate(Pos),
    /// A bridge or spike trap: what drives it and why it is off.
    Sink(Pos),
    Engine(Pos),
    Power(Pos),
    /// A chest or wardrobe: whose it is and what is in it.
    Chest(Pos),
    Bedroom(sim::ZoneId),
    Library(sim::ZoneId),
    Warehouse(sim::ZoneId),
    /// The store a stockpile tile belongs to.
    Store(Pos),
    /// A farm plot: what it grows and what it can be set to grow.
    Farm(Pos),
    /// Who lies out on a tile.
    Bodies(Pos),
    /// A coffin or plain grave with somebody in it.
    Grave(Pos),
    /// Any other room zone: what it is and what it lacks.
    Zone(sim::ZoneId),
    Book(sim::BookId),
    /// A great monster's page: what it is, what it is made of and how it
    /// is built, how dangerous it is and what is written of it. The
    /// citizen is who saw it first, if it has just come.
    Beast(crate::beastlore::Great, Option<CitizenId>),
}

impl SitePage {
    /// The room the page is about.
    pub(crate) fn zone(self) -> Option<sim::ZoneId> {
        match self {
            SitePage::Bedroom(id)
            | SitePage::Library(id)
            | SitePage::Warehouse(id)
            | SitePage::Zone(id) => Some(id),
            _ => None,
        }
    }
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
    let known = sim::Known::of(&crate::legends::names_of_world(world), true);
    let mut factions: Vec<(usize, Vec<sim::SettlementId>)> = map
        .factions
        .iter()
        .enumerate()
        .map(|(f, faction)| {
            let mut towns = faction.towns.clone();
            towns.retain(|&t| known.place(t));
            towns.sort_by_key(days);
            (f, towns)
        })
        .filter(|&(f, _)| known.realm(f as sim::FactionId))
        .collect();
    factions.sort_by_key(|(_, towns)| towns.first().map_or(u32::MAX, days));
    let mut lines: Vec<(Option<WorldPage>, String)> =
        vec![(Some(WorldPage::Diplomacy), "Diplomacy".to_owned())];
    lines.extend(party_lines(world).into_iter().map(|l| (None, l)));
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
    let mut parties: Vec<_> = map
        .parties
        .iter()
        .filter(|p| !matches!(p.purpose, sim::Purpose::Sneak(_)))
        .map(|p| (p.days_to_go(map), p))
        .collect();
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
                sim::Purpose::Raid | sim::Purpose::Sneak(_) => {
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
                sim::Purpose::Mission(kind) => (
                    "Squad",
                    if p.homeward {
                        format!("home from {town}")
                    } else {
                        format!("to {town}: {}", kind.name().to_lowercase())
                    },
                ),
                sim::Purpose::Ruler => (
                    "Monarch",
                    if p.homeward {
                        format!("going home to {town}")
                    } else {
                        format!("from {town}")
                    },
                ),
                sim::Purpose::Noble => (
                    "Noble",
                    if p.homeward {
                        format!("going home to {town}")
                    } else {
                        format!("from {town}")
                    },
                ),
                sim::Purpose::Visitor(kind) => (
                    match kind {
                        sim::VisitorKind::Performer => "Performers",
                        sim::VisitorKind::Scholar => "Scholars",
                        sim::VisitorKind::Mercenary => "Mercenaries",
                        sim::VisitorKind::MonsterHunter => "Monster hunters",
                        sim::VisitorKind::Household => "Attendants",
                    },
                    if p.homeward {
                        format!("going home to {town}")
                    } else {
                        format!("from {town}")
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

/// The colony's rank and what the next one asks.
pub(crate) fn rank_line(world: &World) -> String {
    let rank = world.rank();
    let Some(next) = rank.next() else {
        return format!("Rank: {}", rank.name());
    };
    let (wealth, people) = next.needs();
    let now = world.wealth_log().last().copied().unwrap_or(0);
    let mut line = format!(
        "Rank: {}. {} needs wealth {wealth} and {people} citizens (now {now}, {})",
        rank.name(),
        next.name(),
        world.citizens().len()
    );
    let missing: Vec<&str> = (next.places())
        .filter(|&p| !world.place_works(p))
        .map(sim::Place::name)
        .collect();
    if !missing.is_empty() {
        line += &format!(". Missing: {}", missing.join(", "));
    }
    line
}

pub(crate) fn room_word(kind: sim::ZoneKind) -> &'static str {
    match kind {
        sim::ZoneKind::Bedroom => "bedroom",
        sim::ZoneKind::Dormitory => "dormitory",
        sim::ZoneKind::Hospital => "hospital",
        sim::ZoneKind::Pasture => "pasture",
        sim::ZoneKind::Temple => "temple",
        sim::ZoneKind::Tavern => "tavern",
        sim::ZoneKind::Jail => "jail",
        sim::ZoneKind::Guildhall => "guildhall",
        sim::ZoneKind::Vault => "vault",
        sim::ZoneKind::Tomb => "tomb",
        sim::ZoneKind::Office => "office",
        sim::ZoneKind::Library => "library",
        sim::ZoneKind::Armory => "armory",
        sim::ZoneKind::Barracks => "barracks",
        sim::ZoneKind::ArcheryRange => "archery range",
        sim::ZoneKind::Warehouse => "warehouse",
        sim::ZoneKind::ThroneRoom => "throne room",
        sim::ZoneKind::BurialPit => "burial pit",
    }
}

/// What a capital is to its realm, or what its ruler waits for.
pub(crate) fn court_line(world: &World) -> Option<String> {
    let map = world.world_map();
    if let Some(realm) = world.capital_of() {
        let realm = &map.factions[usize::from(realm)];
        let mut line = format!("Capital of {}", realm.name);
        if let Some(&seat) = realm.towns.first() {
            let town = &map.settlements[usize::from(seat)].name;
            line += &format!("; {town} is held by a steward");
        }
        return Some(line);
    }
    if world.rank() < sim::Rank::Capital {
        return None;
    }
    let Some(realm) = world.ruled_by() else {
        return Some("A free capital: the elected leader is its head".to_string());
    };
    if map.declared(realm) {
        return None;
    }
    let needs: Vec<&str> = world.court_needs().iter().map(|n| n.text()).collect();
    Some(if needs.is_empty() {
        format!(
            "The monarch of {} is expected",
            map.factions[usize::from(realm)].name
        )
    } else {
        format!("The monarch will not come without: {}", needs.join(", "))
    })
}

/// When the colony next votes for its leader.
pub(crate) fn election_line(world: &World) -> Option<String> {
    let days = world.days_to_election()?;
    let s = if days == 1 { "" } else { "s" };
    Some(format!("Next election in {days} day{s}"))
}

/// What a noble asks, in words.
pub(crate) fn ask_words(ask: sim::Ask) -> String {
    match ask {
        sim::Ask::Room { kind, tiles } => format!("a {} of {tiles} tiles", room_word(kind)),
        sim::Ask::Make { kind, total } => {
            let s = if total == 1 { "" } else { "s" };
            format!("{total} {}{s} in the colony", kind.name())
        }
        sim::Ask::NoExport { material } => {
            format!("no export of {}", crate::render::material_name(material))
        }
        sim::Ask::Beds { total } => format!("{total} beds in the colony"),
        sim::Ask::Workshops { total } => format!("{total} workshops in the colony"),
        sim::Ask::Goods { worth } => format!("trade goods worth {worth}"),
        sim::Ask::Court(need) => need.text().to_string(),
    }
}

/// The demand and the days left to meet it.
pub(crate) fn demand_line(world: &World, d: &sim::Demand) -> String {
    let days = d.deadline.saturating_sub(world.tick()) / sim::DAY_TICKS;
    format!(
        "The {} demands {}: {days} day{} left",
        world.noble_title(),
        ask_words(d.ask),
        if days == 1 { "" } else { "s" }
    )
}

/// A post holder's demand and the days left to meet it.
pub(crate) fn post_demand_line(world: &World, d: &sim::PostDemand) -> String {
    if world.holder(d.post).is_none() {
        let post = d.post.name();
        return format!(
            "The {post} demands {}: waiting for a {}",
            ask_words(d.ask),
            post.to_lowercase()
        );
    }
    let days = d.deadline.saturating_sub(world.tick()) / sim::DAY_TICKS;
    format!(
        "The {} demands {}: {days} day{} left",
        d.post.name(),
        ask_words(d.ask),
        if days == 1 { "" } else { "s" }
    )
}

/// What failing a post holder's demand costs.
pub(crate) fn post_demand_cost(world: &World, d: &sim::PostDemand) -> String {
    let mut line = format!(
        "Unmet by the deadline it fails: the {} is insulted",
        d.post.name()
    );
    if let Some(realm) = d.realm {
        let realm = &world.world_map().factions[usize::from(realm)].name;
        let loss = sim::DEMAND_FAILED_STANDING;
        line += &format!(" and standing with {realm} falls by {loss}");
    }
    line
}

/// A guild, its members and what it waits for.
pub(crate) fn guild_line(world: &World, g: &sim::Guild) -> String {
    let name = format!("{} ({})", g.name(), g.members.len());
    match g.deadline {
        Some(due) => {
            let days = due.saturating_sub(world.tick()) / sim::DAY_TICKS;
            format!(
                "{name} wants a guildhall of {} tiles: {days} day{} left",
                g.tiles,
                if days == 1 { "" } else { "s" }
            )
        }
        None if g.hall => format!("{name}: guildhall stands, members work faster"),
        None => format!("{name}: resting"),
    }
}

/// What failing a guild's demand costs, said before it is judged.
pub(crate) fn guild_cost(g: &sim::Guild) -> Option<String> {
    g.deadline.map(|_| {
        format!(
            "Unmet by the deadline the members sulk ({}); built, they cheer (+{}) and work {} levels better",
            sim::HALL_FAILED_MOOD,
            sim::HALL_MET_MOOD,
            sim::HALL_LEVELS
        )
    })
}

/// What failing the demand costs, said before it is judged.
pub(crate) fn demand_cost(world: &World, d: &sim::Demand) -> String {
    let realm = &world.world_map().factions[usize::from(d.realm)].name;
    let how = match d.ask {
        sim::Ask::NoExport { .. } => "Selling it abroad fails the demand",
        _ => "Unmet by the deadline it fails",
    };
    format!(
        "{how}: the {} is insulted and standing with {realm} falls by {}",
        world.noble_title(),
        sim::DEMAND_FAILED_STANDING
    )
}

/// The register name, or the arrival number for a colony without people.
pub(crate) fn citizen_name(world: &World, c: &Citizen) -> String {
    if let Some(dead) = c.curse.and_then(|k| k.raised_from) {
        return format!("Thrall of {}", world.people().get(dead).name());
    }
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

/// Aptitude, arcane skill and what each school still asks, as extra
/// lines under the skills; empty for a person without aptitude.
pub(crate) fn arcane_lines(world: &World, c: &Citizen) -> String {
    let Some(person) = c.person else {
        return String::new();
    };
    if !sim::has_aptitude(world.people().seed, person) {
        return String::new();
    }
    let mut text = format!("\nArcane aptitude, skill {}", c.skills.arcane());
    let charge = world.charge();
    let strain = c.strain.level;
    text.push_str(&format!(
        "\nStrain {strain}/{}, injury risk {}%. Charge {}/{}",
        sim::MAX_STRAIN,
        sim::injury_percent(strain),
        charge.now,
        charge.size
    ));
    for (school, name) in sim::SchoolId::ALL.iter().zip(SCHOOL_NAMES) {
        let mut blocks = sim::cast_blocks(&c.skills, true, *school);
        blocks.extend(sim::limit_blocks(charge.now, strain));
        let words: Vec<String> = blocks.iter().map(|&b| block_words(b)).collect();
        let state = if words.is_empty() {
            "can cast".to_owned()
        } else {
            words.join(", ")
        };
        text.push_str(&format!("\n{name}: {state}"));
    }
    let known: Vec<&str> = c
        .spells
        .list()
        .into_iter()
        .map(crate::spells::spell_name)
        .collect();
    if !known.is_empty() {
        text.push_str(&format!("\nSpells: {} (Spells panel)", known.join(", ")));
    }
    text
}

pub(crate) const SCHOOL_NAMES: [&str; 4] = ["Embers", "Deepstone", "Wardings", "Rot"];

pub(crate) fn block_words(block: sim::CastBlock) -> String {
    match block {
        sim::CastBlock::NoAptitude => "no aptitude".to_owned(),
        sim::CastBlock::NoCharge => "no charge".to_owned(),
        sim::CastBlock::TooStrained => "too strained".to_owned(),
        sim::CastBlock::NotLearned => "not learned".to_owned(),
        sim::CastBlock::NoGrave => "no grave within 3 tiles".to_owned(),
        sim::CastBlock::NoArcaneSkill => "needs Arcane 1".to_owned(),
        sim::CastBlock::Foundation { best, have, need } => {
            format!("needs {} {need} (has {have})", sim::trade(best))
        }
    }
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
    } else if p.ear_child() {
        format!("{child} of {}, got by an ear", name(p.father))
    } else {
        match people.born_of(c.person?) {
            Some(sire) => format!("{child} of {}, born of {sire}", name(p.mother)),
            None => format!("{child} of {} and {}", name(p.mother), name(p.father)),
        }
    };
    if let Some(ears) = people.ears_words(c.person?) {
        line += &format!(", {}", ears.to_lowercase());
    }
    if let Some(partner) = p.partner {
        line += &format!(", partner of {}", people.get(partner).name());
    }
    Some(line)
}

/// Days of clothes left at which a citizen counts as ragged.
const RAGGED_DAYS: u16 = 3;

/// How much a citizen needs the player's eye: starving or parched 100,
/// no bed 40, about to break 30, injured, ragged or low in mood 20 and
/// less, idle 10.
pub(crate) fn attention_score(world: &World, id: CitizenId, c: &sim::Citizen) -> u32 {
    let mut score = 0;
    for need in Need::ALL {
        score += match c.needs.stage(need) {
            Stage::Critical => 100,
            Stage::Urgent => 40,
            _ => 0,
        };
    }
    if world.stage_of(id) >= LifeStage::Adult && world.bedroom_of(id).is_none() {
        score += 40;
    }
    score += match c.mood() {
        sim::Mood::CloseToBreaking => 30,
        sim::Mood::Miserable => 20,
        sim::Mood::Unhappy => 10,
        _ => 0,
    };
    score += match (c.body.hurt(), c.body.is_whole()) {
        (true, _) => 20,
        (false, false) => 10,
        _ => 0,
    };
    if world.clothes_left(id) <= RAGGED_DAYS {
        score += 20;
    }
    if c.idle() {
        score += 10;
    }
    score
}

/// Citizens in arrival order, or with the highest attention score first
/// (arrival order among equals).
pub(crate) fn sorted_citizens(world: &World, attention: bool) -> Vec<(CitizenId, &sim::Citizen)> {
    let mut all: Vec<_> = world.citizens().iter().collect();
    if attention {
        all.sort_by_key(|(id, c)| (std::cmp::Reverse(attention_score(world, *id, c)), c.arrived));
    } else {
        all.sort_by_key(|(_, c)| c.arrived);
    }
    all
}

/// One line per citizen for the citizen panel, in arrival order or by
/// attention.
pub(crate) fn citizen_lines(world: &World, attention: bool) -> Vec<(CitizenId, String)> {
    sorted_citizens(world, attention)
        .into_iter()
        .map(|(id, c)| (id, citizen_line(world, id, c)))
        .collect()
}

/// A citizen's name, what they are doing and the needs not fine.
pub(crate) fn citizen_line(world: &World, id: CitizenId, c: &sim::Citizen) -> String {
    let mut line = format!("{}: {}", citizen_name(world, c), doing(world, id, c));
    for need in Need::ALL {
        let stage = c.needs.stage(need);
        if stage != Stage::Fine {
            line += &format!(", {}", need_word(need, stage).to_lowercase());
        }
    }
    line
}

/// The label of a need's bar on the citizen card.
pub(crate) fn need_title(need: Need) -> &'static str {
    match need {
        Need::Hunger => "Food",
        Need::Thirst => "Drink",
        Need::Sleep => "Sleep",
    }
}

/// How a citizen is doing on one need, in a word.
pub(crate) fn need_word(need: Need, stage: Stage) -> &'static str {
    match (need, stage) {
        (Need::Hunger, Stage::Fine) => "Fed",
        (Need::Hunger, Stage::Seek) => "Hungry",
        (Need::Hunger, Stage::Urgent) => "Very hungry",
        (Need::Hunger, Stage::Critical) => "Starving",
        (Need::Thirst, Stage::Fine) => "Quenched",
        (Need::Thirst, Stage::Seek) => "Thirsty",
        (Need::Thirst, Stage::Urgent) => "Very thirsty",
        (Need::Thirst, Stage::Critical) => "Parched",
        (Need::Sleep, Stage::Fine) => "Rested",
        (Need::Sleep, Stage::Seek) => "Tired",
        (Need::Sleep, Stage::Urgent) => "Very tired",
        (Need::Sleep, Stage::Critical) => "Exhausted",
    }
}

/// What the hover box says of a wild plant: its kind, how grown it is and
/// whether its fruit is ripe, and whether it is picked by climbing (in
/// the Gather zone) or falls in autumn.
pub(crate) fn plant_text(world: &World, at: sim::Pos, plant: &sim::Plant) -> String {
    let map = world.map();
    let (wide, tall, _) = map.size();
    let (land, wet) = Lands::of(world.world_map(), (wide, tall)).round(map, at);
    let mut s = format!(", {}", flora::name(plant.kind, land, wet));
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
    if let Some(feller) = world.orchard().get(&at) {
        s += if feller.is_some() {
            ", being felled"
        } else {
            ", marked for felling"
        };
    }
    s
}

/// Status, hover and card words joined, for tests that read all three.
#[cfg(test)]
pub(crate) fn info_text(sim: &Sim, view: &View) -> String {
    let mut lines = vec![status_text(&sim.world, view), hover_text(sim, view)];
    if let Some(c) = card(sim, view) {
        lines.extend([
            c.name, c.who, c.state, c.injuries, c.kin, c.bedroom, c.skills,
        ]);
    }
    lines.retain(|l| !l.is_empty());
    lines.join("\n")
}

/// Wealth levels where the sim changes what it does, nearest first.
fn wealth_marks() -> Vec<(u64, String)> {
    let mut marks = vec![(
        sim::FAME_WEALTH,
        "fame: word of the colony goes out".to_string(),
    )];
    for stage in &sim::STAGES[1..] {
        marks.push((stage.wealth, format!("wealth for a {}", stage.name)));
    }
    for k in 1..=4 {
        marks.push((k * sim::RAID_WEALTH, format!("raid draw x{}", k + 1)));
    }
    marks.sort();
    marks
}

/// The top bar's wealth meter: a bar toward the next level that matters.
pub(crate) fn wealth_meter(world: &World) -> String {
    let wealth = world.wealth();
    let marks = wealth_marks();
    let next = marks.iter().find(|(at, _)| *at > wealth);
    let Some((at, _)) = next else {
        return format!("Wealth {wealth} [##########] top");
    };
    let before = marks
        .iter()
        .rev()
        .find(|(m, _)| *m <= wealth)
        .map_or(0, |m| m.0);
    let filled = ((wealth - before) * 10 / (at - before)) as usize;
    format!(
        "Wealth {wealth} [{}{}] {at}",
        "#".repeat(filled),
        ".".repeat(10 - filled)
    )
}

/// How many levels still ahead the meter's hover lists.
const WEALTH_AHEAD: usize = 3;

/// What the meter's hover says: the levels and what counts toward wealth.
pub(crate) fn wealth_hover(world: &World) -> String {
    let wealth = world.wealth();
    let mut lines = vec![format!("Wealth {wealth}")];
    let marks = wealth_marks();
    let (reached, ahead): (Vec<_>, Vec<_>) = marks.into_iter().partition(|(at, _)| wealth >= *at);
    if let Some((at, what)) = reached.last() {
        lines.push(format!("{at}: {what} (reached)"));
    }
    for (at, what) in ahead.iter().take(WEALTH_AHEAD) {
        lines.push(format!("{at}: {what} (next)"));
    }
    if ahead.len() > WEALTH_AHEAD {
        lines.push(format!("  and {} more levels", ahead.len() - WEALTH_AHEAD));
    }
    lines.push("Counts toward wealth:".to_string());
    let sources = world.wealth_sources();
    for (source, value) in sources.iter().take(5) {
        let name = match source {
            sim::WealthSource::Goods(m) => render::material_name(*m).to_string(),
            sim::WealthSource::Items => "items".to_string(),
            sim::WealthSource::Vault => "vault".to_string(),
            sim::WealthSource::Beds => "beds".to_string(),
            sim::WealthSource::Workshops => "workshops".to_string(),
            sim::WealthSource::Wells => "wells".to_string(),
            sim::WealthSource::Books => "books".to_string(),
        };
        lines.push(format!("  {name} {value}"));
    }
    if sources.is_empty() {
        lines.push("  nothing yet".to_string());
    }
    lines.join("\n")
}

/// The colony's citizens by folk, like "Human 6, Dwarf 3, Elf 1".
pub(crate) fn folk_mix_text(world: &World) -> String {
    let mix = world.folk_mix();
    if mix.is_empty() {
        return "none".to_string();
    }
    let parts: Vec<String> = mix
        .iter()
        .map(|(folk, n)| format!("{} {n}", folk.name()))
        .collect();
    parts.join(", ")
}

/// What waits at the edge, who and where from, why, and how long they stay.
pub(crate) fn petition_text(world: &World, petition: &sim::Petition) -> String {
    let map = world.world_map();
    let party = &petition.party;
    let town = &map.settlements[usize::from(party.from)].name;
    let lead = world.people().get(party.members[0]).name();
    let n = party.members.len();
    let who = if n == 1 {
        lead
    } else {
        format!("{lead} and {} more", n - 1)
    };
    let why = match petition.reason {
        Some(sim::Reason::Beast) => " A beast ravaged their town.",
        Some(sim::Reason::Battle) => " Their town was fought over.",
        Some(sim::Reason::Guest) | None => "",
    };
    let days = petition.days_left;
    let s = if days == 1 { "" } else { "s" };
    let faction = map.settlements[usize::from(party.from)].faction;
    let ally = if !petition.defectors() && map.holds(faction, sim::TreatyKind::Alliance) {
        format!(" Allies of {}.", map.factions[usize::from(faction)].name)
    } else {
        String::new()
    };
    if let Some(kind) = petition.visitor {
        let a = if n == 1 {
            format!("a {}", kind.name())
        } else {
            kind.plural().to_string()
        };
        return format!(
            "{who} of {town}, {a}, ask to stay {} days. They leave in {days} day{s}.",
            sim::VISIT_DAYS
        );
    }
    if petition.guest_staying() {
        return format!(
            "{who} of {town}, a guest at the tavern, asks to stay for good.{ally} \
             They leave in {days} day{s}."
        );
    }
    let mark = if petition.defectors() {
        "Defectors: "
    } else {
        ""
    };
    format!("{mark}{who} of {town} ask to join.{ally}{why} They leave in {days} day{s}.")
}

/// The guests at the tavern: who, where from and how long they stay.
/// The labels of the buttons for the books the guests offer.
pub(crate) fn offer_labels(world: &World) -> Vec<String> {
    let Some(stay) = world.stay() else {
        return Vec::new();
    };
    stay.offers
        .iter()
        .map(|o| {
            let what = if o.artifact.is_some() {
                "artifact"
            } else {
                "book"
            };
            if o.price == 0 {
                format!("Accept {what}: {}", o.title)
            } else {
                format!("Buy {what} for {}: {}", o.price, o.title)
            }
        })
        .collect()
}

pub(crate) fn stay_text(world: &World) -> Option<String> {
    let stay = world.stay()?;
    let town = &world.world_map().settlements[usize::from(stay.party.from)].name;
    let lead = world.people().get(stay.party.members[0]).name();
    let n = stay.party.members.len();
    let who = if n == 1 {
        lead
    } else {
        format!("{lead} and {} more", n - 1)
    };
    let days = stay.days_left;
    Some(format!(
        "Visitors: {who} of {town}, {}, {days} day{} left",
        if n == 1 {
            stay.kind.name()
        } else {
            stay.kind.plural()
        },
        if days == 1 { "" } else { "s" }
    ))
}

/// The Turn away button, with what it costs.
pub(crate) fn turn_away_label(world: &World, petition: &sim::Petition) -> String {
    let cost = world.turn_away_cost(&[petition.party.id]);
    if cost == 0 {
        return "Turn away".to_string();
    }
    let map = world.world_map();
    let faction = map.settlements[usize::from(petition.party.from)].faction;
    format!(
        "Turn away (-{cost} with {})",
        map.factions[usize::from(faction)].name
    )
}

/// The families that have asked to join and await an answer.
pub(crate) fn joiners(world: &World) -> impl Iterator<Item = &sim::Petition> {
    world.petitions().iter().filter(|p| p.asked() && p.family())
}

pub(crate) fn join_title(count: usize) -> String {
    if count == 1 {
        "1 family asks to join".to_string()
    } else {
        format!("{count} families ask to join")
    }
}

/// The Turn away all button, with the standing it costs over every realm.
pub(crate) fn turn_away_all_label(world: &World) -> String {
    let asked: Vec<sim::PartyId> = joiners(world).map(|p| p.party.id).collect();
    match world.turn_away_cost(&asked) {
        0 => "Turn away all".to_string(),
        cost => format!("Turn away all (-{cost} standing)"),
    }
}

/// What the envoy asking for the First Star says, while one waits.
pub(crate) fn ring_demand_text(world: &World) -> Option<String> {
    let demand = world.ring_word().demand?;
    let map = world.world_map();
    let realm = &map.factions[usize::from(demand.realm)].name;
    let town = &map.settlements[usize::from(demand.from)].name;
    let days = demand.days_left;
    let s = if days == 1 { "" } else { "s" };
    Some(format!(
        "An envoy of {realm} from {town} asks for the First Star. {days} day{s} left."
    ))
}

pub(crate) fn ring_give_label() -> String {
    format!("Give the ring (+{})", sim::GIVE_STANDING)
}

/// Refusing costs standing and, in time, thieves or raiders.
pub(crate) fn ring_refuse_label(world: &World) -> String {
    let realm = world.ring_word().demand.map_or("them", |d| {
        world.world_map().factions[usize::from(d.realm)]
            .name
            .as_str()
    });
    format!(
        "Refuse (-{} with {realm}, thieves or raiders follow)",
        sim::REFUSE_STANDING
    )
}

/// How many of the latest combat log lines the alert stack shows.
const COMBAT_LINES: usize = 12;

/// What the combat log in the alert stack says: nothing when no blow
/// has been struck, one marker while it is closed, else the latest lines.
pub(crate) fn combat_log_lines(world: &World, open: bool) -> Vec<String> {
    let log = world.combat_log();
    if log.is_empty() {
        Vec::new()
    } else if open {
        log.iter()
            .skip(log.len().saturating_sub(COMBAT_LINES))
            .cloned()
            .collect()
    } else {
        vec![String::new()]
    }
}

/// Whether a combat log line tells of a blow that did no harm.
pub(crate) fn idle_blow(line: &str) -> bool {
    line.contains(" misses ") || line.contains(" but ") || line.ends_with(" lands wide")
}

#[cfg(test)]
mod tests {
    use super::{SetOf, care_words, clothes_line, idle_blow, phrases, water_words, winter_line};
    use sim::{Area, Command, Map, Pos, Shape, Tile, World, material};

    #[test]
    fn blows_that_do_no_harm_are_idle() {
        for line in [
            "Mizzle misses Drumma",
            "Korvma strikes Mizzle's leg but the armour holds",
            "A catapult stone from (3, 4) lands wide",
        ] {
            assert!(idle_blow(line), "{line}");
        }
        for line in [
            "Vorgtor cuts Mizzle's torso with a copper sword",
            "A ballista hits Mizzle",
            "Old Grimjaw is slain",
        ] {
            assert!(!idle_blow(line), "{line}");
        }
    }

    /// A lake two levels deep at x 0, open ground over a floor elsewhere.
    fn pond() -> World {
        let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
        for x in 0..8 {
            map.set(Pos::new(x, 0, 4), Tile::new(material::STONE, Shape::Floor));
            map.set(Pos::new(x, 0, 5), Tile::new(material::STONE, Shape::Open));
        }
        for z in [3, 4] {
            map.set(Pos::new(0, 0, z), Tile::new(material::WATER, Shape::Liquid));
        }
        map.reveal_from([Pos::new(4, 0, 5)]);
        World::new(map)
    }

    fn words(w: &World, p: Pos) -> Option<String> {
        water_words(w, p, w.map().get(p).unwrap())
    }

    #[test]
    fn clothes_say_what_they_are_how_long_they_last_and_the_spares() {
        let set = |days, warm, on| SetOf { days, warm, on };
        for (set, spares, hung, said) in [
            (
                set(43, false, true),
                5,
                false,
                "Clothes: cloth, 43 days left, 5 spares",
            ),
            (
                set(1, true, true),
                1,
                false,
                "Clothes: warm leather, 1 day left, 1 spare",
            ),
            (set(0, true, true), 0, true, "Clothes: rags, no spares"),
            (set(0, false, false), 0, true, "Clothes: none, no spares"),
            (
                set(9, false, true),
                2,
                true,
                "Clothes: cloth, 9 days left, 2 spares in the wardrobe",
            ),
            (
                set(9, false, false),
                0,
                false,
                "Clothes: cloth, 9 days left, in the pack, no spares",
            ),
        ] {
            assert_eq!(clothes_line(set, spares, hung), said);
        }
        for (set, hung, said) in [
            (
                set(90, true, true),
                true,
                "Winter clothes: leather, 90 days left, worn",
            ),
            (
                set(1, false, false),
                true,
                "Winter clothes: cloth, 1 day left, in the wardrobe",
            ),
            (
                set(8, false, false),
                false,
                "Winter clothes: cloth, 8 days left, in the pack",
            ),
            (set(0, false, false), true, "Winter clothes: none"),
        ] {
            assert_eq!(winter_line(set, hung), said);
        }
    }

    #[test]
    fn water_says_how_deep_it_is() {
        let mut w = pond();
        assert_eq!(
            words(&w, Pos::new(0, 0, 4)).as_deref(),
            Some("2 levels deep")
        );
        assert_eq!(words(&w, Pos::new(0, 0, 3)), None, "not seen yet");
        let dry = Pos::new(6, 0, 5);
        assert_eq!(words(&w, dry), None);
        w.submit(Command::PourWater {
            area: Area::single(dry),
            on: true,
        });
        w.apply_pending();
        assert_eq!(words(&w, dry).as_deref(), Some("water 7 of 7 deep"));
    }

    #[test]
    fn a_wet_book_says_so_and_looks_it_until_it_is_dry() {
        use crate::render::{WET_BOOK, looks_made_of};
        let mut w = pond();
        let p = Pos::new(6, 0, 5);
        let words = vec![sim::Knowledge::Lore(0)];
        let id = w.write_book(
            p,
            "Notes".into(),
            None,
            sim::Medium::Scroll,
            sim::Folk::Men,
            words,
        );
        let dry = "scroll \"Notes\" (1 entries)";
        assert_eq!(super::item_text(&w, id), dry);
        let look = |w: &World| looks_made_of(w, w.items().get(id).unwrap());
        assert_ne!(look(&w), WET_BOOK);
        let pour = |on| Command::PourWater {
            area: Area::single(p),
            on,
        };
        for _ in 0..50 {
            w.submit(pour(true));
            w.step();
        }
        assert_eq!(super::item_text(&w, id), format!("{dry}, wet"));
        assert_eq!(look(&w), WET_BOOK);
        w.submit(pour(false));
        w.apply_pending();
        assert_eq!(super::item_text(&w, id), format!("{dry}, drying"));
        assert_eq!(look(&w), WET_BOOK);
    }

    #[test]
    fn a_library_page_lists_its_books_by_what_each_adds() {
        let mut w = pond();
        let p = Pos::new(6, 0, 5);
        w.submit(Command::SetZone {
            area: Area::single(p),
            zone: Some(sim::ZoneKind::Library),
        });
        w.apply_pending();
        for (title, words) in [
            ("Songs", Vec::new()),
            ("Sparks", vec![sim::Knowledge::Arcane(0)]),
        ] {
            let (medium, folk) = (sim::Medium::Codex, sim::Folk::Men);
            w.write_book(p, title.into(), None, medium, folk, words);
        }
        let (zone, _) = w.zone_at(p).unwrap();
        let books = w.library_books(zone);
        let worth: Vec<String> = books.iter().map(|b| b.1.to_string()).collect();
        assert!(books[0].1 > books[1].1);
        let page = crate::pages::drawn_page(
            &w,
            &crate::tests::test_view(),
            super::SitePage::Library(zone),
        );
        let table = page.blocks.iter().find_map(|b| match b {
            crate::ui::page::Block::Table(_, rows) => Some(rows),
            _ => None,
        });
        let shown: Vec<_> = table
            .expect("a table")
            .iter()
            .map(|r| {
                (
                    r.cells[0].action,
                    r.cells[0].label.clone(),
                    r.cells[1].label.clone(),
                    r.cells[2].label.clone(),
                )
            })
            .collect();
        let row = |id, title: &str, worth: &String| {
            (
                Some(crate::Action::OpenBook(id)),
                title.to_string(),
                "no reader".to_string(),
                worth.clone(),
            )
        };
        assert_eq!(
            shown,
            [row(1, "Sparks", &worth[0]), row(0, "Songs", &worth[1])]
        );
        let value = books[0].1 + books[1].1;
        assert!(
            page.flatten()
                .contains(&vec![(None, format!("Value: {value}"))])
        );
    }

    #[test]
    fn a_library_page_names_the_librarian_and_what_waits() {
        use crate::Action;
        let mut w = pond();
        let p = Pos::new(6, 0, 4);
        w.submit(Command::SetZone {
            area: Area::single(p),
            zone: Some(sim::ZoneKind::Library),
        });
        w.apply_pending();
        let (zone, _) = w.zone_at(p).unwrap();
        let page = |w: &World| {
            let view = crate::tests::test_view();
            crate::pages::drawn_page(w, &view, super::SitePage::Library(zone)).flatten()
        };
        let posts = (
            Some(Action::OpenPost(sim::Post::Librarian)),
            "Posts".to_string(),
        );
        let none = vec![(None, "Librarian: none".to_string()), posts.clone()];
        assert!(page(&w).contains(&none));
        let mut view = crate::tests::test_view();
        view.site_page = Some(super::SitePage::Library(zone));
        let open = Action::OpenPost(sim::Post::Librarian);
        assert!(view.shown(&w, open));
        view.act(open);
        assert_eq!(view.panel, Some(crate::action::Panel::Posts));
        assert_eq!(view.post, Some(sim::Post::Librarian));
        let text = |w: &World| format!("{:?}", page(w));
        assert!(!text(&w).contains("Waiting"));
        assert!(!text(&w).contains("Copies and translations"));
        w.submit(Command::SpawnCitizen {
            at: Pos::new(7, 0, 4),
        });
        w.apply_pending();
        let (citizen, _) = w.citizens().iter().next().unwrap();
        let post = sim::Post::Librarian;
        w.submit(Command::Appoint { post, citizen });
        w.apply_pending();
        let who = crate::pages::name_of(&w, citizen);
        let named = vec![
            (None, "Librarian:".to_string()),
            (Some(Action::SelectCitizen(citizen)), who),
            posts,
        ];
        assert!(page(&w).contains(&named));
        let (medium, folk) = (sim::Medium::Codex, sim::Folk::Men);
        for _ in 0..2 {
            w.write_book(p, "Songs".into(), None, medium, folk, Vec::new());
        }
        assert!(page(&w).contains(&vec![(None, "Waiting: 2 loose".to_string())]));
        let switch = |on: &str| {
            let label = format!("Copies and translations: {on}");
            vec![(Some(Action::ToggleLibraryOrders), label)]
        };
        assert!(page(&w).contains(&switch("on")));
        let view = crate::tests::test_view();
        let off = view.world_command(Action::ToggleLibraryOrders, &w);
        assert_eq!(off, Some(Command::SetLibraryOrders { on: false }));
        w.submit(off.unwrap());
        w.apply_pending();
        assert!(page(&w).contains(&switch("off")));
        let switch = |on: &str| {
            let label = format!("People write their own books: {on}");
            vec![(Some(Action::ToggleOwnBooks), label)]
        };
        assert!(page(&w).contains(&switch("on")));
        let off = view.world_command(Action::ToggleOwnBooks, &w);
        assert_eq!(off, Some(Command::SetOwnBooks { on: false }));
        w.submit(off.unwrap());
        w.apply_pending();
        assert!(page(&w).contains(&switch("off")));
    }

    #[test]
    fn phrases_split_on_commas_but_keep_brackets_whole() {
        assert_eq!(phrases("a, b, c"), ["A", "B", "C"]);
        assert_eq!(phrases("a (x, y), b"), ["A (x, y)", "B"]);
        assert_eq!(phrases("one   two"), ["One", "Two"]);
        assert_eq!(phrases("solo"), ["Solo"]);
    }

    #[test]
    fn care_words_name_the_rot_and_what_is_missing() {
        let cut = vec!["cut leg".to_string()];
        assert_eq!(care_words(cut.clone(), false, &[]), "Hurt: cut leg");
        assert_eq!(care_words(cut, true, &[]), "Hurt: cut leg, the rot");
        assert_eq!(care_words(Vec::new(), true, &[]), "Sick: the rot");
        assert_eq!(
            care_words(Vec::new(), true, &["no doctor", "no hospital bed"]),
            "Sick: the rot (no doctor, no hospital bed)"
        );
    }

    #[test]
    fn a_state_line_says_an_axe_and_a_pick() {
        assert_eq!(super::has_words(sim::ItemKind::Axe), ", has an axe");
        assert_eq!(super::has_words(sim::ItemKind::Pick), ", has a pick");
    }
}
