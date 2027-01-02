//! The news and alert rows, and the news text of sim events.

use super::*;
use crate::ui::{Block, Cell, Row, widgets};

/// The status line for a death, a loss, a birth or a new couple.
pub(crate) fn life_news(world: &World, e: &Event) -> Option<String> {
    let name = |id| {
        world
            .citizens()
            .get(id)
            .map_or("A citizen".to_owned(), |c| hud::citizen_name(world, c))
    };
    let place = |at: Pos| format!("at ({}, {}, {})", at.x, at.y, at.z);
    Some(match *e {
        Event::CitizenDied { at, cause, .. } => {
            format!("A citizen died of {} {}", alerts::died_of(cause), place(at))
        }
        Event::CitizenSpiritedAway { at, .. } => {
            format!(
                "A child was {} {}",
                alerts::SPIRITED.to_lowercase(),
                place(at)
            )
        }
        Event::CitizenBorn {
            citizen,
            mother,
            at,
        } => format!(
            "{} was born to {} {}",
            name(citizen),
            name(mother),
            place(at)
        ),
        Event::Paired { a, b } => format!("{} and {} are now partners", name(a), name(b)),
        Event::MigrantsArrived { from, at, count } => format!(
            "{count} migrant{} from {} arrived {}",
            if count == 1 { "" } else { "s" },
            world.world_map().settlements[usize::from(from)].name,
            place(at)
        ),
        Event::PetitionRaised {
            from,
            count,
            defectors,
            ..
        } => format!(
            "{count} {}{} from {} wait at the edge for an answer",
            if defectors { "defector" } else { "migrant" },
            if count == 1 { "" } else { "s" },
            world.world_map().settlements[usize::from(from)].name
        ),
        Event::MigrantsTurnedAway { from, count, .. } => format!(
            "{count} migrant{} from {} were turned away",
            if count == 1 { "" } else { "s" },
            world.world_map().settlements[usize::from(from)].name
        ),
        Event::PetitionLapsed { from, count, .. } => format!(
            "{count} migrant{} from {} gave up waiting and went home",
            if count == 1 { "" } else { "s" },
            world.world_map().settlements[usize::from(from)].name
        ),
        Event::MigrantsPassedBy {
            from, to, count, ..
        } => format!(
            "{count} migrant{} from {} passed the colony by for {}",
            if count == 1 { "" } else { "s" },
            world.world_map().settlements[usize::from(from)].name,
            world.world_map().settlements[usize::from(to)].name
        ),
        Event::DefectorsMovedOn { from, count } => format!(
            "{count} defector{} from {} wandered on",
            if count == 1 { "" } else { "s" },
            world.world_map().settlements[usize::from(from)].name
        ),
        Event::DefectorsArrived { from, at, count } => format!(
            "{count} independent settler{} from {} arrived {}",
            if count == 1 { "" } else { "s" },
            world.world_map().settlements[usize::from(from)].name,
            place(at)
        ),
        Event::DefectorsSettled { from, town, count } => format!(
            "{count} independent settler{} from {} joined {}",
            if count == 1 { "" } else { "s" },
            world.world_map().settlements[usize::from(from)].name,
            world.world_map().settlements[usize::from(town)].name
        ),
        Event::VisitStarted { from, kind, count } => {
            let town = &world.world_map().settlements[usize::from(from)].name;
            let tale = if kind == sim::VisitorKind::Scholar {
                format!(", who tell of {town}")
            } else {
                String::new()
            };
            format!(
                "{count} {} from {town} came to stay at the tavern{tale}",
                if count == 1 {
                    kind.name()
                } else {
                    kind.plural()
                }
            )
        }
        Event::ArtifactArrived { at, how, .. } => {
            let how = match how {
                sim::Arrival::Gift => "was given to the colony",
                sim::Arrival::Trade => "was bought for the colony",
                sim::Arrival::Loot => "was taken from a fallen raider",
                sim::Arrival::Ruin => "was found in a ruin",
            };
            format!("An unidentified artifact {how} {}", place(at))
        }
        Event::InspirationStruck { .. } => {
            "A craftsman is struck by inspiration and asks for the finest material in store"
                .to_string()
        }
        Event::InspirationPassed { artifact, .. } => match artifact {
            Some(a) => format!(
                "A strange mood ended in a masterwork, {}{}",
                world.people().lore.artifacts[usize::from(a)].name,
                world
                    .artifact_material(a)
                    .map_or(String::new(), |m| format!(" of {}", render::made_of(m)))
            ),
            None => "A strange mood passed with no masterwork made".to_string(),
        },
        Event::VisitTurnedAway { from, kind, count } => format!(
            "{count} {} from {} went home without a stay",
            if count == 1 {
                kind.name()
            } else {
                kind.plural()
            },
            world.world_map().settlements[usize::from(from)].name
        ),
        Event::VisitEnded { from, kind, count } => format!(
            "The {} from {} ({count}) leave the tavern",
            kind.plural(),
            world.world_map().settlements[usize::from(from)].name
        ),
        Event::PartySetOut {
            party,
            purpose,
            from,
            count,
        } => {
            let town = &world.world_map().settlements[usize::from(from)].name;
            match purpose {
                sim::Purpose::Migrants => format!(
                    "{count} migrant{} set out from {town} for the colony",
                    if count == 1 { "" } else { "s" },
                ),
                sim::Purpose::Defectors(_) => format!(
                    "{count} {} left {town} to seek a new home",
                    if count == 1 { "person" } else { "people" }
                ),
                sim::Purpose::Envoy => {
                    let who = world
                        .parties()
                        .iter()
                        .find(|p| p.id == party)
                        .map_or("An envoy".to_owned(), |p| {
                            world.people().get(p.members[0]).name()
                        });
                    format!("{who} set out for {town} as envoy")
                }
                sim::Purpose::Mission(kind) => {
                    format!("{count} set out for {town}: {}", kind.name().to_lowercase())
                }
                sim::Purpose::Caravan => format!("A caravan set out from {town} for the colony"),
                sim::Purpose::Noble => format!("A noble set out from {town} for the colony"),
                sim::Purpose::Ruler => format!("The monarch set out from {town} for the colony"),
                sim::Purpose::Visitor(kind) => format!(
                    "{count} {} set out from {town} for the colony",
                    if count == 1 {
                        kind.name()
                    } else {
                        kind.plural()
                    }
                ),
                // The colony learns of a raid only when it is seen (RaidSeen).
                sim::Purpose::Raid | sim::Purpose::Sneak(_) => return None,
            }
        }
        Event::EnvoyReturned {
            from, kind, agreed, ..
        } => {
            let map = world.world_map();
            let town = &map.settlements[usize::from(from)];
            format!(
                "The envoy is back from {}: {} {} a {} treaty",
                town.name,
                map.factions[usize::from(town.faction)].name,
                if agreed { "agreed to" } else { "refused" },
                kind.name().to_lowercase()
            )
        }
        Event::MissionFought {
            town,
            kind,
            won,
            fallen,
            ..
        } => format!(
            "The squad {} at {} and {}, {fallen} lost",
            kind.name().to_lowercase(),
            world.world_map().settlements[usize::from(town)].name,
            if won { "won" } else { "was beaten" }
        ),
        Event::MissionReturned { town, kind, .. } => format!(
            "The squad is back from {}: {}",
            world.world_map().settlements[usize::from(town)].name,
            kind.name().to_lowercase()
        ),
        Event::EnvoyStopped { citizen, town } => format!(
            "{} gave up the way to {}",
            name(citizen),
            world.world_map().settlements[usize::from(town)].name
        ),
        Event::CaravanTurnedAway { from, at } => format!(
            "A caravan from {} found no broker and left {}",
            world.world_map().settlements[usize::from(from)].name,
            place(at)
        ),
        Event::CaravanAtDepot { from, .. } => format!(
            "A caravan from {} waits at the depot",
            world.world_map().settlements[usize::from(from)].name
        ),
        Event::CaravanLeft { from } => format!(
            "The caravan from {} left the depot",
            world.world_map().settlements[usize::from(from)].name
        ),
        Event::Traded { from } => format!(
            "Traded with the caravan from {}",
            world.world_map().settlements[usize::from(from)].name
        ),
        Event::CaravanArrived { from, at } => format!(
            "A caravan from {} left goods {}",
            world.world_map().settlements[usize::from(from)].name,
            place(at)
        ),
        Event::WarBegun { faction } => crate::alerts::war_begun_words(world, faction),
        Event::TermsOffered { faction, tribute } => format!(
            "The {} offers tribute worth {tribute} to end the war",
            world.world_map().factions[usize::from(faction)].name
        ),
        Event::WarEnded { faction } => format!(
            "The war with the {} is over",
            world.world_map().factions[usize::from(faction)].name
        ),
        Event::ReliefCame { faction } => format!(
            "The army of the {} came to our aid",
            world.world_map().factions[usize::from(faction)].name
        ),
        Event::ExportAsked { town } => format!(
            "{} asks the colony for goods",
            world.world_map().settlements[usize::from(town)].name
        ),
        Event::ExportMet { town } => format!(
            "{} has the goods it asked for",
            world.world_map().settlements[usize::from(town)].name
        ),
        Event::ExportMissed { town } => format!(
            "{} did not get the goods it asked for",
            world.world_map().settlements[usize::from(town)].name
        ),
        Event::TreatyEnded { faction, kind } => format!(
            "The {} treaty with {} ended",
            kind.name().to_lowercase(),
            world.world_map().factions[usize::from(faction)].name
        ),
        Event::RaidSeen {
            from, count, days, ..
        } => format!(
            "Raiders! {count} from {} are {days} day{} away",
            world.world_map().settlements[usize::from(from)].name,
            if days == 1 { "" } else { "s" }
        ),
        Event::RaidArrived { from, at, count } => format!(
            "{count} raiders from {} reached the edge {}",
            world.world_map().settlements[usize::from(from)].name,
            place(at)
        ),
        Event::RaidFled { from } => format!(
            "The raiders from {} are running",
            world.world_map().settlements[usize::from(from)].name
        ),
        Event::RaidLeft {
            from,
            survivors,
            loot,
        } => format!(
            "The raiders from {} left: {survivors} survived, carrying goods worth {loot}",
            world.world_map().settlements[usize::from(from)].name
        ),
        Event::RaidHome {
            from,
            survivors,
            loot,
            ..
        } => format!(
            "{survivors} raiders got home to {} with goods worth {loot}",
            world.world_map().settlements[usize::from(from)].name
        ),
        Event::Performed {
            citizen,
            form,
            audience,
            score,
        } if score >= sim::NOTABLE_SCORE => format!(
            "{} performed {} for {audience}",
            name(citizen),
            world.people().arts[usize::from(form)].title()
        ),
        Event::LeverPulled { at } => format!("A lever was pulled {}", place(at)),
        Event::TrapSprung { at } => format!("A spike trap sprang {}", place(at)),
        Event::PistonMoved { at, crushed } if crushed > 0 => {
            format!("A piston wall crushed {crushed} {}", place(at))
        }
        Event::RaiderSlain { at } => format!("A raider was killed {}", place(at)),
        Event::MonsterSlain { at } => format!("A monster was killed {}", place(at)),
        Event::BeastKilledRaiders {
            ref by,
            folk,
            from,
            count,
            ..
        } => format!(
            "{by} killed {} of {}",
            folk_counted(folk, count),
            world.world_map().settlements[usize::from(from)].name
        ),
        Event::BeastKilledAnimal {
            ref by,
            species,
            at,
        } => format!("{by} killed a tame {} {}", species.name(), place(at)),
        _ => return None,
    })
}

fn folk_counted(folk: sim::Folk, count: u16) -> String {
    use sim::Folk::*;
    let (one, many) = match folk {
        Men => ("a man", "men"),
        Dwarf => ("a dwarf", "dwarves"),
        Elf => ("an elf", "elves"),
        Orc => ("an orc", "orcs"),
        Goblin => ("a goblin", "goblins"),
        StagWildblood => ("a stag wildblood", "stag wildbloods"),
        HareWildblood => ("a hare wildblood", "hare wildbloods"),
        BoarWildblood => ("a boar wildblood", "boar wildbloods"),
        HalfElf => ("a half-elf", "half-elves"),
    };
    match count {
        1 => one.to_owned(),
        n => format!("{n} {many}"),
    }
}

/// A row a kind: its filter, and for kinds that can pause the pause
/// setting.
fn filter_row(settings: &alerts::Settings, kind: alerts::Kind) -> Row {
    let shown = if settings.shows(kind) {
        "shown"
    } else {
        "hidden"
    };
    let mut cells = vec![widgets::toggle(
        &format!("{}: {shown}", kind.label()),
        settings.shows(kind),
        Action::AlertShown(kind),
    )];
    if kind.can_pause() {
        let pause = if settings.pauses(kind) { "on" } else { "off" };
        cells.push(widgets::toggle(
            &format!("Pause: {pause}"),
            settings.pauses(kind),
            Action::AlertPause(kind),
        ));
    }
    Row {
        action: None,
        cells,
        flat: None,
    }
}

/// A log line, newest first: where it happened, and the page it names.
pub(crate) fn log_block(e: &alerts::Entry) -> Block {
    let mut cells = vec![Cell::new(e.go(), format!("{}: {}", e.date, e.text))];
    cells.extend(e.page.map(|page| {
        let open = match page {
            alerts::Page::Citizen(id) => Action::SelectCitizen(id),
            alerts::Page::Subject(sim::Subject::Book(id)) => Action::OpenBook(id),
            alerts::Page::Subject(who) => Action::OpenSubject(who),
        };
        widgets::button("Open", open)
    }));
    Block::Line(cells)
}

/// The news panel: the log, newest first, under a Filters drawer that
/// holds a row a kind when open.
pub(crate) fn news_page(watch: &alerts::Watch, drawer: bool) -> Page {
    let settings = watch.settings();
    let mut blocks = widgets::frame(
        "News (F10)",
        vec![Block::Line(vec![widgets::toggle(
            "Filters",
            drawer,
            Action::ToggleNewsFilters,
        )])],
    );
    if drawer {
        let rows = alerts::Kind::ALL
            .into_iter()
            .map(|kind| filter_row(settings, kind))
            .collect();
        blocks.push(widgets::table(&[("", 300.0), ("", 100.0)], rows));
    }
    let before = blocks.len();
    blocks.extend(watch.log().map(log_block));
    if blocks.len() == before {
        blocks.push(Block::Empty("No news".to_string()));
    }
    Page { blocks }
}

/// Raises the alert in the shelter picked, else the burrow the tools
/// paint, or lifts it when raised.
pub(crate) fn alert_command(world: &World, picked: Option<u32>) -> Option<Command> {
    let alert = world.alert();
    if alert.raised {
        return Some(Command::ReleaseAlert);
    }
    let shelter = alert
        .shelter
        .filter(|b| world.burrows().contains_key(b))
        .or(current_burrow(world, picked))?;
    Some(Command::RaiseAlert { shelter })
}

/// The alert controls: raise or lift, level, auto.
pub(crate) fn alert_rows(world: &World) -> Vec<PanelRow> {
    let alert = world.alert();
    let verb = if alert.raised { "Release" } else { "Raise" };
    let auto = if alert.auto { "on" } else { "off" };
    vec![vec![
        (Some(Action::ToggleAlert), format!("{verb} alert")),
        (
            Some(Action::CycleAlertLevel),
            format!("Level: {}", alert.level.name()),
        ),
        (Some(Action::ToggleAlertAuto), format!("Auto: {auto}")),
    ]]
}
