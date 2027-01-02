//! The Debug panel: starts events, places and changes things, and runs
//! time ahead. Everything it does to the world is a [`Command::Debug`].

use std::sync::Mutex;

use super::*;
use crate::ui::{Block, Cell, Tone, widgets};
use sim::{
    Area, Command, DAY_TICKS, DebugAction, DebugEvent, ItemKind, MaterialId, Need, Pos,
    SEASON_TICKS, Species, YEAR_TICKS, material,
};

/// The goods that can be placed.
const GOODS: [MaterialId; 49] = [
    material::FOOD,
    material::DRINK,
    material::MEAL,
    material::BREW,
    material::STONE,
    material::BLOCK,
    material::WOOD,
    material::PLANKS,
    material::ORE,
    material::COPPER_ORE,
    material::TIN_ORE,
    material::IRON_ORE,
    material::METAL,
    material::COPPER_BAR,
    material::TIN_BAR,
    material::IRON_BAR,
    material::BRONZE_BAR,
    material::STEEL_BAR,
    material::CHARCOAL,
    material::CLOTH,
    material::LEATHER,
    material::BONE,
    material::WYRM_BONE,
    material::WOOL,
    material::PAPER,
    material::MEDICINE,
    material::SILVER,
    material::GOLD,
    material::RUBY,
    material::DIAMOND,
    material::SUNROOT_SEED,
    material::DIMCAP_SEED,
    material::COPPER_COINS,
    material::SILVER_COINS,
    material::GOLD_COINS,
    material::SYLUVEL_COINS,
    material::cut_of(material::GARNET, 0),
    material::cut_of(material::RUBY, 1),
    material::cut_of(material::DIAMOND, 2),
    material::ash_of(0),
    material::ash_of(1),
    material::ash_of(2),
    material::ash_of(3),
    material::ash_of(4),
    material::ash_of(5),
    material::ash_of(6),
    material::ash_of(7),
    material::ash_of(8),
    material::ash_of(9),
];
const AMOUNTS: [u16; 5] = [1, 5, 10, 50, 100];
const TIMES: [(&str, u64); 4] = [
    ("1 tick", 1),
    ("1 day", DAY_TICKS),
    ("1 season", SEASON_TICKS),
    ("1 year", YEAR_TICKS),
];

/// Item kinds that can be placed: a book needs something written in it.
fn items() -> impl Iterator<Item = ItemKind> {
    ItemKind::ALL.into_iter().filter(|&k| k != ItemKind::Book)
}

/// Time being run ahead.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Jump {
    pub(crate) left: u64,
    pub(crate) total: u64,
    /// The colony it started in, set at its first tick.
    pub(crate) era: Option<u64>,
}

impl Jump {
    pub(crate) fn words(self) -> String {
        format!(
            "Running ahead: {}%",
            (self.total - self.left) * 100 / self.total
        )
    }
}

/// What the panel has picked.
#[derive(Default)]
pub(crate) struct State {
    animal: usize,
    tame: bool,
    goods: usize,
    item: usize,
    amount: usize,
    labor: usize,
    level: u8,
    pub(crate) jump: Option<Jump>,
    blocked: Mutex<Option<(Moment, Blocked)>>,
}

/// The colony, its tick and the commands applied to it: while these stand,
/// so do the reasons events are blocked, and some take long to find.
type Moment = (u64, u64, u64);
type Blocked = [Option<&'static str>; DebugEvent::ALL.len()];

/// A list the panel steps through.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Pick {
    Animal,
    Goods,
    Item,
    Amount,
    Labor,
    Level,
}

/// What a click on the map does with a debug tool in hand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DebugTool {
    Citizen,
    Animal(Species, bool),
    Goods(MaterialId, u16),
    Items(ItemKind, MaterialId, u16),
    Heal,
    Kill,
    Fire(bool),
    Water(bool),
    Magma(bool),
}

impl DebugTool {
    pub(crate) fn label(self) -> &'static str {
        match self {
            DebugTool::Citizen => "Place citizen",
            DebugTool::Animal(..) => "Place animal",
            DebugTool::Goods(..) => "Place goods",
            DebugTool::Items(..) => "Place items",
            DebugTool::Heal => "Heal",
            DebugTool::Kill => "Kill",
            DebugTool::Fire(true) => "Set fire",
            DebugTool::Fire(false) => "Put out fire",
            DebugTool::Water(true) => "Fill water",
            DebugTool::Water(false) => "Drain",
            DebugTool::Magma(true) => "Fill magma",
            DebugTool::Magma(false) => "Drain",
        }
    }

    /// The order for a click or drag over `area`.
    pub(crate) fn command(self, area: Area) -> Command {
        let at: Pos = area.min();
        Command::Debug(match self {
            DebugTool::Citizen => DebugAction::Spawn {
                at,
                animal: None,
                tame: false,
            },
            DebugTool::Animal(species, tame) => DebugAction::Spawn {
                at,
                animal: Some(species),
                tame,
            },
            DebugTool::Goods(material, amount) => DebugAction::Goods {
                at,
                material,
                amount,
            },
            DebugTool::Items(kind, material, count) => DebugAction::Items {
                at,
                kind,
                material,
                count,
            },
            DebugTool::Heal => DebugAction::Heal { area },
            DebugTool::Kill => DebugAction::Kill { area },
            DebugTool::Fire(on) => DebugAction::Fire { area, on },
            DebugTool::Water(on) => DebugAction::Water { area, on },
            DebugTool::Magma(on) => DebugAction::Magma { area, on },
        })
    }
}

/// A button of the panel other than the map tools.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Cheat {
    Event(DebugEvent),
    Step(Pick, i8),
    Tame,
    SetSkill,
    /// Meets the need, or makes it critical.
    Need(Need, bool),
    Stress(u16),
    FinishWork,
    Reveal,
    /// Runs this many ticks ahead.
    Jump(u64),
    StopJump,
}

impl State {
    fn blocked(&self, world: &World, era: u64) -> Blocked {
        let now = (era, world.tick(), world.commands_applied());
        let mut held = self.blocked.lock().expect("never poisoned");
        match *held {
            Some((then, blocked)) if then == now => blocked,
            _ => {
                let blocked = DebugEvent::ALL.map(|e| world.debug_blocked(e));
                *held = Some((now, blocked));
                blocked
            }
        }
    }

    /// Takes in a click that changes only what is picked or the clock.
    pub(crate) fn apply(&mut self, cheat: Cheat) {
        match cheat {
            Cheat::Step(pick, by) => {
                let (at, len) = match pick {
                    Pick::Animal => (&mut self.animal, crate::arena::ANIMALS.len()),
                    Pick::Goods => (&mut self.goods, GOODS.len()),
                    Pick::Item => (&mut self.item, items().count()),
                    Pick::Amount => (&mut self.amount, AMOUNTS.len()),
                    Pick::Labor => (&mut self.labor, LABORS.len()),
                    Pick::Level => {
                        let to = i16::from(self.level) + i16::from(by);
                        self.level = to.clamp(0, i16::from(sim::MAX_LEVEL)) as u8;
                        return;
                    }
                };
                *at = (*at as isize + isize::from(by)).rem_euclid(len as isize) as usize;
            }
            Cheat::Tame => self.tame = !self.tame,
            Cheat::Jump(ticks) => {
                self.jump = Some(Jump {
                    left: ticks,
                    total: ticks,
                    era: None,
                });
            }
            Cheat::StopJump => self.jump = None,
            Cheat::Event(_)
            | Cheat::SetSkill
            | Cheat::Need(..)
            | Cheat::Stress(_)
            | Cheat::FinishWork
            | Cheat::Reveal => {}
        }
    }

    /// The order a click sends to the world, if it changes the world.
    pub(crate) fn command(&self, cheat: Cheat, selected: Option<CitizenId>) -> Option<Command> {
        Some(Command::Debug(match cheat {
            Cheat::Event(event) => DebugAction::Event(event),
            Cheat::SetSkill => DebugAction::Skill {
                citizen: selected?,
                labor: self.labor as u8,
                level: self.level,
            },
            Cheat::Need(need, met) => DebugAction::Need {
                citizen: selected?,
                need,
                value: if met { 0 } else { need.def().critical },
            },
            Cheat::Stress(stress) => DebugAction::Stress {
                citizen: selected?,
                stress,
            },
            Cheat::FinishWork => DebugAction::FinishWork,
            Cheat::Reveal => DebugAction::Reveal,
            Cheat::Jump(_) => DebugAction::Jump,
            Cheat::Step(..) | Cheat::Tame | Cheat::StopJump => return None,
        }))
    }
}

fn need_name(need: Need) -> &'static str {
    match need {
        Need::Hunger => "Hunger",
        Need::Thirst => "Thirst",
        Need::Sleep => "Sleep",
    }
}

fn button(cheat: Cheat, label: impl Into<String>) -> Cell {
    Cell::new(Some(Action::Cheat(cheat)), label)
}

fn tools(held: Tool, tools: &[DebugTool]) -> Block {
    Block::Buttons(
        tools
            .iter()
            .map(|&t| {
                let tool = Tool::Debug(t);
                widgets::toggle(t.label(), held == tool, Action::Tool(tool))
            })
            .collect(),
    )
}

fn picker(label: &str, pick: Pick) -> Block {
    widgets::stepper(
        label,
        Action::Cheat(Cheat::Step(pick, -1)),
        Action::Cheat(Cheat::Step(pick, 1)),
    )
}

pub(crate) fn debug_page(
    world: &World,
    era: u64,
    state: &State,
    held: Tool,
    selected: Option<CitizenId>,
) -> Page {
    let mut blocks = vec![Block::Section("Events".into())];
    for (event, why) in DebugEvent::ALL.into_iter().zip(state.blocked(world, era)) {
        blocks.push(Block::Line(vec![match why {
            None => button(Cheat::Event(event), event.name()),
            Some(why) => Cell::text(format!("{}: {why}", event.name())).tone(Tone::Dim),
        }]));
    }

    blocks.push(Block::Section("Time".into()));
    blocks.push(match state.jump {
        Some(jump) => Block::Line(vec![
            Cell::text(jump.words()),
            button(Cheat::StopJump, "Stop"),
        ]),
        None => Block::Buttons(
            TIMES
                .iter()
                .map(|&(label, ticks)| button(Cheat::Jump(ticks), label))
                .collect(),
        ),
    });

    let species = crate::arena::ANIMALS[state.animal];
    blocks.push(Block::Section("People and animals".into()));
    blocks.push(tools(held, &[DebugTool::Citizen]));
    blocks.push(picker(&format!("Animal: {}", species.name()), Pick::Animal));
    blocks.push(Block::Line(vec![widgets::toggle(
        if state.tame { "Tame: Yes" } else { "Tame: No" },
        state.tame,
        Action::Cheat(Cheat::Tame),
    )]));
    blocks.push(tools(
        held,
        &[
            DebugTool::Animal(species, state.tame),
            DebugTool::Heal,
            DebugTool::Kill,
        ],
    ));

    let goods = GOODS[state.goods];
    let amount = AMOUNTS[state.amount];
    let item = items().nth(state.item).unwrap_or(ItemKind::ALL[0]);
    blocks.push(Block::Section("Goods and items".into()));
    blocks.push(picker(
        &format!("Material: {}", render::material_name(goods)),
        Pick::Goods,
    ));
    blocks.push(picker(&format!("Number: {amount}"), Pick::Amount));
    blocks.push(picker(&format!("Item: {}", item.name()), Pick::Item));
    blocks.push(tools(
        held,
        &[
            DebugTool::Goods(goods, amount),
            DebugTool::Items(item, goods, amount),
        ],
    ));

    blocks.push(Block::Section("Selected citizen".into()));
    match selected.and_then(|c| Some((c, world.citizens().get(c)?))) {
        None => blocks.push(Block::Note("No citizen selected".into(), Tone::Dim)),
        Some((_, citizen)) => {
            blocks.push(Block::Note(hud::citizen_name(world, citizen), Tone::Normal));
            blocks.push(picker(
                &format!("Skill: {}", LABORS[state.labor].1),
                Pick::Labor,
            ));
            blocks.push(picker(&format!("Level: {}", state.level), Pick::Level));
            blocks.push(Block::Line(vec![button(Cheat::SetSkill, "Set skill")]));
            for need in Need::ALL {
                blocks.push(Block::Line(vec![
                    Cell::text(need_name(need)),
                    button(Cheat::Need(need, true), "Meet"),
                    button(Cheat::Need(need, false), "Make critical"),
                ]));
            }
            blocks.push(Block::Line(vec![
                Cell::text("Mood"),
                button(Cheat::Stress(0), "Calm"),
                button(Cheat::Stress(sim::STRAINED_AT), "Strained"),
                button(Cheat::Stress(sim::FRAYED_AT), "Frayed"),
            ]));
        }
    }

    blocks.push(Block::Section("Fort".into()));
    blocks.push(Block::Line(vec![button(
        Cheat::FinishWork,
        "Finish digging and building",
    )]));
    blocks.push(Block::Line(vec![button(Cheat::Reveal, "Show whole map")]));
    blocks.push(tools(
        held,
        &[
            DebugTool::Water(true),
            DebugTool::Magma(true),
            DebugTool::Water(false),
        ],
    ));
    blocks.push(tools(
        held,
        &[DebugTool::Fire(true), DebugTool::Fire(false)],
    ));
    Page {
        blocks: widgets::frame("Debug", blocks),
    }
}
