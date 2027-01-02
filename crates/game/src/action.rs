//! Every click and key as an [`Action`], the panels they open, and the orders they make.

use super::*;

/// Side panels the player opens and closes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Panel {
    Citizens,
    Stock,
    World,
    /// Citizens by labors, each cell a priority.
    Work,
    /// Burrows, and which citizen is held to which.
    Burrows,
    /// Squads: members, loadout, schedule and orders.
    Squads,
    /// Roles: named work priorities, and bulk actions on a set of citizens.
    Roles,
    /// Missions: send a squad to a town, and the squads away.
    Missions,
    /// The colony's posts, their holders, and who to appoint.
    Posts,
    /// Crimes, who did them, and what to do with the culprit.
    Justice,
    /// The caravan at the depot: its goods, yours, and the offer.
    Trade,
    /// The world's history, by year, with names that open pages.
    History,
    /// The news log, its filters and which news pauses the game.
    News,
    /// How the camera feels: the zoom step and the trackpad speed.
    Settings,
    /// The storyteller: difficulty, pausing threats and the pacing log.
    Storyteller,
    /// The auto fort: a level a part, the pending list and what it did.
    AutoFort,
    /// What the colony has against what it needs.
    Needs,
    /// Housing rules, the moves they would make, and who is held out.
    Housing,
    /// Casters, their spells, and a Cast button for each.
    Spells,
    /// The stamp library: list, rename, delete and where the files are.
    Stamps,
    /// Who gets the bedroom or office a stamp just placed makes.
    Assign,
    /// The building materials in stock, to pick the one a tool builds with.
    Materials,
    /// Every stamp, to pick the one the stamp or fill tool places.
    StampPick,
    /// Every unit on the map, to find and follow.
    Units,
    /// Its tab shows only when the setting asks for it.
    Debug,
}

/// Units one press changes a standing order by.
pub(crate) const KEEP_STEP: u16 = 5;

pub(crate) fn lever_command(world: &World, lever: Pos, edit: LeverEdit) -> Option<Command> {
    let mech = world.mechanisms().get(&lever)?;
    let (_, links) = mech.source()?;
    match (edit, mech) {
        (LeverEdit::Pull, Mech::Lever(_)) => Some(Command::PullLever { lever }),
        (LeverEdit::Level(up), Mech::Sensor(s)) => Some(Command::SetSensor {
            at: lever,
            watch: s.watch,
            level: if up {
                s.level.saturating_add(1).min(7)
            } else {
                s.level.saturating_sub(1).max(1)
            },
        }),
        (LeverEdit::Unlink(target), _) => links.contains(&target).then_some(Command::LinkSignal {
            source: lever,
            target,
            on: false,
        }),
        _ => None,
    }
}

/// A piston page button: more or less reach, the next side, or the safety.
pub(crate) fn piston_command(world: &World, at: Pos, edit: PistonEdit) -> Option<Command> {
    let Some(Mech::Piston(p)) = world.mechanisms().get(&at) else {
        return None;
    };
    let (mut reach, mut facing, mut safety) = (p.reach, p.facing, p.safety);
    match edit {
        PistonEdit::LessReach => reach = reach.saturating_sub(1).max(1),
        PistonEdit::MoreReach => reach = (reach + 1).min(sim::PISTON_REACH),
        PistonEdit::Facing => facing = (facing + 1) % 4,
        PistonEdit::Safety => safety = !safety,
    }
    Some(Command::SetPiston {
        at,
        reach,
        facing,
        safety,
    })
}

/// The gate page button: shuts or opens the gate, locks or unlocks the
/// door.
pub(crate) fn gate_command(world: &World, at: Pos) -> Option<Command> {
    let shut = world.mechanisms().get(&at)?.gate()?.shut;
    Some(Command::SetGate { at, shut: !shut })
}

/// An engine page button: the ballista's next side, or the fire hold.
pub(crate) fn engine_command(world: &World, at: Pos, edit: EngineEdit) -> Option<Command> {
    let e = world.engines().get(&at)?;
    let man = |edit| Some(Command::ManEngine { at, edit });
    match edit {
        EngineEdit::Pick(_) => None,
        EngineEdit::Seat(seat, who) => man(sim::ManEdit::Seat { seat, who }),
        EngineEdit::Release(on) => man(sim::ManEdit::Release(on)),
        EngineEdit::Guards(on) => man(sim::ManEdit::Guards(on)),
        EngineEdit::Turn | EngineEdit::Hold => Some(Command::SetEngine {
            at,
            turn: edit == EngineEdit::Turn,
            hold_fire: (edit == EngineEdit::Hold) != e.hold_fire,
        }),
    }
}

/// A warehouse page row: the next filter (any goods after the last) or
/// the next priority (the lowest after the top).
pub(crate) fn warehouse_command(
    world: &World,
    id: sim::ZoneId,
    edit: WarehouseEdit,
) -> Option<Command> {
    let zone = world
        .zones()
        .get(id)
        .filter(|z| z.kind == ZoneKind::Warehouse)?;
    let at = zone.area.min();
    let (mut filter, mut priority) = (zone.filter, zone.priority);
    match edit {
        WarehouseEdit::Filter => {
            let next = filter.map_or(0, |f| {
                sim::WAREHOUSE_FILTERS
                    .iter()
                    .position(|&m| m == f)
                    .map_or(0, |i| i + 1)
            });
            filter = sim::WAREHOUSE_FILTERS.get(next).copied();
        }
        WarehouseEdit::Priority => priority = (priority + 1) % (sim::WAREHOUSE_TOP + 1),
    }
    Some(Command::SetWarehouse {
        at,
        filter,
        priority,
    })
}

/// A store page row: one box or barrel more for the store at `at`, or one
/// fewer.
pub(crate) fn store_command(
    world: &World,
    at: Pos,
    bin: sim::StoreBin,
    more: bool,
) -> Option<Command> {
    let wanted = world.store_wants(at, bin);
    let count = if more {
        wanted + 1
    } else {
        wanted.checked_sub(1)?
    };
    Some(Command::SetStoreBins { at, bin, count })
}

/// A farm page row: the crop the plot is set to (none is the default of
/// the light), or the plot's choice for all its field.
pub(crate) fn farm_command(world: &World, at: Pos, edit: FarmEdit) -> Option<Command> {
    let pick = world.farms().get(&at)?.pick;
    Some(match edit {
        FarmEdit::Crop(crop) => {
            if crop.is_some_and(|k| !world.crops_for(at).contains(&k)) {
                return None;
            }
            Command::SetPlotCrop {
                at,
                crop,
                field: false,
            }
        }
        FarmEdit::Field => Command::SetPlotCrop {
            at,
            crop: pick,
            field: true,
        },
    })
}

/// A click on a district row, for the burrow with this id.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum District {
    /// Next housing rule set of [`HOUSING`] for its citizens, then the
    /// colony's again.
    Housing(u32),
    SpareUp(u32),
    SpareDown(u32),
}

/// A HUD number the player can click and type into.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Field {
    Level,
    Zoom,
    /// The picked squad's name, typed.
    SquadName,
    /// The picked role's name, typed.
    RoleName,
    /// The picked burrow's (district's) name, typed.
    BurrowName,
    /// The citizen list's find text, typed.
    CitizenFilter,
    /// The help's find text, typed.
    HelpFilter,
    /// The Units panel's find text, typed.
    UnitFind,
    /// The Build tray's find text, typed.
    BuildFind,
    /// The name of the stamp the suggestion row saves, typed.
    StampName,
    /// The picked stamp's new name in the library, typed.
    StampRename,
}

/// A direction a held key moves the camera, or a step a key makes in levels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Way {
    Up,
    Down,
    Left,
    Right,
}

/// A fact in the top bar that opens the panel that says more.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Chip {
    Citizens,
    Food,
    Drink,
    Alerts,
}

impl Chip {
    pub(crate) const ALL: [Chip; 4] = [Chip::Citizens, Chip::Food, Chip::Drink, Chip::Alerts];

    pub(crate) fn panel(self) -> Panel {
        match self {
            Chip::Citizens => Panel::Citizens,
            Chip::Food | Chip::Drink => Panel::Stock,
            Chip::Alerts => Panel::News,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Action {
    /// Go into the selected citizen's eyes, or come back out.
    FirstPerson,
    /// The citizen played in first person lives on their own again, or not.
    PlayAuto,
    /// Opens the list of orders to give in first person.
    PlayOrders,
    /// First person only: the page of whoever is being lived as.
    PlayPage,
    /// Opens a hub on the tab it was last on; closes it when it is open.
    Hub(Hub),
    /// A top bar chip: opens its panel.
    Chip(Chip),
    /// Steps back one level: a drag, help, the side panel, a category's
    /// tools, the tool, then the selection (see 16).
    Back,
    /// A click in the history panel.
    History(legends::Act),
    /// A row that opens a person, place or realm in the history panel.
    OpenSubject(sim::Subject),
    /// Takes the book a visiting scholar offers.
    TakeBook(u8),
    ToggleCombatLog,
    /// Shows or hides the key list.
    ToggleHelp,
    /// Shows or hides the ground below open air, darker with depth.
    Toggle25d,
    /// Shows the map as blocks seen from a corner, cut at the viewed level.
    ToggleIso,
    /// Turns the corner view a quarter turn (left, right).
    TurnLeft,
    TurnRight,
    /// Shows the next map overlay, then none.
    CycleOverlay,
    /// Sends a new group of settlers to a lost colony.
    Reclaim,
    /// Centres the camera on a tile and shows its level.
    Goto(Pos),
    /// Accepts (true) or turns away (false) the migrants of a petition.
    Answer(sim::PartyId, bool),
    /// The same answer to every family that has asked to join.
    AnswerAll(bool),
    /// Give the First Star to the envoy, or refuse.
    RingAnswer(bool),
    /// The wealth meter in the top bar; a click opens the stock panel.
    WealthMeter,
    /// Turns pausing the game on one kind of news on or off.
    AlertPause(alerts::Kind),
    /// Shows or hides one kind of news in the log.
    AlertShown(alerts::Kind),
    /// Clears an alert from the stack on the right.
    ClearAlert(alerts::Mark),
    QuickSave,
    QuickLoad,
    /// Autosaves and goes back to the title screen.
    ToTitle,
    /// Opens or closes the menu: Save, Load, Settings, Help.
    Menu,
    /// Closes the citizen card.
    CloseCard,
    /// Shows or hides the workshops past the first few in the Build tray.
    MoreShops,
    /// Narrows the Build tray to one group of pieces; none shows all.
    BuildGroup(Option<BuildGroup>),
    /// Empties the Build tray's find text.
    ClearBuildFind,
    /// Shows or hides the debug details in the hover box and citizen card.
    ToggleDebug,
    /// A tool key: pressing it again moves to the tool's next kind.
    Tool(Tool),
    /// A tool button: always that exact tool.
    Pick(Tool),
    /// Opens a category's tools, or closes them.
    Category(Category),
    Panel(Panel),
    /// Selects a citizen and centres on them.
    SelectCitizen(CitizenId),
    /// Keeps the camera on the selected citizen as they move, or stops.
    ToggleFollow,
    PriorityDown,
    PriorityUp,
    /// Next priority number, wrapping from 7 back to 1.
    PriorityCycle,
    CycleSelect,
    ToggleBlueprint,
    /// The page that picks what the tool in hand builds of.
    OpenMaterials,
    /// Next count of levels up, or down, the stairwell tool reaches.
    WellUp,
    WellDown,
    ToggleBrush,
    Edit(Field),
    /// The stamp suggestion row and the stamp library.
    Stamp(suggest::Act),
    /// Pauses or resumes the game.
    TogglePause,
    /// Runs the game at speed 1, 2 or 3 (0, 1 or 2 here).
    Speed(usize),
    /// One wheel notch of zoom, from the buttons.
    ZoomIn,
    ZoomOut,
    /// One level up or down, from the buttons beside the level field.
    LevelUp,
    LevelDown,
    /// Held keys that pan the camera; the second set is a second key for each.
    Pan(Way),
    PanAlt(Way),
    /// A level step from a key; the second is a second key.
    LevelKey(Way),
    LevelKeyAlt(Way),
    /// One notch of zoom toward the pointer, from a key.
    ZoomKeyIn,
    ZoomKeyOut,
    /// Spawns a citizen under the pointer (debug).
    SpawnCitizen,
    /// Takes back the last marks or plans no work has started on.
    Undo,
    /// Opens the key list in the settings panel, or closes it.
    KeysPage,
    /// Waits for a key to put on the nth row of [`KEYS`].
    Rebind(usize),
    /// Puts every key back as it came.
    KeysReset,
    /// The Dwarf Fortress style preset.
    KeysDfish,
    /// Next zoom step in the settings panel.
    NextZoomStep,
    /// Next trackpad speed in the settings panel.
    NextTrackpad,
    /// Next UI size in the settings panel.
    NextUiScale,
    /// Shows one map overlay; the key cycles through them instead.
    SetOverlay(overlay::Overlay),
    /// Jumps to a level from the strip at the map edge.
    GoLevel(i32),
    /// Moves the name tags to the next of selected, all, off.
    NextNameTags,
    /// Shows or hides the plans on other levels over the viewed one.
    ToggleOtherPlans,
    /// Shows or hides blood on the ground.
    ToggleBlood,
    /// Clears the citizen list's find text.
    ClearFilter,
    /// Makes the selected citizen a doctor, or not.
    ToggleDoctor,
    /// The selected citizen puts on the First Star, or takes it off.
    WearRing,
    /// The citizen puts on a magic ring or amulet lying free.
    WearMagic(CitizenId, ItemId),
    /// The citizen takes a worn magic ring or amulet off.
    TakeOffMagic(CitizenId, ItemId),
    /// The citizen puts on plain jewellery lying free.
    WearJewel(CitizenId, ItemId),
    /// The citizen takes worn plain jewellery off.
    TakeOffJewel(CitizenId, ItemId),
    /// Next priority of one labor for one citizen: off, then 1 to 7.
    WorkCell(CitizenId, Labors),
    /// The same cell on a right click: the priority before.
    WorkCellLower(CitizenId, Labors),
    /// Makes a new burrow and picks it.
    NewBurrow,
    /// One click in the squads panel.
    Squad(squads::Edit),
    Roles(roles::Edit),
    /// One click in the missions panel.
    Mission(missions::Pick),
    /// Opens the Needs panel from an alert's Fix button.
    Fix(alerts::FixKind),
    /// Sorts citizen lists by arrival, or by who needs attention first.
    ToggleSort,
    /// Raises the alert, or lifts it.
    ToggleAlert,
    /// Next alert level: Off, Ready, Fight.
    CycleAlertLevel,
    /// Turns raising the alert on a seen raid on or off.
    ToggleAlertAuto,
    /// Picks the burrow civilians shelter in.
    PickShelter(u32),
    /// Picks the burrow the burrow tools paint.
    PickBurrow(u32),
    RemoveBurrow(u32),
    /// Next burrow for a citizen: none, then each in turn.
    CycleBurrow(CitizenId),
    /// One click on a district's housing or spare-bed row.
    District(District),
    /// Picks the post the panel appoints to.
    PickPost(Post),
    /// Opens the Posts page with this post picked.
    OpenPost(Post),
    /// Names a citizen to a post.
    Appoint(Post, CitizenId),
    /// Empties a post.
    Dismiss(Post),
    /// Picks the crime the justice panel shows.
    PickCrime(u32),
    /// Passes judgement on a crime's culprit.
    Sentence(u32, sim::Verdict),
    /// Turns the automatic judge on or off.
    ToggleAutoJudge,
    /// Sets the jail days of one rung of the judge's ladder.
    JailDays(u8, u8),
    /// Adds or takes back a lot of goods in the trade offer.
    TradeLot(sim::TradeSide, sim::MaterialId, bool),
    /// Takes everything off the trade table.
    TradeClear,
    /// Swaps the goods in the offer.
    TradeAccept,
    /// Refuses the noble's demand, taking what failing costs.
    RefuseDemand,
    /// Refuses what the holder of a post asks for.
    RefusePostDemand(sim::Post),
    /// Lets nobles ban exports, or stops them.
    ToggleBans,
    /// Lets the librarian ask for copies and translations, or stops them.
    ToggleLibraryOrders,
    /// Lets people write books of their own wish, or stops them.
    ToggleOwnBooks,
    /// Sets an auto fort part to a level.
    AutoLevel(sim::AutoPart, u8),
    AutoPreset(sim::Preset),
    AutoFavour(sim::RoomFor, sim::Favour),
    /// Lets the next box dragged on the map limit where a part may act.
    AutoSetArea(sim::AutoPart),
    AutoClearArea(sim::AutoPart),
    AutoAccept(u32),
    AutoReject(u32),
    AutoAcceptAll,
    AutoUndo(u32),
    /// One click in the Housing panel.
    Housing(homes::Click),
    /// One click in the Spells panel.
    Spells(spells::Click),
    /// A click in the Units panel, or an alert about a unit.
    Units(units::Click),
    /// Next storyteller difficulty.
    CycleDifficulty,
    /// Holds raids, sneaks and arrivals back, or lets them come.
    TogglePauseThreats,
    NextStamp,
    RotateStamp,
    MirrorStamp,
    /// One more or one fewer copy in the fill, or as many as fit.
    FillMore,
    FillFewer,
    FillMost,
    /// Places the filled copies, or drops them.
    FillAccept,
    FillCancel,
    /// Sends the fix being previewed, or drops it.
    FixAccept,
    FixCancel,
    /// Previews a phase of the fort plan, or says why it cannot go down.
    FortPhase(u8),
    /// Forgets the placed fort plan, so the auto fort lays rooms out again.
    FortReset,
    /// Next of [`HOUSING`].
    CycleHousing,
    /// Locks the bedroom under the pointer to the selected citizen, or
    /// frees it when nobody is selected.
    AssignRoom,
    /// One more or one fewer order at the workshop under the pointer.
    MoreOrders,
    FewerOrders,
    /// Adds the selected citizen to the profile of the workshop under the
    /// pointer, or takes them off.
    ToggleAllowed,
    /// Raises or lowers the standing order of the workshop under the
    /// pointer by [`KEEP_STEP`] units.
    MoreKept,
    FewerKept,
    /// Over a workshop, picks it for linking. Over a stockpile, links
    /// that stockpile to the picked workshop, or unlinks it.
    Link(Link),
    /// A button on a workshop's page: changes that workshop.
    Shop(Pos, ShopEdit),
    /// The button that arms linking: the next stockpile clicked on the
    /// map is linked to the workshop, or unlinked from it.
    PickLink(Pos, Link),
    /// A button on a lever's, plate's or sensor's page: pulls the lever, arms
    /// linking it to the next bridge, trap or piston clicked (a sensor also
    /// takes a tile to watch), changes a water sensor's level, or cuts one
    /// link.
    Lever(Pos, LeverEdit),
    /// A button on a piston wall's page: changes that piston.
    Piston(Pos, PistonEdit),
    /// The button on a floodgate, grate, door or hatch page: shuts or
    /// opens it, locks or unlocks it.
    Gate(Pos),
    /// The reset button on a spike trap's page: a citizen rearms it, or it
    /// resets on its own.
    TrapReset(Pos),
    /// A button on a cage trap's page: lets out its catch, a beast tame
    /// when the flag is set.
    OpenCage(Pos, bool),
    /// A button on a siege engine's page: turns a ballista, holds fire or
    /// changes who mans it.
    Engine(Pos, EngineEdit),
    /// A row on a warehouse's page: the next filter or the next priority.
    Warehouse(sim::ZoneId, WarehouseEdit),
    /// A row on a store's page: one box or barrel more or fewer there.
    Store(Pos, sim::StoreBin, bool),
    /// A row on a farm plot's page: the next crop for the plot, or the
    /// plot's crop for its whole field.
    Farm(Pos, FarmEdit),
    /// A row on a bedroom's page: gives that room to the citizen, or
    /// frees it.
    GiveRoom(sim::ZoneId, Option<CitizenId>),
    /// A row on a guildhall's page: gives the hall to the guild of that
    /// labor slot, or to none.
    GiveHall(sim::ZoneId, Option<u8>),
    /// A button on a room's page: orders the furniture waiting in it at
    /// idle workshops.
    MakeFurniture(sim::ZoneId),
    /// Who owns the room of the stamp waiting to be placed; none leaves it to Housing.
    StampOwner(Option<CitizenId>),
    /// A row on a library page, or the book lying on a clicked tile: opens
    /// the book to read.
    OpenBook(sim::BookId),
    /// Opens a faction's or a town's page in the world panel.
    Page(hud::WorldPage),
    /// Next treaty to offer on a town's page.
    CycleOffer,
    /// Next adult citizen to send as envoy.
    CycleEnvoy,
    /// Sends the picked citizen to the town on the open page.
    SendEnvoy,
    /// Declares a realm Hostile.
    Declare(sim::FactionId),
    /// Makes peace with a hostile realm.
    MakePeace(sim::FactionId),
    /// Answers the terms a realm at war offers.
    Terms(sim::FactionId, sim::TermsReply),
    /// A tab of the citizen inspector.
    CardTab(crate::ui::inspector::CardTab),
    /// A tab of a workshop's inspector page.
    ShopTab(crate::ui::inspector::ShopTab),
    /// Sets the storyteller difficulty.
    SetDifficulty(sim::Difficulty),
    /// Picks how far sieges dig; none follows the difficulty.
    SetSiegeDig(Option<sim::SiegeDig>),
    /// Picks the material the current tool builds with; none is any.
    SetMaterial(Option<sim::MaterialId>),
    /// Leaves one part of a piece of two at any.
    PartAny(u8),
    /// Picks the treaty to offer on a town's page.
    PickOffer(sim::TreatyKind),
    /// Picks the citizen to send as envoy.
    PickEnvoy(CitizenId),
    /// Opens or closes the news filter drawer.
    ToggleNewsFilters,
    /// Previous zoom step in the settings panel.
    PrevZoomStep,
    /// Previous trackpad speed in the settings panel.
    PrevTrackpad,
    /// Previous UI size in the settings panel.
    PrevUiScale,
    /// Clears the help's find text.
    ClearHelpFilter,
    /// A button of the Debug panel.
    Cheat(crate::panels::Cheat),
    /// Shows or hides the Debug panel's tab.
    ToggleDebugPanel,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PistonEdit {
    LessReach,
    MoreReach,
    Facing,
    Safety,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum WarehouseEdit {
    Filter,
    Priority,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum FarmEdit {
    Crop(Option<sim::CropKind>),
    Field,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum EngineEdit {
    Turn,
    Hold,
    /// Opens the list of citizens for a seat, or closes it.
    Pick(u8),
    Seat(u8, Option<CitizenId>),
    Release(bool),
    Guards(bool),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LeverEdit {
    Pull,
    Arm,
    Unlink(Pos),
    /// A water sensor's level, up or down.
    Level(bool),
}

/// One change to a workshop, from a key or from its page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ShopEdit {
    /// One more or one fewer of the bench's last queued recipe, or of the
    /// recipe it works, put on the queue.
    MoreOrders,
    FewerOrders,
    /// Raises or lowers the keep line of that recipe by [`KEEP_STEP`].
    MoreKept,
    FewerKept,
    /// Puts one of the recipe at this index at the back of the queue.
    QueueAdd(u8),
    /// Raises or lowers the count of the queue line at this index; a line
    /// lowered to none is taken off.
    QueueMore(usize),
    QueueFewer(usize),
    /// Moves the queue line at this index one place earlier or later.
    QueueUp(usize),
    QueueDown(usize),
    /// Takes the queue line at this index off.
    QueueRemove(usize),
    /// Raises or lowers the keep line of the recipe at this index of the
    /// bench's recipes by [`KEEP_STEP`], to none at the lowest.
    KeepMore(u8),
    KeepFewer(u8),
    /// Shows or hides the crafter list; the page keeps it.
    ChooseWorkers,
    /// The metal the next forge order names, none for any.
    Metal(u8, Option<sim::MaterialId>),
    /// Shows or hides the kinds the recipe at this index can be made of;
    /// the page keeps it.
    KindList(u8),
    /// The kind its next order names, none for any.
    Kind(u8, Option<sim::MaterialId>),
    /// [`ShopEdit::QueueAdd`] naming a kind.
    QueueAddOf(u8, sim::MaterialId),
    /// The recipe row's Keep: raises the keep line and names its kind, 0
    /// for any.
    KeepOf(u8, sim::MaterialId),
    /// Lets the citizen work there, or takes them off.
    Allow(CitizenId),
    /// Lets the workshop take an ingredient, or stops it.
    Ingredient(sim::MaterialId),
    /// Raises (true) or lowers the lowest crafting skill that works there.
    LeastSkill(bool),
    /// Raises (true) or lowers the highest crafting skill that works there.
    MostSkill(bool),
    /// Holds input to the burrow the bench stands in, or lifts that.
    BurrowInput,
    /// Queues a book of the kind in the medium.
    Write(sim::WriteKind, sim::Medium),
    /// Ends the queued books.
    ClearWrites,
    /// Picks the next medium for new books; the page keeps it.
    NextMedium,
}

/// A skill level one up or down, kept from 0 to the top.
pub(crate) fn step_level(level: u8, up: bool) -> u8 {
    if up {
        (level + 1).min(sim::MAX_LEVEL)
    } else {
        level.saturating_sub(1)
    }
}

/// Sets a queue line's count, taking the line off at none.
fn step_line(at: Pos, index: usize, count: u16) -> Command {
    if count == 0 {
        Command::QueueRemove { at, index }
    } else {
        Command::QueueSetCount { at, index, count }
    }
}

/// The order that makes `edit` to the workshop at `at`, if it can.
pub(crate) fn shop_command(world: &World, at: Pos, edit: ShopEdit) -> Option<Command> {
    let at = world.workshop_at(at)?;
    let shop = world.workshops().get(&at)?;
    Some(match edit {
        ShopEdit::MoreOrders => match shop.queue.len().checked_sub(1) {
            Some(index) => Command::QueueSetCount {
                at,
                index,
                count: shop.queue[index].count.saturating_add(1),
            },
            None => Command::QueueAdd {
                at,
                recipe: shop.recipe,
                count: 1,
            },
        },
        ShopEdit::FewerOrders => {
            let index = shop.queue.len().checked_sub(1)?;
            step_line(at, index, shop.queue[index].count.saturating_sub(1))
        }
        ShopEdit::MoreKept => Command::KeepSet {
            at,
            recipe: shop.recipe,
            keep: shop.keep_of(shop.recipe).saturating_add(KEEP_STEP),
        },
        ShopEdit::FewerKept => Command::KeepSet {
            at,
            recipe: shop.recipe,
            keep: shop.keep_of(shop.recipe).saturating_sub(KEEP_STEP),
        },
        ShopEdit::QueueAdd(recipe) => {
            if usize::from(recipe) >= shop.kind.recipes().len() {
                return None;
            }
            Command::QueueAdd {
                at,
                recipe,
                count: 1,
            }
        }
        ShopEdit::QueueAddOf(recipe, stuff) => {
            if usize::from(recipe) >= shop.kind.recipes().len() {
                return None;
            }
            Command::QueueAddOf {
                at,
                recipe,
                count: 1,
                stuff,
            }
        }
        ShopEdit::KeepOf(recipe, stuff) => {
            if usize::from(recipe) >= shop.kind.recipes().len() {
                return None;
            }
            Command::KeepSetOf {
                at,
                recipe,
                keep: shop.keep_of(recipe).saturating_add(KEEP_STEP),
                stuff,
            }
        }
        ShopEdit::QueueMore(index) => Command::QueueSetCount {
            at,
            index,
            count: shop.queue.get(index)?.count.saturating_add(1),
        },
        ShopEdit::QueueFewer(index) => {
            step_line(at, index, shop.queue.get(index)?.count.saturating_sub(1))
        }
        ShopEdit::QueueUp(index) => {
            shop.queue.get(index)?;
            Command::QueueMove {
                at,
                index,
                to: index.checked_sub(1)?,
            }
        }
        ShopEdit::QueueDown(index) => {
            shop.queue.get(index + 1)?;
            Command::QueueMove {
                at,
                index,
                to: index + 1,
            }
        }
        ShopEdit::QueueRemove(index) => {
            shop.queue.get(index)?;
            Command::QueueRemove { at, index }
        }
        ShopEdit::KeepMore(recipe) => {
            if usize::from(recipe) >= shop.kind.recipes().len() {
                return None;
            }
            Command::KeepSet {
                at,
                recipe,
                keep: shop.keep_of(recipe).saturating_add(KEEP_STEP),
            }
        }
        ShopEdit::KeepFewer(recipe) => Command::KeepSet {
            at,
            recipe,
            keep: shop.keep_of(recipe).saturating_sub(KEEP_STEP),
        },
        ShopEdit::Ingredient(material) => Command::SetIngredient {
            at,
            material,
            allowed: shop.refused.contains(&material),
        },
        ShopEdit::Allow(citizen) => Command::SetAllowed {
            at,
            citizen,
            allowed: !shop.allowed.contains(&citizen),
        },
        ShopEdit::LeastSkill(up) => Command::SetSkillRange {
            at,
            min: step_level(shop.min_skill, up),
            max: shop.max_skill,
        },
        ShopEdit::MostSkill(up) => Command::SetSkillRange {
            at,
            min: shop.min_skill,
            max: step_level(shop.max_skill, up),
        },
        ShopEdit::BurrowInput => Command::SetBurrowInput {
            at,
            on: !shop.burrow_input,
        },
        ShopEdit::Write(kind, medium) => Command::WriteBook { at, kind, medium },
        ShopEdit::ClearWrites => Command::ClearWrites { at },
        ShopEdit::NextMedium
        | ShopEdit::ChooseWorkers
        | ShopEdit::Metal(..)
        | ShopEdit::KindList(_)
        | ShopEdit::Kind(..) => return None,
    })
}

/// Links the stockpile tile to the workshop at `at`, or unlinks it.
pub(crate) fn link_command(world: &World, at: Pos, tile: Pos, link: Link) -> Option<Command> {
    if world.workshop_at(tile).is_some() || !world.stockpile().contains(&tile) {
        return None;
    }
    let at = world.workshop_at(at)?;
    let shop = world.workshops().get(&at)?;
    Some(Command::LinkStockpile {
        at,
        tile,
        link,
        on: !shop.links(link).contains(&tile),
    })
}

/// Housing policies the client offers, each a labor first and then
/// seniority, or seniority alone.
pub(crate) const HOUSING: [(Option<Labors>, &str); 4] = [
    (None, "Earliest arrivals"),
    (Some(Labors::MINING), "Miners first"),
    (Some(Labors::HAULING), "Haulers first"),
    (Some(Labors::BUILDING), "Builders first"),
];

pub(crate) fn housing(labor: Option<Labors>) -> Housing {
    Housing {
        rules: labor
            .map(HousingRule::Labor)
            .into_iter()
            .chain([HousingRule::Seniority])
            .collect(),
    }
}

/// The preset the rules are, or one past the last for rules of the
/// player's own.
pub(crate) fn housing_index(h: &Housing) -> usize {
    HOUSING
        .iter()
        .position(|&(labor, _)| housing(labor) == *h)
        .unwrap_or(HOUSING.len())
}

pub(crate) fn housing_name(h: &Housing) -> &'static str {
    HOUSING.get(housing_index(h)).map_or("Custom", |p| p.1)
}

pub(crate) const LABORS: [(Labors, &str); 11] = [
    (Labors::MINING, "Mining"),
    (Labors::HAULING, "Hauling"),
    (Labors::BUILDING, "Building"),
    (Labors::CRAFTING, "Crafting"),
    (Labors::WOODCUTTING, "Woodcutting"),
    (Labors::HUNTING, "Hunting"),
    (Labors::FARMING, "Farming"),
    (Labors::TAMING, "Taming"),
    (Labors::WRITING, "Writing"),
    (Labors::SMITHING, "Smithing"),
    (Labors::MEDICINE, "Medicine"),
];

pub(crate) fn select_name(select: Select) -> &'static str {
    match select {
        Select::All => "All tiles",
        Select::Ore => "Ore only",
        Select::Vein => "Follow vein",
    }
}

pub(crate) fn next_select(select: Select) -> Select {
    match select {
        Select::All => Select::Ore,
        Select::Ore => Select::Vein,
        Select::Vein => Select::All,
    }
}

pub(crate) fn dig_name(kind: DigKind) -> &'static str {
    match kind {
        DigKind::Floor => "Mine",
        DigKind::Stair => "Stairs",
        DigKind::Channel => "Channel",
        DigKind::Ramp => "Ramp",
        DigKind::Remove => "Remove stairs/ramp",
        DigKind::Deconstruct => "Deconstruct",
    }
}

/// Carries out an action from a key or a button. Saving and loading touch
/// the disk, so they are handled here rather than in the view.
pub(crate) fn dispatch(view: &mut View, sim: &mut Sim, action: Action) {
    if action == Action::Back {
        if !view.back() {
            view.menu = true;
        }
        return;
    }
    if action != Action::Menu {
        view.menu = false;
    }
    if action == Action::FirstPerson {
        view.first_person = match view.first_person {
            Some(_) => None,
            None => view.selected,
        };
        return;
    }
    if let Action::GoLevel(z) = action {
        view.z = z.clamp(0, sim.world.map().size().2 - 1);
        return;
    }
    if let Action::LevelUp | Action::LevelDown = action {
        let step = if action == Action::LevelUp { 1 } else { -1 };
        view.step_level(step, sim.world.map().size().2);
        return;
    }
    if let Action::OpenSubject(who) = action {
        view.site_page = None;
        view.world_page = None;
        view.panel = Some(Panel::History);
        let go = legends::Act::Go(legends::Page::Of(who));
        view.legends
            .apply(go, &legends::names_of_world(&sim.world), true);
        return;
    }
    if let Action::History(act) = action {
        match act {
            legends::Act::Close => {
                view.legends.clear_search();
                view.panel = None;
            }
            _ => view
                .legends
                .apply(act, &legends::names_of_world(&sim.world), true),
        }
        return;
    }
    if let Action::AlertPause(kind) | Action::AlertShown(kind) = action {
        sim.change_alert_settings(|s| match action {
            Action::AlertPause(_) => s.toggle_pause(kind),
            _ => s.toggle_shown(kind),
        });
        return;
    }
    if let Action::ClearAlert(mark) = action {
        sim.watch.clear(mark);
        return;
    }
    if let Action::Roles(edit) = action
        && edit.is_view()
    {
        view.roles.apply(&sim.world, edit);
        return;
    }
    if let Action::PickEnvoy(citizen) = action {
        view.envoy = Some(citizen);
        return;
    }
    if action == Action::CycleEnvoy {
        let adults = View::adults(&sim.world);
        let at = view
            .picked_envoy(&sim.world)
            .and_then(|c| adults.iter().position(|&a| a == c));
        view.envoy = at.and_then(|i| adults.get((i + 1) % adults.len()).copied());
        return;
    }
    match action {
        Action::TogglePause => {
            sim.paused = !sim.paused;
            return;
        }
        Action::FillAccept => {
            let commands = view.fill.commands(
                view.priority,
                view.blueprint,
                view.material_for(Tool::Stamp),
            );
            view.fill.clear();
            view.place_stamps(&mut sim.world, commands);
            return;
        }
        Action::StampOwner(owner) => {
            view.assign_stamp(&mut sim.world, owner);
            return;
        }
        Action::FixAccept => {
            if let Some(fix) = view.fix.take() {
                for command in fix.commands {
                    sim.world.submit(command);
                }
            }
            return;
        }
        Action::FortPhase(phase) => {
            crate::fort::click(sim, view, phase);
            return;
        }
        Action::FortReset => {
            sim.world.submit(Command::ResetFortPlan);
            view.fix = None;
            return;
        }
        Action::Fix(kind) => {
            view.act(action);
            planner::start_fix(&sim.world, view, kind);
            return;
        }
        Action::Speed(i) => {
            sim.speed = i.min(SPEEDS.len() - 1);
            sim.paused = false;
            return;
        }
        Action::Undo => {
            view.status = view.undo.undo(&mut sim.world, sim.era);
            return;
        }
        Action::Stamp(act) => {
            view.stamp_act(&sim.world, act);
            return;
        }
        Action::Units(click) => {
            units::apply(view, &sim.world, click);
            return;
        }
        _ => {}
    }
    if let Action::SelectCitizen(id) = action
        && let Some(c) = sim.world.citizens().get(id)
    {
        view.act(Action::Goto(c.pos));
    }
    if !matches!(action, Action::QuickSave | Action::QuickLoad) {
        match view.world_command(action, &sim.world) {
            Some(command) => {
                if let Action::Engine(..) = action {
                    view.engine_pick = None;
                }
                sim.world.submit(command);
                // A jump is both an order and a clock to run.
                if let Action::Cheat(_) = action {
                    view.act(action);
                }
            }
            None => {
                view.act(action);
                if let Action::Link(link) = action {
                    view.pick_workshop(&sim.world, link);
                }
            }
        }
        return;
    }
    let Some(dir) = sim.dir.clone() else {
        view.status = Some("No folder to keep saves in".into());
        return;
    };
    let quick = saves::named(&sim.colony, saves::QUICK);
    view.status = Some(if action == Action::QuickSave {
        sim.save(&dir, &quick)
    } else {
        sim.load(&dir, &quick, view)
    });
}
