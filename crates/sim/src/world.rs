mod alert;
mod animals;
mod arms;
mod artifacts;
mod autodefence;
mod autodirector;
mod autofort;
mod autoplan;
mod autoplan_housing;
mod autoplan_life;
mod autoplan_ops;
mod background;
mod bag;
mod beastform;
mod belongings;
mod belts;
mod bench;
mod blood;
mod blows;
mod body;
mod bonds;
mod bones;
mod book_worth;
mod books;
mod build;
mod burrow;
mod carts;
mod charms;
mod climb;
mod clothes;
mod coins;
mod colony;
mod compost;
mod court;
mod craft;
mod curses;
mod debug;
mod digorder;
mod diplomacy;
mod director;
pub use debug::{DebugAction, DebugEvent};
pub use stores::{BOXED_GOODS, BOXED_ITEMS, StoreBin, Stored, tile_holds};
mod election;
mod engines;
mod engrave;
mod faith;
mod farm;
mod feuds;
mod fight;
mod fire;
mod flatten;
mod floor;
mod fluid;
mod fortrun;
mod gate;
#[cfg(test)]
mod gate_m8;
#[cfg(test)]
mod gate_m9;
mod gather;
mod gore;
mod guilds;
mod handwork;
mod haul;
mod heat;
mod housing;
mod hunt;
mod husbandry;
mod items;
mod jewels;
mod justice;
mod keepers;
pub mod layout;
mod leycharge;
mod librarian;
mod library;
mod loss;
mod manning;
mod mechanism;
mod mills;
mod missions;
mod monster;
mod mood;
mod mourning;
mod needs;
mod needs_report;
mod nobles;
#[cfg(test)]
mod old_curve;
mod orchard;
mod overlay;
mod perch;
mod petitions;
mod pits;
mod plants;
mod play;
mod plumb;
mod posts;
mod power;
mod prowl;
mod pump;
mod raid;
mod ring;
mod ring_world;
mod roles;
mod rooms;
mod rulers;
mod seats;
mod siege;
mod smooth;
mod snow;
mod spells;
mod squads;
mod stamp_plan;
pub use stamp_plan::{FLOOD_WARNING, NEAR_MAGMA, StampPlan, StepCounts};
mod stamps;
mod statues;
mod stores;
#[cfg(test)]
mod stores_tests;
mod tavern;
#[cfg(test)]
mod testkit;
mod threats;
mod tombs;
mod tools;
mod trade;
mod traps;
mod travel;
mod treaties;
mod trees;
mod treewait;
mod visitors;
mod war;
mod water;
mod wealth;
mod weather;
mod wells;
mod wishes;
#[cfg(test)]
mod woods;
mod word;
mod writing;

pub use artifacts::{LEGEND_START, Relics, Strange, lore_magic};
pub use beastform::{Form, Source, Stuff, StuffDef, form_of, stuff_of};
pub use blood::{BLOOD_CAP, BloodKind, BloodLook, BloodMark, MOST_BLOOD, POOL_AT, SPLASH_AT};
pub use blows::{BOW_RANGE, DOWN_AT, LOG_CAP, QUIVER, points_on_beast};
pub use coins::{Mint, SEAT_COIN_PERCENT, TOWN_COIN_PERCENT};
pub use fight::{HEALTH, HURT_AT, SIGHT, STRIKE_TICKS};
pub use missions::{CONQUER_DAYS, Kit, Mission};
pub use monster::{Monster, MonsterAttack, MonsterBreed};
pub use petitions::{PETITION_DAYS, Petition, Reason, TURN_AWAY_STANDING};
pub use raid::{
    Band, Loot, RAID_ANGER, RAID_CHANCE, RAID_GRACE, RAID_LOAD, RAID_MAX, RAID_MIN_ADULTS,
    RAID_SHARE, RAID_STANDING, RAID_STAY, RAID_WARNING_DAYS, RAID_WEALTH, Raider, RaiderId,
};
pub use siege::{SIEGE_MAX, SIEGE_MIN, SIEGE_MIN_ADULTS, Siege, Way, compass};
pub use threats::{Captive, Sneak};
pub use trade::{
    CARAVAN_STAY_DAYS, MOST_EDGE, TRADE_GOODWILL, TRADE_LOT, TradeSide, Visit, biome_goods,
    goods_value,
};
pub use traps::{PRISON_DAYS, Prisoner, STONE_DAMAGE, WEAPON_HITS, WEAPON_USES};
pub use travel::{MIGRANT_GOODWILL, MIGRANT_MAX, MIGRANT_STANDING};
pub use treaties::{CARAVAN_GOODWILL, CARAVAN_LOAD, ENVOY_GOODWILL, EnvoyOrder};
pub use visitors::{BookOffer, JOIN_ONE_IN, Stay, VISIT_DAYS};
pub use wealth::{COIN_PERCENT, CUT_PERCENT, WAVE_WEALTH, WealthSource, unit_value};

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

pub use alert::{Alert, AlertLevel};
pub use animals::{
    AGGRO_RANGE, Animal, AnimalId, AnimalOrder, BREED_PERIOD, FLEE_STEPS, Giant, HERD_CAP, Habits,
    MIGRATE_PERIOD, PASTURE_RANGE, Species, THINK_PERIOD, Temper, WILD_CAP,
};
pub use arms::{ArmsCategory, Blow, Effect, Gear, Slot, gear_word, loadout_for_wealth};
pub use autodirector::{Favour, Phase};
pub use autofort::{
    Advice, AutoFort, AutoPart, Caps, Done, FixGoal, LOG_CAP as AUTO_LOG_CAP,
    PENDING_MAX as AUTO_PENDING_MAX, Pending, Preset,
};
pub use autoplan::RoomFor;
pub use bag::{BAG_SLOTS, Bag, Load};
pub use belts::{BELT_SIDES, BeltInfo, BeltLoad, WAREHOUSE_FILTERS, WAREHOUSE_TOP};
pub use bench::Lack;
pub use body::{BLEED_PERIOD, Body, BodyPart, Care, Injury, MAX_SEVERITY, TREAT_TICKS, Wound};
pub use bonds::{Bond, Bonds, FRIEND_AT, MAX_BONDS, RIVAL_AT};
pub use books::Wetness;
pub use build::{
    BUILD_MATERIALS, BUILD_TICKS, BUILD_TRIPS_PER_PASS, Build, Fetch, ItemFetch, Part, Picks,
    Piece, Site,
};
pub use burrow::{
    Burrow, BurrowId, DistrictBeds, NAME_MAX as DISTRICT_NAME_MAX, SPARE_MAX as DISTRICT_SPARE_MAX,
};
pub use carts::{CART_CAPACITY, Cart, CartInfo, LIFT_TICKS};
pub use climb::Climb;
use climb::lift_of;
pub use clothes::{PutAway, Sets};
pub use compost::{
    Bin, COMPOST_TICKS, COMPOST_TRIPS_PER_PASS, Compost, CompostKind, FERTILIZED_TICKS,
    SPREAD_TICKS, Scraps,
};
pub use court::CourtNeed;
pub use craft::{
    BenchStock, CRAFT_TRIPS_PER_PASS, Craft, KeepLine, Link, Product, QueueLine, Recipe, Stock,
    Wait, Workshop, WorkshopKind, takes_kinds,
};
pub use curses::{
    CORRUPTED_AT, CURSE_PERIOD, CURSED_ONE_IN, Curse, CurseKind, LIFT_CASTS, MANY_CASTERS,
    MAX_CORRUPTION, Pressure, WARD_EASE, WARD_REACH, WASTING_AT, curse_of,
};
pub use diplomacy::{
    HOSTILE_STANDING, PEACE_STANDING, REQUEST_DAYS, REQUEST_MET_STANDING, REQUEST_MISSED_STANDING,
};
pub use director::{Difficulty, LOG_CAP as DIRECTOR_LOG_CAP, SiegeDig};
pub use engines::{
    BALLISTA_AMMO, BALLISTA_RANGE, CATAPULT_MAX, CATAPULT_MIN, Crew, CrewRole, Engine, EngineKind,
    RELOAD_TICKS, SCATTER,
};
pub use engrave::{Engrave, Engraving};
pub use faith::{FORSAKEN_AFTER, Faith, PRAY_EVERY, PRAY_TICKS, Pray};
pub use farm::{
    Crop, CropKind, FARM_TRIPS_PER_PASS, Farm, HARVEST_TICKS, PLANT_TICKS, Plot, SEASON_TICKS,
    Season,
};
pub use fortrun::{
    FortFit, FortRun, Hold as FortHold, TIMEOUT as FORT_TIMEOUT, TREE_HOLDS as FORT_TREE_HOLDS,
};
pub use gore::{CLEAN_TICKS, Clean};
pub use guilds::{
    DISSOLVE_BELOW, FORM_MEMBERS, GUILD_DAYS, Guild, HALL_FAILED_MOOD, HALL_LEVELS, HALL_MET_MOOD,
    SKILLED_LEVEL,
};
pub use haul::{
    CARRY, GATHER, GATHER_REACH, HAUL_TRIPS_PER_PASS, Haul, Pile, STOCKPILE_CAPACITY, TIDY_REACH,
    TIDY_TRIPS_PER_PASS,
};
pub use housing::{Housing, HousingMove, HousingRule, MoveWhy};
pub use hunt::{
    AIM_TICKS, FRESH_PASSES, GIANT_TAMER_LEVEL, HUNT_TRIPS_PER_PASS, Hunt, PERISHABLE, ROT_PERIOD,
    ROT_SHARE, SHOT_RANGE, TAME_TICKS,
};
pub use husbandry::{HUNGRY_AT, PRODUCE_PERIOD, STARVE_AT, TEND_TICKS};
pub use items::{CARRY_TRIPS_PER_PASS, Carry, ITEMS_PER_TILE, Item, ItemId, ItemKind, Quality};
pub use justice::{Crime, CrimeKind, Fate, JAIL_CHOICES, Jail, Verdict};
pub use leycharge::{
    CAST_CHARGE, Charge, FOCUS_CHARGE, LEY_PERIOD, MAX_STRAIN, SAFE_STRAIN, Strain, TAINT_STRAIN,
    injury_percent, limit_blocks,
};
pub use librarian::LibraryWaits;
pub use library::{LIBRARY_CAP, READ_EVERY, READ_TICKS, Reading};
pub use manning::{ManEdit, Posting, SHIFT_TICKS, engine_posts};
pub use mechanism::{
    Arm, BRIDGE_RETRY, Bridge, Held, Lever, Mech, MechKind, PISTON_REACH, Piston, Plate,
    SENSOR_FULL, SENSOR_LEVEL, SENSOR_RANGE, Sensor, TRAP_DAMAGE, TRAP_RESET, TRAP_SPENT, Trap,
};
pub use mood::{
    FINE_PLACE_MOOD, FINE_ROOM, FRAYED_AT, Feelings, GLAD_EVERY_DAYS, GRAND_PLACE_MOOD, Mood,
    STRAINED_AT, STRESS_MAX, Thought, ThoughtKind,
};
pub use needs::{Errand, NEEDS, Need, NeedDef, Needs, REST_PER_TICK, Stage};
pub use needs_report::{
    BedsRow, DayCount, HISTORY_DAYS, MachinesRow, NeedsLog, NeedsReport, SeatsRow, StockRow,
    StoreRow, StoreTier, Trend, WaterRow, WorkshopRow,
};
pub use nobles::{
    Ask, DEMAND_DAYS, DEMAND_FAILED_STANDING, DEMAND_MET_STANDING, Demand, MOST_DEMANDS, Place,
    PostDemand, Rank, RankStage, STAGES,
};
pub use perch::{CLIMB_TICKS, FLEE_TREE_STEPS, Perch, TREE_LEVELS, TREE_TOP};
pub use pits::PIT_HOLDS;
pub use plants::{
    BERRIES_PER_PICK, FRUIT_PER_TREE, Forage, PICK_TICKS, PICK_TRIPS_PER_PASS, Plant, PlantKind,
    REGROW_DAYS,
};
pub use play::Deed;
pub use plumb::Gate;
pub use posts::{MOST_PULL, Post, UNMANAGED_ORDERS, blurred};
pub use power::{
    MOTOR_UNITS, POWER_PERIOD, PowerInfo, PowerRole, SLOWEST_PERCENT, TILES_PER_LOSS,
    TREADMILL_REACH, TREADMILL_UNITS, WATER_WHEEL_UNITS, WHEEL_DEPTH,
};
pub use pump::{
    CISTERN_CAPACITY, CRANK_PERCENT, PUMP_LIFT, PUMP_UNITS, PumpInfo, SCREW_LIFT, SCREW_PUMP_UNITS,
};
pub use ring::{FirstStar, RingMark, RingWish, WornStage};
pub use ring_world::{GIVE_STANDING, REFUSE_STANDING, RING_DEMAND_DAYS, RingDemand, RingWord};
pub use roles::{MAX_ROLES, Role, RoleId};
pub use rooms::{BED_REST_PER_TICK, Furniture, WAREHOUSE_TILES, Zone, ZoneId, ZoneKind, ZoneNeed};
pub use smooth::{GRAND_ROOM, SMOOTH_TICKS, SPLENDID_ROOM, Smooth, Worth};
pub use snow::SNOW_MOST;
pub use spells::TEACH_PERIOD;
pub use squads::{
    Arms, Duty, MAX_MEMBERS, MAX_SQUADS, Order, SLOTS, SQUAD_FLEE_AT, Schedule, Squad, Want, Worn,
    kinds_for, slot_name,
};
pub use statues::{Likeness, Pose, STATUE_REACH, Statue, statue_points};
pub use tavern::{NOTABLE_SCORE, REVEL_EVERY, REVEL_TICKS, Revel, Revelry, Show};
pub use tombs::{LastTrip, Remains};
pub use tools::{Skipped, Tool};
pub use trees::{
    CROWDED, FELL_TICKS, FELL_TRIPS_PER_PASS, Fell, GROW_PERIOD, GROWN_AT, SAPLING_WOOD,
    SEED_RANGE, SPROUT_TRIES, TREE_HEIGHT, TREE_WOOD, Tree, TreePart,
};
pub use water::{WELL_DEPTH, WELL_REACH};
pub use weather::{Climate, Weather, Wind};
pub(crate) use writing::labor_title;
pub use writing::{WRITE_QUEUE, WRITE_TICKS, WriteKind, WriteOrder, labor_name, write_needs};

use crate::path::Search;
use crate::reach::Reach;
use crate::{
    Allegiance, Area, Command, DAY_TICKS, DigKind, DigOrder, Event, Home, Id, Labors, Map, Mind,
    PartyId, PersonId, Pos, Priority, Purpose, Register, Select, SettlementId, Shape, Shelter,
    Skills, Store, Tile, TraitEffect, WorldMap, material,
};
use digorder::Waits;

/// Ticks a citizen waits between steps.
pub const MOVE_TICKS: u32 = 3;
/// Ticks of work to dig one tile.
pub const DIG_TICKS: u32 = 20;
/// A hauler of this level or more walks a step faster with a load.
pub const HAULING_STRIDE_LEVEL: u8 = 12;
/// Most levels a step lifts a worker.
pub const MAX_LIFT: u8 = 2;
/// Job assignment runs every this many ticks.
pub const ASSIGN_PERIOD: u64 = 10;

pub type CitizenId = Id<Citizen>;
pub type JobId = Id<Job>;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Citizen {
    pub pos: Pos,
    pub job: Option<JobId>,
    /// Remaining steps in reverse order: the next step is the last element.
    pub path: Vec<Pos>,
    pub move_cooldown: u32,
    pub labors: Labors,
    /// A haul in progress. A citizen has at most one of a dig job, a
    /// haul, an errand and a build.
    pub haul: Option<Haul>,
    pub needs: Needs,
    pub errand: Option<Errand>,
    pub build: Option<Build>,
    pub craft: Option<Craft>,
    pub fell: Option<Fell>,
    pub clean: Option<Clean>,
    pub engrave: Option<Engrave>,
    pub smooth: Option<Smooth>,
    /// Days of wear left in the clothes they have on, of either kind.
    pub clothes: u16,
    /// What the clothes they have on are made of.
    pub clad: crate::MaterialId,
    /// Spare normal sets they brought, put on as the one they have wears out.
    pub pack: Vec<Worn>,
    pub carry: Option<Carry>,
    pub hunt: Option<Hunt>,
    pub farm: Option<Farm>,
    pub compost: Option<Compost>,
    /// Walking to a place of prayer, or praying there.
    pub pray: Option<Pray>,
    /// What they wear and their duty to a squad; see [`squads`].
    pub arms: Arms,
    /// The god they worship and when they last prayed.
    pub faith: Faith,
    /// Walking to a tavern, or passing time there.
    pub revel: Option<Revel>,
    /// When they last revelled and what they last performed.
    pub revelry: Revelry,
    /// Walking to a library, or reading there.
    pub reading: Option<Reading>,
    /// Fetching ammunition for a siege engine, or manning it.
    pub crew: Option<Crew>,
    /// When they last read.
    pub read_last: u64,
    /// Books they have read, for grieving one that is lost.
    pub had_read: Vec<crate::BookId>,
    /// Labor slots whose guild book has taught this citizen, as bits.
    pub lore_taken: u16,
    /// Tongues of other folk they have learned.
    pub languages: Vec<crate::Folk>,
    /// The tick they joined the colony.
    pub joined: u64,
    pub forage: Option<Forage>,
    /// The lever the citizen is walking to pull.
    pub pull: Option<Pos>,
    /// Arrival order, counting from 0 for the first citizen ever.
    pub arrived: u32,
    /// Who they are in the register; none for test colonies.
    pub person: Option<PersonId>,
    pub expecting: Option<Expecting>,
    pub skills: Skills,
    /// Attributes, personality and tastes; see [`crate::Mind`].
    pub mind: Mind,
    /// Walking to the map edge to leave as an envoy. Kept through
    /// errands, which come first.
    pub envoy: Option<EnvoyOrder>,
    /// Injuries, mended a point at a time; see [`body`].
    pub body: Body,
    /// Treats the hurt when idle.
    pub doctor: bool,
    /// Walking to a hospital bed, or to a patient to treat.
    pub care: Option<Care>,
    /// How soon each labor is taken, one per labor bit (see [`crate::LABORS`]).
    /// Only labors the citizen holds count.
    pub priorities: [Priority; 11],
    /// The roles they hold, first first; see [`roles`].
    pub roles: Vec<RoleId>,
    /// Labors set by hand, which their roles leave be.
    pub override_labors: Labors,
    /// The burrow they are held to, if any.
    pub burrow: Option<BurrowId>,
    /// Housing leaves them be: no bedroom is handed to them, and a
    /// bedroom they free stays free.
    pub no_housing: bool,
    /// Fire steps spent standing in flames, healing when out of them.
    pub burn: u8,
    /// The stool or ladder they fetch, carry or stand on to reach work
    /// above. It goes with a dig job or a build.
    pub climb: Option<Climb>,
    /// The pick or axe they fetch or hold for their labor; see [`tools`].
    pub tool: Option<Tool>,
    /// Work they passed over, and why; see [`tools`].
    pub skipped: Option<Skipped>,
    /// Up a tree, to pick fruit, to fell it from above or to hide from
    /// raiders.
    pub perch: Option<Perch>,
    /// Thoughts, stress and sulking; see [`mood`].
    pub feelings: Feelings,
    /// Friends and rivals; see [`bonds`].
    pub bonds: Bonds,
    /// Held in a cell until the days are served; see [`justice`].
    pub jail: Option<Jail>,
    /// Built by casting, eased by rest; see [`leycharge`].
    pub strain: leycharge::Strain,
    /// Spells learned; see [`spells`].
    pub spells: crate::Spells,
    /// What the First Star has done to them; see [`ring`].
    pub ring_mark: ring::RingMark,
    /// The magic rings and amulets they wear; see [`charms`].
    pub charms: Vec<ItemId>,
    /// The curse they bear, if any; see [`curses`].
    pub curse: Option<curses::Curse>,
    /// Corruption, 0 to 100; see [`curses`].
    pub corruption: u8,
    /// The player lives as them; see [`play`].
    #[serde(skip)]
    pub played: bool,
    /// Their winter set and which set is on; see [`clothes`]. Saved behind
    /// the world.
    #[serde(skip)]
    pub sets: Sets,
    /// The dead they fetch or carry to a tomb; see [`World::remains`].
    #[serde(skip)]
    pub bears: Option<PersonId>,
    /// The dead whose grave they visit; see [`mourning`].
    #[serde(skip)]
    pub mourns: Option<PersonId>,
}

/// A child on the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Expecting {
    /// `None` for an elf who conceived alone.
    pub father: Option<PersonId>,
    /// The tick of the birth.
    pub due: u64,
}

impl Citizen {
    /// How soon this citizen takes `labor`: 1 first, 7 last.
    pub fn priority(&self, labor: Labors) -> Priority {
        self.priorities[crate::skills::labor_index(labor)]
    }

    pub fn idle(&self) -> bool {
        self.job.is_none()
            && self.haul.is_none()
            && self.errand.is_none()
            && self.build.is_none()
            && self.craft.is_none()
            && self.fell.is_none()
            && self.clean.is_none()
            && self.engrave.is_none()
            && self.smooth.is_none()
            && self.carry.is_none()
            && self.bears.is_none()
            && self.mourns.is_none()
            && self.hunt.is_none()
            && self.farm.is_none()
            && self.compost.is_none()
            && self.pray.is_none()
            && self.arms.duty.is_none()
            && self.revel.is_none()
            && self.reading.is_none()
            && self.crew.is_none()
            && self.forage.is_none()
            && self.pull.is_none()
            && self.envoy.is_none()
            && self.climb.is_none()
            && self.tool.is_none_or(|t| t.held)
            && self.perch.is_none()
            && self.care.is_none()
            && self.jail.is_none()
            && self.feelings.sulk == 0
            && !self.played
    }

    /// The item the citizen has claimed, and whether they carry it.
    pub fn item_claim(&self) -> Option<(ItemId, bool)> {
        self.carry
            .map(|k| (k.item, k.carrying))
            .or(self
                .build
                .and_then(|b| b.item)
                .map(|f| (f.item, f.carrying)))
            .or(self
                .craft
                .and_then(|c| c.barrel)
                .map(|f| (f.item, f.carrying)))
            .or(self.climb.map(|c| (c.item, c.carrying)))
            .or(self.tool.map(|t| (t.item, t.held)))
            .or(self.crew.and_then(|k| k.item).map(|i| (i, false)))
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Job {
    pub target: Pos,
    pub kind: DigKind,
    pub priority: Priority,
    /// Planned only. Nobody takes a blueprint job until it is activated.
    pub blueprint: bool,
    /// Designate the ore this dig uncovers, with the same order.
    pub follow_vein: bool,
    pub worker: Option<CitizenId>,
    pub progress: u32,
}

impl Job {
    /// Waiting for a worker.
    pub fn is_open(&self) -> bool {
        self.worker.is_none() && !self.blueprint
    }
}

/// A broken rule of the world state. Soak tests fail on any of these.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Violation {
    CitizenNotOnWalkable {
        citizen: CitizenId,
        at: Pos,
    },
    CitizenJobMissing {
        citizen: CitizenId,
        job: JobId,
    },
    ReservationMismatch {
        job: JobId,
    },
    DesignationMismatch {
        at: Pos,
    },
    GoodsMismatch {
        at: Pos,
    },
    CitizenBusyTwice {
        citizen: CitizenId,
    },
    /// Walkable regions disagree with a fresh build from the map.
    RegionMismatch,
    RoomsMismatch {
        at: Pos,
    },
    /// A lever, bridge or trap disagrees with its tile, its links or its
    /// puller.
    MechanismMismatch {
        at: Pos,
    },
    /// Water lies on a wall or lake, or in an amount outside 1 to 7.
    WaterMismatch {
        at: Pos,
    },
    /// Fire burns on a wall, or with no steps or too many left.
    FireMismatch {
        at: Pos,
    },
    AnimalNotOnWalkable {
        animal: AnimalId,
        at: Pos,
    },
    /// A citizen holds a labor they are too young for.
    LaborTooYoung {
        citizen: CitizenId,
    },
    /// A post is held by someone who is gone, or by one citizen twice.
    PostMismatch {
        citizen: CitizenId,
    },
    /// A noble is seated in a colony that has not risen to a village.
    NobleMismatch,
    GuildMismatch,
    /// A party is not walking a region it can cross, or a member's home
    /// is not the road.
    PartyStalled {
        party: PartyId,
    },
    /// A raider stands on a tile nobody can walk, is dead, or is not on
    /// the road.
    RaiderMisplaced {
        at: Pos,
    },
    /// A band has stayed on the map past its time.
    RaidStalled {
        party: PartyId,
    },
    /// A citizen stands up on a stool or ladder with no work to do there,
    /// or the step is not under them.
    StuckOnStep {
        citizen: CitizenId,
    },
    /// A citizen is up where there is no grown tree.
    StuckInTree {
        citizen: CitizenId,
    },
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Violation::CitizenNotOnWalkable { citizen, at } => {
                write!(
                    f,
                    "citizen {citizen:?} stands on a non-walkable tile at {at:?}"
                )
            }
            Violation::CitizenJobMissing { citizen, job } => {
                write!(
                    f,
                    "citizen {citizen:?} holds job {job:?}, which does not exist or is not theirs"
                )
            }
            Violation::ReservationMismatch { job } => {
                write!(
                    f,
                    "job {job:?} is reserved by a citizen who does not hold it"
                )
            }
            Violation::DesignationMismatch { at } => {
                write!(f, "designation flag and job list disagree at {at:?}")
            }
            Violation::CitizenBusyTwice { citizen } => {
                write!(
                    f,
                    "citizen {citizen:?} has more than one of job, haul, errand and build"
                )
            }
            Violation::RegionMismatch => write!(f, "walkable regions are out of date"),
            Violation::PartyStalled { party } => {
                write!(f, "party {party} is not on its way")
            }
            Violation::RaiderMisplaced { at } => {
                write!(f, "a raider is misplaced at {at:?}")
            }
            Violation::RaidStalled { party } => {
                write!(f, "raid band {party} has stayed past its time")
            }
            Violation::StuckInTree { citizen } => {
                write!(f, "citizen {citizen:?} is stuck up where there is no tree")
            }
            Violation::StuckOnStep { citizen } => {
                write!(f, "citizen {citizen:?} is stuck up on a stool or ladder")
            }
            Violation::LaborTooYoung { citizen } => {
                write!(
                    f,
                    "citizen {citizen:?} holds a labor they are too young for"
                )
            }
            Violation::PostMismatch { citizen } => {
                write!(f, "a post is held wrongly by citizen {citizen:?}")
            }
            Violation::GuildMismatch => {
                write!(f, "guilds out of order or holding a demand with a hall")
            }
            Violation::NobleMismatch => write!(f, "a noble sits in a colony below a village"),
            Violation::FireMismatch { at } => write!(f, "fire is out of place at {at:?}"),
            Violation::WaterMismatch { at } => write!(f, "water is out of place at {at:?}"),
            Violation::RoomsMismatch { at } => {
                write!(f, "furniture or zones are inconsistent at {at:?}")
            }
            Violation::MechanismMismatch { at } => {
                write!(f, "a lever, bridge or trap is inconsistent at {at:?}")
            }
            Violation::AnimalNotOnWalkable { animal, at } => {
                write!(
                    f,
                    "animal {animal:?} stands on a non-walkable tile at {at:?}"
                )
            }
            Violation::GoodsMismatch { at } => {
                write!(
                    f,
                    "goods, reservations or stockpile are inconsistent at {at:?}"
                )
            }
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct World {
    tick: u64,
    map: Map,
    citizens: Store<Citizen>,
    jobs: Store<Job>,
    job_at: BTreeMap<Pos, JobId>,
    /// Open jobs per priority level.
    open: [usize; Priority::LEVELS],
    orders_version: u64,
    piles: BTreeMap<Pos, Pile>,
    /// Goods on belt and chute tiles. Only tiles with goods are here.
    belt_loads: BTreeMap<Pos, belts::BeltLoad>,
    /// Minecarts, one to a tile of track or lift.
    carts: BTreeMap<Pos, carts::Cart>,
    stockpile: BTreeSet<Pos>,
    /// Stockpile cells of placed stamps, waiting for their dig.
    planned_stockpile: BTreeSet<Pos>,
    /// Engrave marks of placed stamps, waiting for their dig.
    planned_engrave: BTreeSet<Pos>,
    /// Smooth marks of placed stamps, waiting for their dig.
    planned_smooth: BTreeSet<Pos>,
    /// Roof tiles of placed stamps, waiting for their walls and floor.
    planned_roofs: BTreeSet<Pos>,
    /// The one material asked for the pieces and roofs of placed stamps
    /// still waiting at a tile.
    wished: BTreeMap<Pos, crate::MaterialId>,
    /// Stone tiles ordered smoothed, and those done.
    smooth: BTreeSet<Pos>,
    smoothed: BTreeSet<Pos>,
    /// Recent footsteps per tile, fading (see `overlay`).
    traffic: BTreeMap<Pos, u8>,
    goods_version: u64,
    furniture: BTreeMap<Pos, Furniture>,
    zones: Store<Zone>,
    rooms_version: u64,
    sites: BTreeMap<Pos, Site>,
    /// Levers, bridges and spike traps by tile.
    mechs: BTreeMap<Pos, Mech>,
    /// What saves from before 113 had where folk were crushed, and when:
    /// empty once loaded.
    gore: BTreeMap<Pos, u64>,
    /// Tiles with blood ordered cleaned.
    scrub: BTreeSet<Pos>,
    /// Stone tiles ordered engraved, and what is cut on those done.
    engrave: BTreeSet<Pos>,
    engravings: BTreeMap<Pos, Engraving>,
    workshops: BTreeMap<Pos, Workshop>,
    trees: BTreeMap<Pos, Tree>,
    trees_version: u64,
    /// Wild plants by tile, kept apart from the trees that are felled.
    plants: BTreeMap<Pos, Plant>,
    plants_version: u64,
    /// Tiles of the Gather zone: ripe berries and fallen fruit on them
    /// are gathered, season after season.
    gather_zone: BTreeSet<Pos>,
    farms: BTreeMap<Pos, Plot>,
    farms_version: u64,
    /// Compost bins and what they hold, by tile.
    bins: BTreeMap<Pos, Bin>,
    /// Ballistas and catapults, by tile.
    engines: BTreeMap<Pos, Engine>,
    /// Rotted food waiting to be hauled to a bin.
    scraps: BTreeMap<Pos, Scraps>,
    /// Floors ordered to be spread with soil, and who is on the way.
    soil_orders: BTreeMap<Pos, Option<CitizenId>>,
    items: Store<Item>,
    /// The ring called the First Star, once it is in the colony.
    first_star: ring::FirstStar,
    /// What realms know of the ring, and any envoy waiting at the edge.
    ring_word: ring_world::RingWord,
    /// What the colony has done with the artifacts it keeps.
    relics: artifacts::Relics,
    animals: Store<Animal>,
    /// Scratch list of citizen positions animals look out for.
    #[serde(skip)]
    watchers: Vec<Pos>,
    /// Items lying on each tile, carried ones on none.
    item_at: BTreeMap<Pos, Vec<ItemId>>,
    /// Items haulers are bringing to each stockpile tile.
    items_bound: BTreeMap<Pos, usize>,
    /// The item each piece of furniture set up from one holds.
    placed: BTreeMap<Pos, ItemId>,
    /// What each door or hatch was built of.
    door_made: BTreeMap<Pos, crate::MaterialId>,
    housing: Housing,
    roles: BTreeMap<RoleId, Role>,
    next_role: RoleId,
    burrows: BTreeMap<BurrowId, Burrow>,
    next_burrow: BurrowId,
    alert: Alert,
    squads: Vec<Squad>,
    /// The holder of each post in [`Post::ALL`] order, but for the librarian,
    /// who is last in the world: older saves hold seven.
    posts: [Option<CitizenId>; 7],
    /// Crimes done, newest last; see [`justice`].
    crimes: Vec<Crime>,
    next_crime: u32,
    /// People sent away for good, never taken in again.
    exiled: Vec<PersonId>,
    /// Children carried off by snatchers, oldest first; the seam for
    /// missions to get them back.
    kidnapped: Vec<Captive>,
    /// Squads away on missions, one per party that carries them.
    missions: Vec<Mission>,
    fluid: fluid::Fluid,
    fires: fire::Fires,
    ice: weather::Ice,
    /// Degrees per chunk; see [`heat`].
    heat: heat::Heat,
    /// Rooms and reach versions and the year housing was last assigned at.
    housed: Option<(u64, u64, i32)>,
    /// Moves housing would make and waits for a yes to.
    housing_moves: Vec<HousingMove>,
    /// Moves the player turned down, not flagged again.
    housing_dismissed: BTreeSet<(CitizenId, ZoneId)>,
    #[serde(skip)]
    water: water::Water,
    /// Citizens in dire need with relief somewhere they cannot reach, as
    /// found by the last errand round.
    #[serde(skip)]
    cut_off: Vec<(CitizenId, Need)>,
    /// Power networks, worked out from the furniture.
    #[serde(skip)]
    power: power::Grid,
    /// What each power source gave at the last read, so a loaded world
    /// goes on with the supply the saved one had.
    power_units: BTreeMap<Pos, u32>,
    /// Pumps and what each is doing, worked out from the furniture.
    #[serde(skip)]
    pumps: pump::Pumps,
    /// Sites of placed stamps, waiting for their dig: the pieces to try
    /// at the tile, in order.
    planned_sites: BTreeMap<Pos, Vec<Piece>>,
    /// Columns being flattened: the tile on the level wanted as ground.
    flatten: BTreeSet<Pos>,
    /// Stairwells being made: bottom tile to the highest level.
    wells: BTreeMap<Pos, i32>,
    /// Wall and floor sites over an existing wall or floor, which the
    /// builder swaps for a new one once the new material is at the tile.
    replacing: BTreeSet<Pos>,
    /// Not saved: who was at it goes on with it after a load.
    #[serde(skip)]
    handwork: Option<handwork::HandWork>,
    #[serde(skip)]
    scratch_path: Vec<Pos>,
    pending: Vec<Command>,
    #[serde(skip)]
    applying: Vec<Command>,
    /// Counts commands applied since this world was made or loaded.
    #[serde(skip)]
    applied: u64,
    #[serde(skip)]
    events: Vec<Event>,
    /// Who died since the last mood pass, for grief; read and cleared by it.
    /// Saved: a death after the pass is grieved at the next one, load or not.
    mourned: Vec<(CitizenId, PersonId)>,
    #[serde(skip)]
    search: Search,
    #[serde(skip)]
    reach: Reach,
    /// Changes when regions change or citizens come or go, so clients know
    /// when reachability may differ.
    reach_version: u64,
    /// Citizens ever spawned, to spread their starting needs.
    spawned: u32,
    /// Regions searched to the end in this assignment round.
    #[serde(skip)]
    regions: Vec<Region>,
    /// Scratch list of the open jobs a search passed.
    #[serde(skip)]
    passed: Vec<(u8, JobId)>,
    /// How far in each floor channel lies, `None` once a job came or went
    /// (see digorder.rs).
    #[serde(skip)]
    dig_depth: Option<BTreeMap<Pos, u16>>,
    /// While work is handed out in priority rounds, the level taken now.
    #[serde(skip)]
    labor_round: Option<Priority>,
    /// Whether wild herds wander in from the map edge.
    migration: bool,
    /// No citizen is left alive.
    lost: bool,
    /// Cavern layers the miners have broken into, shallowest first.
    caverns_found: [bool; 3],
    /// Stands in for a raid in tests: the colony counts as under raid.
    raid: bool,
    /// Raiders on the map, one for each named person of a band.
    raiders: Store<Raider>,
    /// Raid parties that have walked onto the map.
    bands: Vec<Band>,
    /// Cavern fauna, forgotten beasts, megabeasts and the deep realm's
    /// demon, on the map.
    monsters: monster::Monsters,
    /// One plain line per blow struck, the latest [`LOG_CAP`].
    combat_log: std::collections::VecDeque<String>,
    /// Value of the loot each warring settlement has carried home.
    plunder: BTreeMap<SettlementId, u64>,
    /// Loot on its way home with a returning raid party.
    road_loot: BTreeMap<PartyId, u64>,
    /// Tick before which a settlement will not raid again.
    raid_rest: BTreeMap<SettlementId, u64>,
    /// The year's deeds beyond the colony, run a step a tick.
    background: background::Background,
    /// Tiles each faction's raiders know hurt them, and the tick they
    /// last learned each.
    trap_lore: BTreeMap<(crate::FactionId, Pos), u64>,
    /// Raiders a cage trap caught, held in Jail cells.
    prisoners: Vec<traps::Prisoner>,
    /// Colony wealth at the last few season turns, oldest first.
    wealth_log: Vec<u64>,
    /// Food, drink and bench counters of the last few days.
    needs_log: needs_report::NeedsLog,
    /// The region's shared ley charge and corruption; see [`leycharge`].
    charge: leycharge::Charge,
    /// Citizens carrying a meal to a dining seat.
    diners: seats::Diners,
    /// Levels, pending list, log and hand-edit locks of the auto fort.
    autofort: autofort::AutoFort,
    /// The fort plan's fit and how far its phases are ordered.
    fort: fortrun::FortRun,
    /// The storyteller: when threats may come.
    director: director::Director,
    /// Who lies in each tomb tile. See [`rooms::ZoneKind::Tomb`].
    tombs: BTreeMap<Pos, PersonId>,
    /// How far the colony has risen under its realm.
    rank: nobles::Rank,
    /// What the noble asks of the colony now.
    demand: Option<nobles::Demand>,
    /// Whether nobles may ban exports.
    allow_bans: bool,
    /// The guilds the colony's skilled citizens have formed.
    guilds: Vec<guilds::Guild>,
    /// Migrants waiting at the edge for an answer.
    petitions: Vec<Petition>,
    /// The caravan waiting at the depot and the offer on the table.
    visit: Option<Visit>,
    /// The guests lodging at the tavern.
    stay: Option<Stay>,
    /// The colony's copy of the world's register.
    people: Register,
    /// The world beyond the edge; empty for test colonies.
    world_map: WorldMap,
    // New fields go last: older saves are read by appending them empty.
    /// Farm plots waiting for the tree on their tile to be down.
    planned_farms: BTreeSet<Pos>,
    /// Trees an order marked for felling, not the player; see
    /// `treewait`.
    order_marks: BTreeSet<Pos>,
    /// Who is assigned to each machine.
    posted: BTreeMap<Pos, manning::Posting>,
    /// The steps left of those out for a stroll; see `gather`.
    strolls: gather::Strolls,
    /// What each part of a piece of furniture put together from parts was
    /// made of, in the order of its cost.
    part_made: BTreeMap<Pos, Vec<crate::MaterialId>>,
    /// Fruit trees marked for felling, each with who fells it.
    orchard: BTreeMap<Pos, Option<CitizenId>>,
    /// What the citizen the player is carries.
    bag: Option<bag::Bag>,
    /// The exact materials workshop lines name, by bench.
    line_kinds: BTreeMap<Pos, craft::LineKinds>,
    /// The second pick of a waiting piece, beside `wished`.
    wished_second: BTreeMap<Pos, crate::MaterialId>,
    /// The material of a stairwell held to one, by its bottom tile.
    well_picks: BTreeMap<Pos, crate::MaterialId>,
    /// The automatic judge and each offender's record; see [`justice`].
    judge: justice::Judge,
    /// When the colony next votes for its leader, and the last result.
    election: election::Election,
    /// What post holders ask for now.
    post_demands: Vec<nobles::PostDemand>,
    debug: debug::DebugState,
    /// The dead without a grave; see [`tombs`].
    remains: BTreeMap<PersonId, tombs::Remains>,
    /// The realm whose ruler has made the colony their capital.
    capital_of: Option<crate::FactionId>,
    /// The fort's name and who struck which coins; see [`coins`].
    coinage: coins::Coinage,
    /// The stockpile tiles told to hold a box or barrel; see [`stores`].
    store_wants: BTreeMap<Pos, StoreBin>,
    /// The boxes and barrels standing on them.
    store_bins: BTreeMap<Pos, ItemId>,
    jewels: jewels::Jewels,
    /// What each statue shows; see [`statues`].
    statues: BTreeMap<ItemId, statues::Statue>,
    /// The small things each person has of their own; see [`belongings`].
    belongings: BTreeMap<PersonId, Vec<crate::MaterialId>>,
    book_state: books::BookState,
    librarian: librarian::LibraryPost,
    /// What people want to write of their own.
    wishes: wishes::Wishes,
    /// Strangers' bodies. A save has them behind the world: see
    /// [`World::save_bytes`].
    #[serde(skip)]
    pub(crate) strangers: pits::Strangers,
    /// Behind the strangers in a save.
    #[serde(skip)]
    pub(crate) snow: snow::Snow,
    /// Who mourns at which grave, saved behind the wrongs between realms.
    #[serde(skip)]
    mourning: mourning::Mourning,
    /// Blood on the ground, saved behind the mourners.
    #[serde(skip)]
    pub(crate) blood: blood::Blood,
}

impl World {
    pub fn new(map: Map) -> World {
        let search = Search::new(map.volume());
        let reach = Reach::new(&map);
        World {
            tick: 0,
            map,
            citizens: Store::new(),
            jobs: Store::new(),
            job_at: BTreeMap::new(),
            open: [0; Priority::LEVELS],
            orders_version: 0,
            piles: BTreeMap::new(),
            belt_loads: BTreeMap::new(),
            carts: BTreeMap::new(),
            stockpile: BTreeSet::new(),
            planned_stockpile: BTreeSet::new(),
            planned_engrave: BTreeSet::new(),
            planned_smooth: BTreeSet::new(),
            planned_roofs: BTreeSet::new(),
            wished: BTreeMap::new(),
            wished_second: BTreeMap::new(),
            well_picks: BTreeMap::new(),
            judge: justice::Judge::default(),
            smooth: BTreeSet::new(),
            smoothed: BTreeSet::new(),
            traffic: BTreeMap::new(),
            goods_version: 0,
            furniture: BTreeMap::new(),
            zones: Store::new(),
            rooms_version: 0,
            sites: BTreeMap::new(),
            workshops: BTreeMap::new(),
            trees: BTreeMap::new(),
            trees_version: 0,
            plants: BTreeMap::new(),
            plants_version: 0,
            gather_zone: BTreeSet::new(),
            farms: BTreeMap::new(),
            farms_version: 0,
            bins: BTreeMap::new(),
            engines: BTreeMap::new(),
            scraps: BTreeMap::new(),
            soil_orders: BTreeMap::new(),
            items: Store::new(),
            first_star: ring::FirstStar::default(),
            ring_word: ring_world::RingWord::default(),
            relics: artifacts::Relics::default(),
            animals: Store::new(),
            watchers: Vec::new(),
            item_at: BTreeMap::new(),
            items_bound: BTreeMap::new(),
            placed: BTreeMap::new(),
            door_made: BTreeMap::new(),
            part_made: BTreeMap::new(),
            orchard: BTreeMap::new(),
            bag: None,
            line_kinds: BTreeMap::new(),
            election: Default::default(),
            post_demands: Vec::new(),
            debug: Default::default(),
            remains: BTreeMap::new(),
            capital_of: None,
            coinage: Default::default(),
            store_wants: BTreeMap::new(),
            store_bins: BTreeMap::new(),
            jewels: Default::default(),
            statues: BTreeMap::new(),
            belongings: BTreeMap::new(),
            book_state: books::BookState::new(),
            librarian: Default::default(),
            wishes: Default::default(),
            strangers: Default::default(),
            snow: Default::default(),
            mourning: Default::default(),
            blood: Default::default(),
            housing: Housing::default(),
            roles: roles::starter_roles(),
            next_role: roles::starter_roles().len() as RoleId,
            burrows: BTreeMap::new(),
            next_burrow: 0,
            alert: Alert::default(),
            squads: Vec::new(),
            posts: [None; 7],
            crimes: Vec::new(),
            next_crime: 0,
            exiled: Vec::new(),
            kidnapped: Vec::new(),
            missions: Vec::new(),
            fluid: fluid::Fluid::default(),
            fires: fire::Fires::default(),
            ice: weather::Ice::default(),
            heat: heat::Heat::default(),
            housed: None,
            housing_moves: Vec::new(),
            housing_dismissed: BTreeSet::new(),
            power_units: BTreeMap::new(),
            cut_off: Vec::new(),
            water: water::Water::default(),
            power: power::Grid::default(),
            pumps: pump::Pumps::default(),
            planned_sites: BTreeMap::new(),
            flatten: BTreeSet::new(),
            wells: BTreeMap::new(),
            replacing: BTreeSet::new(),
            mechs: BTreeMap::new(),
            gore: BTreeMap::new(),
            engrave: BTreeSet::new(),
            engravings: BTreeMap::new(),
            scrub: BTreeSet::new(),
            handwork: None,
            scratch_path: Vec::new(),
            pending: Vec::new(),
            applying: Vec::new(),
            applied: 0,
            events: Vec::new(),
            mourned: Vec::new(),
            search,
            reach,
            reach_version: 0,
            spawned: 0,
            regions: Vec::new(),
            passed: Vec::new(),
            dig_depth: None,
            labor_round: None,
            migration: true,
            lost: false,
            caverns_found: [false; 3],
            raid: false,
            raiders: Store::new(),
            bands: Vec::new(),
            monsters: monster::Monsters::default(),
            combat_log: std::collections::VecDeque::new(),
            plunder: BTreeMap::new(),
            road_loot: BTreeMap::new(),
            raid_rest: BTreeMap::new(),
            background: background::Background::default(),
            trap_lore: BTreeMap::new(),
            prisoners: Vec::new(),
            wealth_log: Vec::new(),
            needs_log: needs_report::NeedsLog::default(),
            charge: leycharge::Charge::default(),
            diners: seats::Diners::new(),
            autofort: autofort::AutoFort::default(),
            fort: fortrun::FortRun::default(),
            director: director::Director::default(),
            tombs: BTreeMap::new(),
            rank: nobles::Rank::Settlement,
            demand: None,
            guilds: Vec::new(),
            allow_bans: true,
            petitions: Vec::new(),
            visit: None,
            stay: None,
            people: Register::default(),
            world_map: WorldMap::default(),
            planned_farms: BTreeSet::new(),
            order_marks: BTreeSet::new(),
            posted: BTreeMap::new(),
            strolls: gather::Strolls::new(),
        }
    }

    /// Starts or stops counting the tiles each path search visits.
    pub fn record_searches(&mut self, on: bool) {
        self.search.record(on);
    }

    /// Tiles visited by each search since the last call.
    pub fn take_search_visits(&mut self) -> Vec<u32> {
        self.search.take_visits()
    }

    /// Restores what a save leaves out, which all follows from the map.
    pub(crate) fn rebuild_scratch(&mut self) {
        self.search = Search::new(self.map.volume());
        // A grate is always barred; a save from when it could be open
        // loads shut.
        let open: Vec<Pos> = self
            .mechs
            .iter()
            .filter(|(p, m)| {
                matches!(m, Mech::Grate(_)) && self.map.get(**p).is_some_and(|t| !t.blocked())
            })
            .map(|(&p, _)| p)
            .collect();
        for p in open {
            if let Some(t) = self.map.get(p) {
                self.map.set(p, t.with_blocked(true));
            }
        }
        self.reach = Reach::new(&self.map);
        self.water = water::Water::default();
        self.rebuild_bearers();
        self.rebuild_mourning();
        self.note_books();
        // A loaded world reads its supply now, as the saved one had read
        // it a few ticks ago, so machines do not stand still after a load.
        self.read_power(true);
    }

    /// Turns wild herds arriving from the map edge on or off.
    pub fn set_migration(&mut self, on: bool) {
        self.migration = on;
    }

    /// Gives the colony its copy of the register, before anyone arrives.
    pub fn set_people(&mut self, people: Register) {
        self.people = people;
        self.note_books();
    }

    /// Gives the colony its map of the world and its place on it.
    pub fn set_world_map(&mut self, map: WorldMap) {
        self.charge = leycharge::Charge::for_region(map.ley, map.corruption);
        self.world_map = map;
    }

    pub fn world_map(&self) -> &WorldMap {
        &self.world_map
    }

    /// Day of the season, from 1.
    pub fn day(&self) -> u64 {
        self.tick % SEASON_TICKS / DAY_TICKS + 1
    }

    pub fn people(&self) -> &Register {
        &self.people
    }

    /// For the loader, which reads the rings from behind the world.
    pub(crate) fn people_mut(&mut self) -> &mut Register {
        &mut self.people
    }

    pub fn year(&self) -> i32 {
        self.people.year
    }

    pub fn tick(&self) -> u64 {
        self.tick
    }

    pub fn map(&self) -> &Map {
        &self.map
    }

    /// The cavern layer (0 the shallowest) a tile is in, if any.
    pub fn cavern_of(&self, p: Pos) -> Option<usize> {
        self.map.cavern_of(p)
    }

    pub fn citizens(&self) -> &Store<Citizen> {
        &self.citizens
    }

    pub fn jobs(&self) -> &Store<Job> {
        &self.jobs
    }

    /// Events produced by the most recent [`World::step`].
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// Queues a command. It applies at the start of the next step.
    pub fn submit(&mut self, command: Command) {
        self.pending.push(command);
    }

    /// Moves when a command is applied, for caches of what a command can
    /// change without moving any other count.
    pub fn commands_applied(&self) -> u64 {
        self.applied
    }

    /// Applies queued commands now, without advancing the tick, so a
    /// paused client still sees its orders. Equivalent to letting the next
    /// [`World::step`] apply them.
    pub fn apply_pending(&mut self) {
        std::mem::swap(&mut self.pending, &mut self.applying);
        let mut applying = std::mem::take(&mut self.applying);
        for command in applying.drain(..) {
            self.applied += 1;
            self.note_manual(&command);
            self.apply(command);
        }
        self.applying = applying;
    }

    pub fn step(&mut self) {
        self.events.clear();
        self.note_books();
        self.run_fort_plan();
        self.apply_pending();
        self.announce_fire();
        self.update_needs();
        self.clear_lost_posts();
        if self.tick.is_multiple_of(GROW_PERIOD) {
            self.grow_trees();
            self.grow_crops();
        }
        if self.tick.is_multiple_of(ROT_PERIOD) {
            self.rot();
            self.forget_statues();
        }
        if self.tick.is_multiple_of(overlay::TRAFFIC_PERIOD) {
            self.fade_traffic();
        }

        if self.tick.is_multiple_of(ASSIGN_PERIOD) {
            self.age_bins();
            self.assign_crews();
            // Work first, so a citizen between jobs only breaks off once
            // a need is urgent, not at every pause.
            self.update_alert();
            self.assign_squads();
            self.settle_handwork();
            self.assign_work();
            self.walk_held_in();
            self.assign_housing();
            self.assign_errands();
            self.assign_care();
            self.assign_prayers();
            self.assign_revels();
            self.run_wishes();
            self.assign_readings();
            self.assign_mourning();
            self.assign_strolls();
            self.learn_tongues();
        }
        // Off the assignment and look-around ticks.
        if self.migration && self.tick % MIGRATE_PERIOD == 3 {
            self.migrate();
        }
        if self.tick.is_multiple_of(BLEED_PERIOD) {
            self.bleed();
        }
        self.run_snow();
        self.fire_engines();
        self.run_machines();
        self.run_belts();
        self.run_carts();
        if self.tick % power::POWER_PERIOD == 4 {
            self.run_power();
        }
        if self.tick % pump::PUMP_PERIOD == 6 {
            self.run_pumps();
        }
        if on_beat(self.tick, husbandry::PRODUCE_PERIOD, 11) {
            self.produce();
        }
        if self.migration && self.tick % SEASON_TICKS == 23 {
            self.arrive_giant();
        }
        if self.tick % BREED_PERIOD == 7 {
            self.breed();
        }
        if self.tick % fluid::FLOW_PERIOD == 2 {
            self.flow_water();
        }
        if self.tick % heat::HEAT_PERIOD == 9 || self.heat.is_unset() {
            self.run_heat();
        }
        if self.tick % heat::EVAPORATE_PERIOD == 13 {
            self.evaporate();
        }
        if on_beat(self.tick, leycharge::LEY_PERIOD, leycharge::LEY_BEAT) {
            self.run_ley();
        }
        if on_beat(self.tick, curses::CURSE_PERIOD, curses::CURSE_BEAT) {
            self.run_curses();
        }
        if on_beat(self.tick, spells::TEACH_PERIOD, spells::TEACH_BEAT) {
            self.run_teaching();
        }
        if on_beat(self.tick, keepers::ORDER_PERIOD, keepers::ORDER_BEAT) {
            self.run_order();
        }
        if on_beat(self.tick, ring_world::WORLD_PERIOD, ring_world::WORLD_BEAT) {
            self.run_ring_world();
        }
        if on_beat(self.tick, keepers::KEEPER_PERIOD, keepers::KEEPER_BEAT) {
            self.run_keepers();
        }
        if on_beat(self.tick, artifacts::STUDY_PERIOD, artifacts::STUDY_BEAT) {
            self.run_study();
        }
        if on_beat(self.tick, artifacts::MOOD_PERIOD, artifacts::MOOD_BEAT) {
            self.run_strange_moods();
        }
        if on_beat(self.tick, SEASON_TICKS, artifacts::RUIN_BEAT) {
            self.search_ruins();
        }
        if self.tick % fire::FIRE_PERIOD == 5 {
            self.burn();
        }
        self.run_auto_fort();
        self.age_books();
        self.think_animals();
        self.track_hunts();
        self.fight();
        self.monsters_tick();
        self.giants_tick();
        self.tick_mechanisms();
        self.move_citizens();
        self.carry_babies();
        self.move_animals();
        self.run_blood();
        self.work();
        self.settle_handwork();
        self.log_bench_ticks();
        self.update_mood();
        self.update_justice();
        self.clear_lost_posts();
        self.tick += 1;
        if self.tick % ring::RING_PERIOD == 17 {
            self.ring_wants();
        }
        if self.tick.is_multiple_of(DAY_TICKS) {
            self.pass_day();
            self.monsters_day();
            self.director_day();
            self.wishes_day();
        }
        if self.tick % travel::ROUTE_WARM_PERIOD == 5 {
            self.warm_routes();
        }
        self.run_background();
        // Deaths on the day pass and in the background fall after the clear above.
        self.clear_lost_posts();
        if self.tick.is_multiple_of(DAY_TICKS) {
            self.election_day();
        }

        #[cfg(debug_assertions)]
        if self.tick.is_multiple_of(100)
            && let Err(v) = self.check_invariants()
        {
            panic!("tick {}: {v}", self.tick);
        }
    }

    fn apply(&mut self, command: Command) {
        match command {
            Command::Debug(action) => self.debug_act(action),
            Command::SpawnCitizen { at } => {
                if self.map.walkable(at) {
                    let citizen = self.add_citizen(at, None);
                    self.events.push(Event::CitizenSpawned { citizen, at });
                } else {
                    self.events.push(Event::SpawnRejected { at });
                }
            }
            Command::Designate { area, order } => {
                // Ordering the same dig over a plan goes on with it.
                if !order.blueprint && order.select == Select::All {
                    self.edit_jobs(area, |job| job.blueprint &= job.kind != order.kind);
                }
                self.designate(area, order)
            }
            Command::CancelDesignation { area } => {
                self.cancel(area);
                self.cancel_flattens(area);
            }
            Command::Flatten { area } => self.plan_flatten(area),
            Command::SetPriority { area, priority } => {
                self.edit_jobs(area, |job| job.priority = priority);
            }
            Command::SetBlueprint { area, blueprint } => {
                self.edit_jobs(area, |job| job.blueprint = blueprint);
            }
            Command::SetStockpile { area, on } => self.set_stockpile(area, on),
            Command::SendSettlers { count, provisions } => self.send_settlers(count, &provisions),
            Command::PourWater { area, on } => self.pour_water(area, on),
            Command::LightFire { area, on } => self.light_fire(area, on),
            Command::PlaceCart { at, on } => self.place_cart(at, on),
            Command::Appoint { post, citizen } => self.appoint(post, citizen),
            Command::Dismiss { post } => self.dismiss(post),
            Command::Sentence { crime, verdict } => self.sentence(crime, verdict),
            Command::SetAutoJudge { on } => self.set_auto_judge(on),
            Command::SetJailDays { rung, days } => self.set_jail_days(rung, days),
            Command::TradeLot {
                side,
                material,
                add,
            } => self.trade_lot(side, material, add),
            Command::TradeClear => self.trade_clear(),
            Command::TradeAccept => self.trade_accept(),
            Command::RefuseDemand => self.refuse_demand(),
            Command::RefusePostDemand { post } => self.refuse_post_demand(post),
            Command::SetStoreBins { at, bin, count } => self.set_store_bins(at, bin, count),
            Command::AllowBans { on } => self.set_allow_bans(on),
            Command::SetLibraryOrders { on } => self.librarian.orders = on,
            Command::SetOwnBooks { on } => self.set_own_books(on),
            Command::SetDifficulty { difficulty } => self.set_difficulty(difficulty),
            Command::SetSiegeDig { mode } => self.set_siege_dig(mode),
            Command::PauseThreats { on } => self.set_threats_paused(on),
            Command::SetAutoLevel { part, level } => self.set_auto_level(part, level),
            Command::SetAutoArea { part, area } => self.set_auto_area(part, area),
            Command::SetAutoPreset { preset } => self.set_auto_preset(preset),
            Command::SetAutoFavour { room, favour } => self.set_auto_favour(room, favour),
            Command::AcceptPending { id } => self.accept_pending(id),
            Command::RejectPending { id } => self.reject_pending(id),
            Command::AcceptAllPending => self.accept_all_pending(),
            Command::UndoAuto { id } => self.undo_auto(id),
            Command::RaiseAlert { shelter } => self.raise_alert(shelter, false),
            Command::ReleaseAlert => self.release_alert(),
            Command::SetShelter { shelter } => self.set_shelter(shelter),
            Command::SetAlertLevel { level } => self.set_alert_level(level),
            Command::SetAlertAuto { on } => self.set_alert_auto(on),
            Command::AddSquad => self.add_squad(),
            Command::RemoveSquad { squad } => self.remove_squad(squad as usize),
            Command::RenameSquad { squad, name } => {
                self.squad_edit(squad as usize, |s| s.name = name.chars().take(20).collect());
            }
            Command::JoinSquad { squad, citizen } => self.join_squad(squad as usize, citizen),
            Command::LeaveSquad { citizen } => self.leave_squad(citizen),
            Command::SetLoadout { squad, slot, want } => {
                self.squad_edit(squad as usize, |s| {
                    if let Some(i) = SLOTS.iter().position(|&x| x == slot) {
                        s.loadout[i] = want;
                    }
                });
            }
            Command::SetSchedule { squad, schedule } => {
                self.squad_edit(squad as usize, |s| s.schedule = schedule);
            }
            Command::OrderSquad { squad, order } => {
                self.squad_edit(squad as usize, |s| s.order = order);
            }
            Command::OrderAt { squad, at } => self.order_at(squad as usize, at),
            Command::EquipSquad { squad } => {
                self.squad_edit(squad as usize, |s| s.equipping = true)
            }
            Command::SquadAnimal { squad, animal, on } => {
                self.squad_animal(squad as usize, animal, on)
            }
            Command::AddBurrow => self.add_burrow(),
            Command::RemoveBurrow { burrow } => self.remove_burrow(burrow),
            Command::PaintBurrow { burrow, area, on } => self.paint_burrow(burrow, area, on),
            Command::RenameBurrow { burrow, name } => self.rename_burrow(burrow, name),
            Command::SetBurrowHousing { burrow, housing } => {
                self.set_burrow_housing(burrow, housing)
            }
            Command::SetBurrowSpare { burrow, spare } => self.set_burrow_spare(burrow, spare),
            Command::AssignBurrow { citizen, burrow } => self.assign_burrow(citizen, burrow),
            Command::SetLaborPriority {
                citizen,
                labor,
                priority,
            } => {
                let allowed = self.allowed_labors(citizen);
                if self.ring_holds(citizen, labor) {
                    return;
                }
                self.mark_priority_override(citizen, labor);
                if let Some(c) = self.citizens.get_mut(citizen) {
                    c.priorities[crate::skills::labor_index(labor)] = priority;
                    c.labors = c.labors.with(labor.and(allowed));
                }
            }
            Command::AddRole { copy } => self.add_role(copy),
            Command::RemoveRole { role } => self.remove_role(role),
            Command::RenameRole { role, name } => self.rename_role(role, name),
            Command::SetRoleLabor {
                role,
                labor,
                priority,
            } => self.set_role_labor(role, labor, priority),
            Command::SetRoleDoctor { role, on } => self.set_role_doctor(role, on),
            Command::SetCitizenRoles { citizens, roles } => {
                self.set_citizen_roles(&citizens, &roles)
            }
            Command::AddCitizenRole { citizens, role } => self.add_citizen_role(&citizens, role),
            Command::AssignBurrows { citizens, burrow } => self.assign_burrows(&citizens, burrow),
            Command::FreeBedrooms { citizens } => self.free_bedrooms(&citizens),
            Command::SetDoctor { citizen, on } => {
                if let Some(c) = self.citizens.get_mut(citizen) {
                    c.doctor = on;
                }
                if !on {
                    self.drop_care(citizen);
                }
            }
            Command::WearMagic { citizen, item } => self.wear_magic(citizen, item),
            Command::RemoveMagic { citizen, item } => self.remove_magic(citizen, item),
            Command::WearJewel { citizen, item } => self.wear_jewel(citizen, item),
            Command::RemoveJewel { citizen, item } => self.remove_jewel(citizen, item),
            Command::PutOnRing { citizen } => self.put_on_ring(citizen),
            Command::TakeOffRing { citizen } => self.give_up_ring(citizen),
            Command::ForceOffRing { citizen } => self.force_off_ring(citizen),
            Command::SetLabors { citizen, labors } => {
                let labors = self.with_ring_labor(citizen, labors);
                self.mark_labor_override(citizen, labors);
                self.set_labors(citizen, labors);
            }
            Command::AddGoods {
                at,
                material,
                amount,
            } => {
                if self.map.walkable(at) && amount > 0 {
                    self.goods_version += 1;
                    let material = self.strike(material);
                    self.drop_goods(at, material, amount);
                }
            }
            Command::PlaceFurniture { area, furniture } => self.place_furniture(area, furniture),
            Command::PlanFurniture { area, furniture } => {
                self.plan(area, Piece::Furniture(furniture))
            }
            Command::PlanWall { area, material } => self.plan_of(area, Piece::Wall, material),
            Command::PlanReplace { area, material } => self.plan_replace(area, material),
            Command::PlanFloor { area, material } => self.plan_of(area, Piece::Floor, material),
            Command::PlanStairwell { area } => self.plan_stairwell(area, None),
            Command::SwapSlopes { area } => self.swap_slopes(area),
            Command::PlanRamp { area } => self.plan(area, Piece::Ramp),
            Command::PlaceMechanism { area, kind } => self.place_mechanism(area, kind),
            Command::PlanMechanism { area, kind } => self.plan(area, Piece::Mechanism(kind)),
            Command::PlanMechanismOf {
                area,
                kind,
                material,
            } => self.plan_of(area, Piece::Mechanism(kind), material),
            Command::LinkLever { lever, target, on } => self.link_signal(lever, target, on),
            Command::LinkSignal { source, target, on } => self.link_signal(source, target, on),
            Command::SetSensor { at, watch, level } => self.set_sensor(at, watch, level),
            Command::SetTrapReset { at, by_hand } => self.set_trap_reset(at, by_hand),
            Command::OpenCage { at, tame } => self.open_cage(at, tame),
            Command::PullLever { lever } => self.queue_pull(lever),
            Command::SetGate { at, shut } => self.set_gate(at, shut),
            Command::SetPiston {
                at,
                reach,
                facing,
                safety,
            } => self.config_piston(at, reach, facing, safety),
            Command::SetEngine {
                at,
                turn,
                hold_fire,
            } => self.config_engine(at, turn, hold_fire),
            Command::ManEngine { at, edit } => self.man_edit(at, edit),
            Command::Play { citizen } => self.play(citizen),
            Command::Walk { to } => self.walk_played(to),
            Command::Do { at, deed } => self.do_deed(at, deed),
            Command::LiveOn => self.live_on(),
            Command::HoldSlot { slot } => self.hold_slot(slot),
            Command::LetGo => self.let_go(),
            Command::PlanPiece {
                area,
                piece: Piece::Stair,
                materials,
            } => self.plan_stairwell(area, materials.iter().next()),
            Command::PlanPiece {
                area,
                piece,
                materials,
            } => self.plan_of(area, piece, materials),
            Command::QueueAdd { at, recipe, count } => {
                self.queue_add(self.bench_of(at), recipe, count)
            }
            Command::QueueAddOf {
                at,
                recipe,
                count,
                stuff,
            } => self.queue_add_of(self.bench_of(at), recipe, count, stuff),
            Command::KeepSetOf {
                at,
                recipe,
                keep,
                stuff,
            } => self.keep_set_of(self.bench_of(at), recipe, keep, stuff),
            Command::QueueRemove { at, index } => self.queue_remove(self.bench_of(at), index),
            Command::QueueMove { at, index, to } => self.queue_move(self.bench_of(at), index, to),
            Command::QueueSetCount { at, index, count } => {
                self.queue_set_count(self.bench_of(at), index, count)
            }
            Command::QueueClear { at } => self.queue_clear(self.bench_of(at)),
            Command::Cast { citizen, spell } => self.cast_spell(citizen, spell),
            Command::WriteBook { at, kind, medium } => {
                self.queue_write(self.bench_of(at), kind, medium)
            }
            Command::ClearWrites { at } => self.clear_writes(self.bench_of(at)),
            Command::KeepSet { at, recipe, keep } => self.keep_set(self.bench_of(at), recipe, keep),
            Command::SetIngredient {
                at,
                material,
                allowed,
            } => self.set_ingredient(self.bench_of(at), material, allowed),
            Command::SetSkillRange { at, min, max } => {
                self.set_skill_range(self.bench_of(at), min, max)
            }
            Command::SetBurrowInput { at, on } => self.set_burrow_input(self.bench_of(at), on),
            Command::PlantTree { at, grown } => self.plant_tree(at, grown),
            Command::SetFarm { area, on } => self.set_farm(area, on),
            Command::SetPlotCrop { at, crop, field } => self.set_plot_crop(at, crop, field),
            Command::SetFertilize { area, on } => self.set_fertilize(area, on),
            Command::SpreadSoil { area, on } => self.set_soil(area, on),
            Command::SpawnPerson { at, person } => self.spawn_arrival(at, person),
            Command::AnswerPetition { party, accept } => self.answer_petition(party, accept),
            Command::AnswerAllPetitions { accept } => self.answer_all_petitions(accept),
            Command::AnswerRingDemand { give } => self.answer_ring_demand(give),
            Command::TakeBook { index } => self.take_visitor_book(usize::from(index)),
            Command::SendEnvoy {
                citizen,
                town,
                treaty,
            } => self.send_envoy(citizen, town, treaty),
            Command::SendMission { squad, town, kind } => {
                self.send_mission(squad as usize, town, kind)
            }
            Command::DeclareHostile { faction } => self.declare_hostile(faction),
            Command::MakePeace { faction } => self.make_peace(faction),
            Command::AnswerTerms { faction, reply } => self.answer_terms(faction, reply),
            Command::SpawnAnimal { at, species } => self.spawn_animal(at, species, false),
            Command::SpawnTame { at, species } => self.spawn_animal(at, species, true),
            Command::AddItem { at, kind, material } => {
                if self.map.walkable(at) {
                    self.make_item(at, kind, material, 0, None);
                }
            }
            Command::MarkTrees { area, on } => self.mark_trees(area, on),
            Command::SetGather { area, on } => self.set_gather(area, on),
            Command::PlantWild { at, kind, grown } => self.plant_wild(at, kind, grown),
            Command::MarkGore { area, on } => self.mark_gore(area, on),
            Command::MarkEngrave { area, on } => self.mark_engrave(area, on),
            Command::MarkSmooth { area, on } => self.mark_smooth(area, on),
            Command::MarkAnimals { area, order } => self.mark_animals(area, order),
            Command::AdoptPets { area, citizen } => self.adopt_pets(area, citizen),
            Command::SetAllowed {
                at,
                citizen,
                allowed,
            } => self.set_allowed(self.bench_of(at), citizen, allowed),
            Command::LinkStockpile { at, tile, link, on } => {
                self.link_stockpile(self.bench_of(at), tile, link, on)
            }
            Command::SetZone { area, zone } => self.set_zone(area, zone),
            Command::SetWarehouse {
                at,
                filter,
                priority,
            } => self.set_warehouse(at, filter, priority),
            Command::SetGuildhall { at, guild } => self.set_guildhall(at, guild),
            Command::AssignBedroom { zone, citizen } => self.assign_bedroom(zone, citizen),
            Command::SetHousing { housing } => self.set_housing(housing),
            Command::SetNoHousing { citizens, flag } => self.set_no_housing(&citizens, flag),
            Command::AcceptHousingMoves { citizens } => self.accept_housing_moves(&citizens),
            Command::DismissHousingMoves { citizens } => self.dismiss_housing_moves(&citizens),
            Command::PlaceStamp {
                stamp,
                at,
                priority,
                blueprint,
                owner,
                material,
            } => {
                let (w, h, d) = stamp.size();
                self.place_stamp(&stamp, at, priority, blueprint, owner, material);
                if !blueprint {
                    let foot = Area::new(at.offset(0, 0, 1 - d), at.offset(w - 1, h - 1, 0));
                    self.make_site_items(foot, false);
                }
            }
            Command::MakeSiteItems { area } => self.make_site_items(area, true),
            Command::PlaceFortPhase { phase } => self.place_fort_phase(phase),
            Command::ResetFortPlan => self.reset_fort_plan(),
            Command::MarkDefence { closed, metal, on } => self.mark_defence(&closed, &metal, on),
        }
        self.release_tree_marks();
    }

    /// Changes whenever a job is added, removed, reprioritised or turned
    /// into or out of a blueprint, so clients know when to redraw.
    pub fn orders_version(&self) -> u64 {
        self.orders_version
    }

    /// Open jobs, blueprints excluded.
    pub fn open_jobs(&self) -> usize {
        self.open.iter().sum()
    }

    fn count_open(&mut self, job_id: JobId, delta: isize) {
        let job = self.jobs.get(job_id).expect("live");
        if job.is_open() {
            let n = &mut self.open[job.priority.index()];
            *n = n
                .checked_add_signed(delta)
                .expect("open counts stay in step");
        }
    }

    /// Changes every job in `area`. A worker on a job that becomes a
    /// blueprint drops it.
    fn edit_jobs(&mut self, area: Area, mut edit: impl FnMut(&mut Job)) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        let ids: Vec<JobId> = self
            .job_at
            .range(area.min()..=area.max())
            .filter(|(p, _)| area.contains(**p))
            .map(|(_, &id)| id)
            .collect();
        for id in ids {
            self.count_open(id, -1);
            self.orders_version += 1;
            self.dig_depth = None;
            let job = self.jobs.get_mut(id).expect("live");
            edit(job);
            if job.blueprint
                && let Some(c) = job.worker.take()
            {
                let citizen = self.citizens.get_mut(c).expect("workers are live");
                citizen.job = None;
                citizen.path.clear();
            }
            self.count_open(id, 1);
        }
    }

    fn designate(&mut self, area: Area, order: DigOrder) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        let mut veins = Vec::new();
        for p in area.positions() {
            let tile = self.map.get(p).expect("area is clamped to the map");
            match order.select {
                Select::All => {
                    self.add_job(p, order);
                }
                Select::Ore | Select::Vein if known_ore(tile) => {
                    if self.add_job(p, order) && order.select == Select::Vein {
                        veins.push(p);
                    }
                }
                Select::Ore | Select::Vein => {}
            }
        }
        while let Some(p) = veins.pop() {
            for n in vein_neighbours(p, order.kind) {
                if self.map.get(n).is_some_and(known_ore) && self.add_job(n, order) {
                    veins.push(n);
                }
            }
        }
    }

    /// Whether the tile has no job yet and can be dug this way.
    fn takes_dig(&self, p: Pos, kind: DigKind) -> bool {
        self.map.get(p).is_some_and(|tile| {
            !tile.designated()
                && kind.can_dig(tile.shape())
                && (kind != DigKind::Deconstruct || self.can_take_down(p))
                && (kind == DigKind::Deconstruct || !self.mechs.contains_key(&p))
                && !self.in_piston_zone(p)
                && !self.replacing.contains(&p)
                && tile.material() != material::DEEP_ROCK
        })
    }

    /// Adds a job unless the tile already has one or cannot be dug this way.
    fn add_job(&mut self, p: Pos, order: DigOrder) -> bool {
        if !self.takes_dig(p, order.kind) {
            return false;
        }
        let tile = self.map.get(p).expect("jobs are inside the map");
        self.map.set(p, tile.with_designated(true));
        let job = self.jobs.insert(Job {
            target: p,
            kind: order.kind,
            priority: order.priority,
            blueprint: order.blueprint,
            follow_vein: order.select == Select::Vein,
            worker: None,
            progress: 0,
        });
        self.job_at.insert(p, job);
        self.count_open(job, 1);
        self.orders_version += 1;
        self.dig_depth = None;
        self.mark_tree_under_dig(p, order.kind);
        true
    }

    fn cancel(&mut self, area: Area) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        self.cancel_sites(area);
        self.cancel_stairwells(area);
        for p in area.positions() {
            if let Some(at) = self.waiting_bench_over(p) {
                self.planned_sites.remove(&at);
                self.take_wish(at);
                self.rooms_version += 1;
            }
            if self.planned_sites.remove(&p).is_some() {
                self.rooms_version += 1;
            }
            self.take_wish(p);
            self.planned_roofs.remove(&p);
            if self.planned_farms.remove(&p) {
                self.farms_version += 1;
            }
            let Some(job_id) = self.job_at.remove(&p) else {
                continue;
            };
            self.count_open(job_id, -1);
            self.orders_version += 1;
            self.dig_depth = None;
            let job = self
                .jobs
                .remove(job_id)
                .expect("job_at points at live jobs");
            if let Some(c) = job.worker {
                let citizen = self.citizens.get_mut(c).expect("workers are live");
                citizen.job = None;
                citizen.path.clear();
            }
            let tile = self.map.get(p).expect("area is clamped to the map");
            self.map.set(p, tile.with_designated(false));
            if self.planned_stockpile.remove(&p) {
                self.goods_version += 1;
            }
            self.planned_engrave.remove(&p);
            self.planned_smooth.remove(&p);
            self.events.push(Event::JobCancelled { job: job_id });
        }
        self.prune_wished();
        self.settle_roofs();
    }

    /// Hands out every kind of work. With one priority level among the
    /// idle citizens' labors this is a single pass. With several, each
    /// level gets a pass in turn, best first, and in a pass a citizen only
    /// takes work of a labor they hold at that level, so a citizen's
    /// first priority is served before their second.
    fn assign_work(&mut self) {
        self.advance_stairwells();
        self.advance_flattens();
        self.assign_pulls();
        self.assign_loaders();
        self.run_library_orders();
        self.assign_librarian();
        self.assign_tools();
        self.settle_remains();
        for level in self.priority_rounds() {
            self.labor_round = level;
            self.assign_jobs();
            self.assign_burials();
            self.assign_bins();
            self.assign_hauls();
            self.assign_carries();
            self.assign_builds();
            self.assign_crafts();
            self.assign_writers();
            self.assign_fells();
            self.assign_cleans(true);
            self.assign_engraves();
            self.assign_smooths();
            self.assign_hunts();
            self.assign_farms();
            self.assign_compost();
            self.assign_forage();
        }
        self.labor_round = None;
        self.assign_cleans(false);
    }

    /// The priority levels to run passes for: one unrestricted pass when
    /// idle citizens all use one level, else a pass per level in use.
    fn priority_rounds(&self) -> Vec<Option<Priority>> {
        let mut used = 0u8;
        for (_, c) in self.citizens.iter().filter(|(_, c)| c.idle()) {
            for labor in crate::LABORS {
                if c.labors.contains(labor) {
                    used |= 1 << c.priority(labor).index();
                }
            }
        }
        if used.count_ones() <= 1 {
            return vec![None];
        }
        (1..=Priority::LEVELS as u8)
            .filter(|l| used & (1 << (l - 1)) != 0)
            .map(|l| Some(Priority::new(l)))
            .collect()
    }

    /// Whether `citizen` holds `labor` and, in a priority pass, holds it at
    /// the level of that pass.
    pub(super) fn takes(&self, citizen: &Citizen, labor: Labors) -> bool {
        citizen.labors.contains(labor)
            && citizen.body.hands_free()
            && self
                .labor_round
                .is_none_or(|level| citizen.priority(labor) == level)
    }

    /// Each idle citizen, in id order, takes the reachable open job with the
    /// highest priority, the nearest one among equals.
    ///
    /// A search that runs to the end counts the open jobs reachable in its
    /// region by rank. Later citizens in that region stop at the first job
    /// of the best rank still counted, and skip searching when none is.
    /// Jobs are only taken during a round, so the counts never undercount
    /// and the result matches a full search.
    fn assign_jobs(&mut self) {
        self.regions.clear();
        if self.open_jobs() == 0 {
            return;
        }
        self.ensure_dig_depth();
        let mut stock = self.free_steps();
        let lift_any = stock.iter().map(|&s| lift_of(s)).max().unwrap_or(0);
        let has_work = self.regions_with_miner_work(lift_any);
        for index in 0..self.citizens.slot_count() {
            let Some(top) = self.open.iter().position(|&n| n > 0) else {
                return;
            };
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let citizen = self.citizens.get(cid).expect("id_at returns live ids");
            if !citizen.idle()
                || !self.takes(citizen, Labors::MINING)
                || !self.holds(cid, ItemKind::Pick)
            {
                continue;
            }
            let start = citizen.pos;
            if !self.in_regions(&has_work, start) {
                continue;
            }
            let region = self
                .regions
                .iter()
                .position(|r| self.search.visited_by(&self.map, start, r.stamp));
            let good_enough = match region {
                Some(r) => match self.regions[r].best() {
                    Some(rank) => rank.max(top as u8),
                    None => continue,
                },
                None => top as u8,
            };

            let burrow = self.alert.hold_of(cid).or(citizen.burrow);
            let lift = self
                .reach
                .region(&self.map, start)
                .map_or(0, |r| lift_of(stock[r as usize]));
            let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
            let held = burrow.and_then(|b| self.burrows.get(&b));
            let (map, reach, jobs, passed) = (&self.map, &self.reach, &self.jobs, &mut self.passed);
            let waits = Waits::new(&self.trees, &self.orchard, &self.dig_depth, &self.job_at);
            passed.clear();
            let found = self.search.best(map, start, &mut path, good_enough, |p| {
                let before = passed.len();
                open_jobs_workable_from(map, reach, jobs, &waits, p, lift, passed);
                if let Some(b) = held {
                    let mut i = before;
                    while i < passed.len() {
                        if jobs
                            .get(passed[i].1)
                            .is_some_and(|j| b.tiles.contains(&j.target))
                        {
                            i += 1;
                        } else {
                            passed.remove(i);
                        }
                    }
                }
                passed[before..]
                    .iter()
                    .min_by_key(|(rank, _)| *rank)
                    .copied()
            });
            let region = match region {
                None if self.search.exhausted() && held.is_none() => {
                    let mut left = [0; Priority::LEVELS];
                    self.passed.sort_unstable_by_key(|(_, id)| id.index());
                    self.passed.dedup_by_key(|(_, id)| id.index());
                    for (rank, _) in &self.passed {
                        left[usize::from(*rank)] += 1;
                    }
                    self.regions.push(Region {
                        stamp: self.search.last_stamp(),
                        left,
                    });
                    Some(self.regions.len() - 1)
                }
                r => r,
            };
            let Some((spot, (rank, job_id))) = found else {
                self.citizens.get_mut(cid).expect("live").path = path;
                continue;
            };
            let job = self.jobs.get(job_id).expect("found jobs are live");
            let up = if workable_from(&self.map, spot, job.target, job.kind, 0) {
                None
            } else {
                rise_to(spot, job.target)
            };
            let climb = match up {
                Some(up) => {
                    let Some(item) = self.claim_step(cid, start, up, &mut path) else {
                        self.citizens.get_mut(cid).expect("live").path = path;
                        continue;
                    };
                    self.take_stock(&mut stock, item);
                    Some(Climb::fetching(item, spot))
                }
                _ => None,
            };
            if let Some(r) = region {
                let n = &mut self.regions[r].left[usize::from(rank)];
                *n = n.saturating_sub(1);
            }
            self.count_open(job_id, -1);
            let job = self.jobs.get_mut(job_id).expect("found jobs are live");
            job.worker = Some(cid);
            let citizen = self.citizens.get_mut(cid).expect("live");
            citizen.job = Some(job_id);
            citizen.path = path;
            citizen.climb = climb;
            self.events.push(Event::JobAssigned {
                job: job_id,
                citizen: cid,
            });
        }
    }

    fn move_citizens(&mut self) {
        let tick = self.tick;
        let snowing = self.weather() == Weather::Snow;
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let citizen = self.citizens.get_mut(cid).expect("live");
            let Some(&next) = citizen.path.last() else {
                if self.strolls.contains_key(&cid) {
                    self.step_stroll(cid);
                }
                continue;
            };
            self.strolls.remove(&cid);
            let in_snow = snowing && weather::open_sky(&self.map, next);
            let slowed = citizen.body.slowness() + u32::from(in_snow);
            if citizen.move_cooldown > 0 {
                citizen.move_cooldown -= 1;
                continue;
            }
            if self.map.walkable(next) {
                let on_lift = carts::is_lift_step(&self.map, citizen.pos, next);
                citizen.pos = next;
                citizen.path.pop();
                overlay::note_step(&mut self.traffic, next);
                let shift = citizen.mind.step_shift(tick);
                citizen.move_cooldown = if on_lift {
                    LIFT_TICKS
                } else {
                    (MOVE_TICKS - 1 + slowed).saturating_add_signed(shift)
                };
                let swift = charms::worn_power(&self.items, &citizen.charms, TraitEffect::Speed);
                if !on_lift && Self::swift_step(tick, cid, swift) {
                    citizen.move_cooldown = citizen.move_cooldown.saturating_sub(1);
                }
                if citizen.haul.is_some_and(|h| h.carrying)
                    || citizen.carry.is_some_and(|k| k.carrying)
                    || citizen
                        .bears
                        .and_then(|who| self.remains.get(&who)?.trip)
                        .is_some_and(|t| t.lifted)
                {
                    citizen.skills.practice(Labors::HAULING);
                    if citizen.skills.level(Labors::HAULING) >= HAULING_STRIDE_LEVEL {
                        citizen.move_cooldown -= 1;
                    }
                }
            } else {
                self.abandon(cid);
            }
        }
    }

    fn work(&mut self) {
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let citizen = self.citizens.get(cid).expect("live");
            if !citizen.path.is_empty() {
                continue;
            }
            if citizen.perch.is_some() && self.work_perch(cid) {
                continue;
            }
            let citizen = self.citizens.get(cid).expect("live");
            if citizen.tool.is_some_and(|t| !t.held) {
                self.work_tool(cid);
                continue;
            }
            if citizen.climb.is_some() && self.work_climb(cid) {
                continue;
            }
            let citizen = self.citizens.get(cid).expect("live");
            if citizen.haul.is_some() {
                self.work_haul(cid);
                continue;
            }
            if citizen.carry.is_some() {
                self.work_carry(cid);
                continue;
            }
            if citizen.bears.is_some() {
                self.work_burial(cid);
                continue;
            }
            if citizen.mourns.is_some() {
                self.work_mourning(cid);
                continue;
            }
            if citizen.errand.is_some() {
                self.work_errand(cid);
                continue;
            }
            if citizen.care.is_some() {
                self.work_care(cid);
                continue;
            }
            if citizen.pray.is_some() {
                self.work_pray(cid);
                continue;
            }
            if citizen.arms.duty.is_some() {
                self.work_duty(cid);
                continue;
            }
            if citizen.revel.is_some() {
                self.work_revel(cid);
                continue;
            }
            if citizen.reading.is_some() {
                self.work_reading(cid);
                continue;
            }
            if citizen.crew.is_some() {
                self.work_crew(cid);
                continue;
            }
            if citizen.envoy.is_some() && !citizen.played {
                self.work_envoy(cid);
                continue;
            }
            if citizen.jail.is_some() {
                self.work_jail(cid);
                continue;
            }
            if citizen.build.is_some() {
                self.work_build(cid);
                self.settle_climb_if_done(cid);
                continue;
            }
            if citizen.craft.is_some() {
                self.work_craft(cid);
                continue;
            }
            if citizen.fell.is_some() {
                self.work_fell(cid);
                continue;
            }
            if citizen.clean.is_some() {
                self.work_clean(cid);
                continue;
            }
            if citizen.engrave.is_some() {
                self.work_engrave(cid);
                continue;
            }
            if citizen.smooth.is_some() {
                self.work_smooth(cid);
                continue;
            }
            if citizen.hunt.is_some() {
                continue;
            }
            if citizen.farm.is_some() {
                self.work_farm(cid);
                continue;
            }
            if citizen.compost.is_some() {
                self.work_compost(cid);
                continue;
            }
            if citizen.forage.is_some() {
                self.work_forage(cid);
                self.settle_climb_if_done(cid);
                continue;
            }
            if citizen.pull.is_some() {
                self.work_pull(cid);
                continue;
            }
            let Some(job_id) = citizen.job else {
                continue;
            };
            let at = citizen.pos;
            let job = self.jobs.get(job_id).expect("citizen jobs are live");
            if !workable_from(&self.map, at, job.target, job.kind, self.lift(cid)) {
                self.abandon(cid);
                continue;
            }
            let needed = self.work_ticks(cid, Labors::MINING, DIG_TICKS);
            self.practice(cid, Labors::MINING);
            let job = self.jobs.get_mut(job_id).expect("live");
            job.progress += 1;
            if job.progress >= needed {
                self.finish(cid, job_id);
                self.settle_climb_if_done(cid);
            }
        }
    }

    fn finish(&mut self, cid: CitizenId, job_id: JobId) {
        let job = self.jobs.remove(job_id).expect("live");
        self.job_at.remove(&job.target);
        self.orders_version += 1;
        let tile = self.map.get(job.target).expect("jobs are inside the map");
        let yields = ((tile.shape() == Shape::Wall && job.kind != DigKind::Deconstruct)
            || (tile.shape() == Shape::Ramp
                && job.kind == DigKind::Remove
                && self.flattening(job.target)))
        .then(|| material::dug(tile.material()))
        .flatten();
        let left = material::left(tile.material());
        match job.kind {
            DigKind::Floor | DigKind::Remove => {
                self.map.set(job.target, Tile::new(left, Shape::Floor))
            }
            DigKind::Stair => self.map.set(job.target, Tile::new(left, Shape::Stair)),
            DigKind::Ramp => self.map.set(job.target, Tile::new(left, Shape::Ramp)),
            DigKind::Deconstruct => {
                // Furniture and mechanisms come off a tile that stays put.
                self.map.set(job.target, tile.with_designated(false));
                self.take_down(job.target, cid)
            }
            DigKind::Channel => {
                self.map
                    .set(job.target, Tile::new(material::AIR, Shape::Open));
                let below = job.target.down();
                if let Some(t) = self.map.get(below)
                    && t.shape() == Shape::Wall
                {
                    self.map.set(below, t.with_shape(Shape::Ramp));
                    // A dig planned on that wall may no longer fit it, and
                    // finishing one would drop ramp links unnoticed.
                    if let Some(&below_job) = self.job_at.get(&below)
                        && !self
                            .jobs
                            .get(below_job)
                            .expect("live")
                            .kind
                            .can_dig(Shape::Ramp)
                    {
                        self.cancel(Area::single(below));
                    }
                }
                self.step_aside_from(job.target, cid);
                self.displace_goods(job.target, below);
            }
        }
        let struck_water = self.dug_open(job.target, tile) && !self.leaks_near(job.target);
        match job.kind {
            DigKind::Floor | DigKind::Stair | DigKind::Ramp => {
                self.reach.link(&self.map, job.target)
            }
            DigKind::Channel | DigKind::Remove | DigKind::Deconstruct => {
                self.reach.rebuild(&self.map)
            }
        }
        self.reach_version += 1;
        if let Some(goods) = yields {
            let drop_at = if self.lift(cid) > 0 {
                self.citizens.get(cid).expect("live").pos
            } else if job.kind == DigKind::Channel {
                job.target.down()
            } else {
                job.target
            };
            self.drop_goods(drop_at, goods, 1);
        }
        self.citizens.get_mut(cid).expect("live").job = None;
        self.map
            .reveal_from(std::iter::once(job.target).chain(neighbours_3d(job.target)));
        self.note_caverns(job.target);
        self.note_deep(job.target);
        if job.follow_vein {
            let order = DigOrder {
                kind: job.kind,
                priority: job.priority,
                blueprint: false,
                select: Select::Vein,
            };
            let ore: Vec<Pos> = vein_neighbours(job.target, job.kind)
                .filter(|&n| self.map.get(n).is_some_and(known_ore))
                .collect();
            for n in ore {
                self.designate(Area::single(n), order);
            }
        }
        self.settle_planned(job.target);
        if self
            .map
            .get(job.target)
            .is_none_or(|t| t.shape() != Shape::Floor)
        {
            self.drop_furniture(job.target);
            self.drop_mechanism(job.target);
            self.drop_site(job.target);
            self.drop_planned_bench_over(job.target);
            self.drop_tree(job.target);
        }
        self.drop_unfit_plots(job.target);
        self.drop_stair_above_unfit(job.target);
        if struck_water {
            self.stop_digging(job.target);
        }
        self.events.push(Event::TileDug {
            at: job.target,
            material: tile.material(),
            kind: job.kind,
        });
    }

    /// Turns the run of dig orders that touches `at` into plans, so the
    /// player decides whether to go on into the water.
    fn stop_digging(&mut self, at: Pos) {
        let mut seen = BTreeSet::new();
        let mut open = vec![at];
        while let Some(p) = open.pop() {
            for n in (-1..=1).flat_map(|dz| {
                (-1..=1).flat_map(move |dy| (-1..=1).map(move |dx| p.offset(dx, dy, dz)))
            }) {
                let digs = self.job_at.get(&n).is_some_and(|&id| {
                    self.jobs.get(id).expect("live").kind != DigKind::Deconstruct
                });
                if digs && seen.insert(n) {
                    open.push(n);
                }
            }
        }
        for p in seen {
            self.edit_jobs(Area::single(p), |job| job.blueprint = true);
        }
        self.events.push(Event::DigStruckWater { at });
    }

    /// Tells the colony of each cavern layer a dig at `at` has just
    /// revealed, once per layer.
    fn note_caverns(&mut self, at: Pos) {
        for p in std::iter::once(at).chain(neighbours_3d(at)) {
            let Some(tile) = self.map.get(p).filter(|t| t.revealed()) else {
                continue;
            };
            let Some(layer) = material::cavern_layer(tile.material()) else {
                continue;
            };
            if !std::mem::replace(&mut self.caverns_found[layer], true) {
                let layer = layer as u8;
                self.events.push(Event::CavernBroken { layer, at: p });
                self.cavern_opened(usize::from(layer), p);
            }
        }
    }

    /// Anyone standing on a tile that just stopped being walkable drops to
    /// the tile below if they can stand there, or steps onto the worker's
    /// tile otherwise.
    fn step_aside_from(&mut self, at: Pos, worker: CitizenId) {
        if self.map.walkable(at) {
            return;
        }
        let worker_pos = self.citizens.get(worker).expect("live").pos;
        let landing = if self.map.walkable(at.down()) {
            at.down()
        } else {
            worker_pos
        };
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let citizen = self.citizens.get_mut(cid).expect("live");
            if citizen.pos == at {
                citizen.pos = landing;
                self.abandon(cid);
            }
        }
        self.displace_animals(at, landing);
    }

    /// Drops whatever the citizen is doing: a dig job goes back on the
    /// board, a haul releases its reservations.
    fn abandon(&mut self, cid: CitizenId) {
        self.drop_haul(cid);
        self.drop_carry(cid);
        self.drop_burial(cid);
        self.drop_mourning(cid);
        self.drop_build(cid);
        self.drop_craft(cid);
        self.drop_fell(cid);
        self.drop_clean(cid);
        self.drop_engrave(cid);
        self.drop_smooth(cid);
        self.drop_hunt(cid);
        self.drop_farm(cid);
        self.drop_compost(cid);
        self.drop_forage(cid);
        self.drop_pull(cid);
        self.drop_climb(cid);
        self.drop_perch(cid);
        self.drop_care(cid);
        self.drop_pray(cid);
        self.drop_duty(cid);
        self.drop_revel(cid);
        self.drop_reading(cid);
        self.drop_stroll(cid);
        self.drop_crew(cid);
        self.drop_diner(cid);
        let citizen = self.citizens.get_mut(cid).expect("live");
        citizen.path.clear();
        citizen.errand = None;
        let Some(job_id) = citizen.job.take() else {
            return;
        };
        self.jobs.get_mut(job_id).expect("live").worker = None;
        self.count_open(job_id, 1);
        self.events.push(Event::JobAbandoned {
            job: job_id,
            citizen: cid,
        });
    }

    pub fn reach_version(&self) -> u64 {
        self.reach_version
    }

    /// Whether someone standing at `a` can walk to `b`.
    pub fn connected(&self, a: Pos, b: Pos) -> bool {
        self.reach
            .region(&self.map, a)
            .is_some_and(|r| self.reach.region(&self.map, b) == Some(r))
    }

    /// Jobs no citizen can reach a tile to work from.
    pub fn unreachable_jobs(&self) -> BTreeSet<JobId> {
        let homes = self.regions_with(|w, mark| {
            for (_, c) in w.citizens.iter() {
                mark(c.pos);
            }
        });
        self.jobs
            .iter()
            .filter(|(_, job)| {
                !work_spots(&self.map, job, MAX_LIFT).any(|p| self.in_regions(&homes, p))
            })
            .map(|(id, _)| id)
            .collect()
    }

    /// The step a job needs to be worked from and whether one is free:
    /// None when it can be worked from the ground.
    pub fn step_needed(&self, id: JobId) -> Option<(ItemKind, bool)> {
        let job = self.jobs.get(id)?;
        let homes = self.regions_with(|w, mark| {
            for (_, c) in w.citizens.iter() {
                mark(c.pos);
            }
        });
        let from = |lift| work_spots(&self.map, job, lift).any(|p| self.in_regions(&homes, p));
        let up = if from(0) {
            return None;
        } else if from(1) {
            1
        } else if from(2) {
            2
        } else {
            return None;
        };
        let stock = self.free_steps();
        let free = homes
            .iter()
            .enumerate()
            .any(|(r, &home)| home && stock[r][up - 1..].iter().any(|&n| n > 0));
        let kind = if up == 1 {
            ItemKind::Stool
        } else {
            ItemKind::Ladder
        };
        Some((kind, free))
    }

    /// A table by region label, set for every region `mark` is called on.
    fn regions_with(&self, fill: impl FnOnce(&World, &mut dyn FnMut(Pos))) -> Vec<bool> {
        let mut set = vec![false; self.reach.labels()];
        fill(self, &mut |p| {
            if let Some(r) = self.reach.region(&self.map, p) {
                set[r as usize] = true;
            }
        });
        set
    }

    /// The regions holding a spot to work an open job from, as far as the
    /// idle miners need to know: the scan stops once every region an idle
    /// miner stands in has been marked.
    fn regions_with_miner_work(&self, lift: u8) -> Vec<bool> {
        let mut set = vec![false; self.reach.labels()];
        let mut need = vec![false; set.len()];
        let mut missing = 0;
        for (_, c) in self.citizens.iter() {
            if !c.idle() {
                continue;
            }
            if let Some(r) = self.reach.region(&self.map, c.pos)
                && !need[r as usize]
            {
                need[r as usize] = true;
                missing += 1;
            }
        }
        let waits = Waits::new(&self.trees, &self.orchard, &self.dig_depth, &self.job_at);
        for (_, job) in self
            .jobs
            .iter()
            .filter(|(_, j)| j.is_open() && !waits.holds(j))
        {
            if missing == 0 {
                break;
            }
            for p in work_spots(&self.map, job, lift) {
                if let Some(r) = self.reach.region(&self.map, p)
                    && !set[r as usize]
                {
                    set[r as usize] = true;
                    missing -= usize::from(need[r as usize]);
                }
            }
        }
        set
    }

    fn in_regions(&self, set: &[bool], p: Pos) -> bool {
        self.reach
            .region(&self.map, p)
            .is_some_and(|r| set[r as usize])
    }

    /// For a save made on the old skill curve.
    pub(crate) fn rescale_labor_experience(&mut self) {
        let ids: Vec<_> = self.citizens.iter().map(|(id, _)| id).collect();
        for id in ids {
            let c = self.citizens.get_mut(id).expect("live");
            c.skills.rescale_labor_experience();
        }
        for kit in self.missions.iter_mut().flat_map(|m| &mut m.kit) {
            kit.skills.rescale_labor_experience();
        }
    }

    pub fn check_invariants(&self) -> Result<(), Violation> {
        let mut travelers = BTreeSet::new();
        for party in &self.world_map.parties {
            let independent = matches!(party.purpose, Purpose::Defectors(_));
            let on_road = party.members.iter().all(|&m| {
                if m as usize >= self.people.len() {
                    return false;
                }
                let person = self.people.get(m);
                travelers.insert(m)
                    && person.alive()
                    && person.home == Home::Road
                    && (!independent || person.allegiance == Allegiance::Independent)
            });
            if !party.moving(&self.world_map) || party.arrived() || !on_road {
                return Err(Violation::PartyStalled { party: party.id });
            }
        }
        if let Some(party) = self.petition_violation() {
            return Err(Violation::PartyStalled { party });
        }
        for (_, r) in self.raiders.iter() {
            let ok = self.map.walkable(r.pos)
                && r.person < self.people.len() as PersonId
                && self.people.get(r.person).alive()
                && self.people.get(r.person).home == Home::Road
                && self.bands.iter().any(|b| b.party == r.band);
            if !ok {
                return Err(Violation::RaiderMisplaced { at: r.pos });
            }
        }
        for band in &self.bands {
            if band.army.age > band.stay() + RAID_GRACE || band.army.stalled() {
                return Err(Violation::RaidStalled { party: band.party });
            }
        }
        for (cid, c) in self.citizens.iter() {
            if self.allowed_labors(cid).and(c.labors) != c.labors {
                return Err(Violation::LaborTooYoung { citizen: cid });
            }
            if !self.map.walkable(c.pos) {
                return Err(Violation::CitizenNotOnWalkable {
                    citizen: cid,
                    at: c.pos,
                });
            }
            if let Some(job) = c.job
                && self.jobs.get(job).is_none_or(|j| j.worker != Some(cid))
            {
                return Err(Violation::CitizenJobMissing { citizen: cid, job });
            }
            let roles = [
                c.job.is_some(),
                c.haul.is_some(),
                c.errand.is_some(),
                c.build.is_some(),
                c.craft.is_some(),
                c.fell.is_some(),
                c.clean.is_some(),
                c.engrave.is_some(),
                c.smooth.is_some(),
                c.carry.is_some(),
                c.bears.is_some(),
                c.mourns.is_some(),
                c.hunt.is_some(),
                c.farm.is_some(),
                c.compost.is_some(),
                c.pray.is_some(),
                c.revel.is_some(),
                c.reading.is_some(),
                c.crew.is_some(),
                c.forage.is_some(),
                c.pull.is_some(),
            ];
            if roles.iter().filter(|&&r| r).count() > 1 {
                return Err(Violation::CitizenBusyTwice { citizen: cid });
            }
            if let Some(k) = c.climb
                && k.up
                && (c.job.is_none() && c.build.is_none() && c.forage.is_none()
                    || self.items.get(k.item).is_none_or(|i| i.at != c.pos))
            {
                return Err(Violation::StuckOnStep { citizen: cid });
            }
        }
        for (animal, a) in self.animals.iter() {
            if !self.map.walkable(a.pos) {
                return Err(Violation::AnimalNotOnWalkable { animal, at: a.pos });
            }
        }
        let mut open = [0; Priority::LEVELS];
        for (jid, job) in self.jobs.iter() {
            if let Some(c) = job.worker
                && (job.blueprint || self.citizens.get(c).is_none_or(|c| c.job != Some(jid)))
            {
                return Err(Violation::ReservationMismatch { job: jid });
            }
            if job.is_open() {
                open[job.priority.index()] += 1;
            }
            let tile = self.map.get(job.target);
            let flagged = tile.is_some_and(Tile::designated);
            let fits = tile.is_some_and(|t| job.kind.can_dig(t.shape()));
            if !flagged || !fits || self.job_at.get(&job.target) != Some(&jid) {
                return Err(Violation::DesignationMismatch { at: job.target });
            }
        }
        self.goods_consistent()
            .and_then(|()| self.items_consistent())
            .and_then(|()| self.bag_consistent())
            .map_err(|at| Violation::GoodsMismatch { at })?;
        if !self.reach.matches(&self.map) {
            return Err(Violation::RegionMismatch);
        }
        self.perches_consistent()
            .map_err(|citizen| Violation::StuckInTree { citizen })?;
        self.belts_consistent()
            .and_then(|()| self.carts_consistent())
            .and_then(|()| self.rooms_consistent())
            .and_then(|()| self.engines_consistent())
            .and_then(|()| self.sites_consistent())
            .and_then(|()| self.workshops_consistent())
            .and_then(|()| self.trees_consistent())
            .and_then(|()| self.gore_consistent())
            .and_then(|()| self.engrave_consistent())
            .and_then(|()| self.smooth_consistent())
            .and_then(|()| self.hunts_consistent())
            .and_then(|()| self.farms_consistent())
            .and_then(|()| self.compost_consistent())
            .and_then(|()| self.plants_consistent())
            .and_then(|()| self.remains_consistent())
            .and_then(|()| self.strangers_consistent())
            .and_then(|()| self.mourning_consistent())
            .map_err(|at| Violation::RoomsMismatch { at })?;
        self.posts_consistent()
            .map_err(|citizen| Violation::PostMismatch { citizen })?;
        if !self.nobles_consistent() {
            return Err(Violation::NobleMismatch);
        }
        if !self.guilds_consistent() {
            return Err(Violation::GuildMismatch);
        }
        self.mechs_consistent()
            .map_err(|at| Violation::MechanismMismatch { at })?;
        self.water_ok()
            .map_err(|at| Violation::WaterMismatch { at })?;
        self.fire_ok()
            .map_err(|at| Violation::FireMismatch { at })?;
        if let Some(&at) = self
            .planned_sites
            .iter()
            .find(|&(&p, choices)| {
                !self.job_at.contains_key(&p)
                    && self.trees_in_way(p, choices[0]).is_empty()
                    && !self.bench_waits_for_dig(p, choices)
                    && !self.raised_waits(p)
            })
            .map(|(p, _)| p)
        {
            return Err(Violation::DesignationMismatch { at });
        }
        if let Some(&at) = self
            .planned_stockpile
            .iter()
            .find(|p| !self.job_at.contains_key(p))
        {
            return Err(Violation::DesignationMismatch { at });
        }
        if let Some(&at) = self
            .planned_engrave
            .iter()
            .chain(&self.planned_smooth)
            .find(|p| !self.job_at.contains_key(p))
        {
            return Err(Violation::DesignationMismatch { at });
        }
        let designated = self.map.tiles().iter().filter(|t| t.designated()).count();
        if designated != self.jobs.len()
            || self.job_at.len() != self.jobs.len()
            || open != self.open
        {
            let at = self
                .map
                .tiles()
                .iter()
                .position(|t| t.designated())
                .map_or(Pos::default(), |i| self.map.pos_of(i));
            return Err(Violation::DesignationMismatch { at });
        }
        Ok(())
    }

    /// Hash of the full simulation state. Equal worlds hash equal, and
    /// replay tests compare these.
    pub fn state_hash(&self) -> u64 {
        let mut h = Fnv::new();
        h.write(self.tick);
        h.write(u64::from(self.migration));
        h.write(u64::from(self.lost));
        for found in self.caverns_found {
            h.write(u64::from(found));
        }
        h.write(self.people.year as u64);
        h.write(self.people.history.fingerprint());
        h.write(self.people.lore.fingerprint());
        h.write(self.people.len() as u64);
        for id in 0..self.people.len() as PersonId {
            let person = self.people.get(id);
            h.write(person.folk as u64);
            h.write(match person.allegiance {
                Allegiance::Independent => 0,
                Allegiance::Colony => 1,
                Allegiance::Faction(faction) => 2 + u64::from(faction),
            });
            h.write(match person.home {
                Home::Road => 0,
                Home::Colony => 1,
                Home::Town(town) => 2 + u64::from(town),
            });
        }
        h.write(u64::from(self.world_map.site.0));
        h.write(u64::from(self.world_map.site.1));
        h.write(self.world_map.settlements.len() as u64);
        for &s in &self.world_map.standing {
            h.write(s as u64);
        }
        for heard in &self.world_map.heard {
            h.write(heard.unwrap_or(u64::MAX));
        }
        h.write(self.world_map.famous_since.unwrap_or(u64::MAX));
        h.write(self.world_map.first_elven_king.map_or(u64::MAX, u64::from));
        h.write(self.people.ring.map_or(u64::MAX, u64::from));
        h.write(u64::from(self.people.ring_lost));
        h.write(self.people.ring_at.map_or(u64::MAX, u64::from));
        h.write(u64::from(self.people.ring_colony));
        for r in &self.people.rings {
            h.write(r.element as u64);
            h.write(r.magic.hash_word());
            h.write(u64::from(r.made_for));
            h.write(r.made as u64);
            let (kind, who) = match r.hands {
                crate::RingHands::Held(p) => (0, p),
                crate::RingHands::Waiting { last, .. } => (1, last),
                crate::RingHands::Colony(p) => (2, p),
            };
            h.write(kind);
            h.write(u64::from(who));
            h.write(r.taken_from.map_or(u64::MAX, u64::from));
        }
        for faction in &self.world_map.factions {
            h.write(faction.ruler.map_or(u64::MAX, u64::from));
            h.write(faction.law as u64);
            h.write(faction.named_heir.map_or(u64::MAX, u64::from));
        }
        h.write(u64::from(self.world_map.next_party));
        for party in &self.world_map.parties {
            h.write(u64::from(party.id));
            h.write(u64::from(party.from));
            h.write(match party.purpose {
                Purpose::Migrants => 0,
                Purpose::Raid => 1 << 40,
                Purpose::Sneak(threat) => (1 << 42) + threat as u64,
                Purpose::Defectors(Shelter::Wandering) => 1,
                Purpose::Defectors(Shelter::Colony) => 2,
                Purpose::Defectors(Shelter::Town(town)) => 3 + u64::from(town),
                Purpose::Envoy => u64::MAX - 1,
                Purpose::Caravan => u64::MAX - 2,
                Purpose::Noble => u64::MAX - 3,
                Purpose::Ruler => u64::MAX - 4,
                Purpose::Visitor(kind) => (1 << 41) + kind as u64,
                Purpose::Mission(kind) => (1 << 43) + kind as u64,
            });
            h.write(party.members.len() as u64);
            for &member in &party.members {
                h.write(u64::from(member));
            }
            h.write(party.route.len() as u64);
            for &(x, y) in &party.route {
                h.write(u64::from(x));
                h.write(u64::from(y));
            }
            h.write(party.leg as u64);
            h.write(u64::from(party.days_left));
            h.write(u64::from(party.homeward));
            h.write(party.bound_for.map_or(u64::MAX, u64::from));
            h.write(party.treaty.map_or(u64::MAX, |t| t as u64));
            h.write(party.agreed.map_or(2, u64::from));
        }
        if let Some(v) = &self.visit {
            h.write(u64::from(v.party.id));
            h.pos(v.depot);
            h.write(u64::from(v.days_left));
            for list in [&v.goods, &v.ask, &v.give] {
                h.write(list.len() as u64);
                for &(material, n) in list {
                    h.write(u64::from(material));
                    h.write(u64::from(n));
                }
            }
        } else {
            h.write(u64::MAX);
        }
        h.write(self.world_map.roads.len() as u64);
        for road in &self.world_map.roads {
            h.write(u64::from(road.from));
            h.write(u64::from(road.to));
            h.write(road.cells.len() as u64);
        }
        for &d in &self.world_map.declared {
            h.write(u64::from(d));
        }
        for w in &self.world_map.wars {
            h.write(u64::from(w.faction));
            h.write(w.since);
            h.write(u64::from(w.battles));
            h.write(u64::from(w.colony_losses));
            h.write(u64::from(w.enemy_losses));
            h.write(u64::from(w.exhaustion));
            h.write(w.last_battle);
            h.write(u64::from(w.relief_sent));
            h.write(w.terms.map_or(u64::MAX, u64::from));
            h.write(w.no_terms_before);
        }
        for t in &self.world_map.tributaries {
            h.write(u64::from(t.town));
            h.write(t.since);
        }
        for r in &self.world_map.requests {
            h.write(u64::from(r.town));
            h.write(u64::from(r.material));
            h.write(u64::from(r.amount));
            h.write(r.due);
        }
        for t in &self.world_map.treaties {
            h.write(u64::from(t.faction));
            h.write(t.kind as u64);
            h.write(t.ends);
        }
        h.write(u64::from(self.raid));
        for &(citizen, person) in &self.mourned {
            h.write(u64::from(citizen.index()));
            h.write(u64::from(person));
        }
        for (_, r) in self.raiders.iter() {
            h.pos(r.pos);
            h.write(u64::from(r.person));
            h.write(u64::from(r.band));
            h.write(r.body.hash_word());
            h.write(u64::from(r.ammo));
            for g in &r.gear {
                h.write(g.kind as u64 | u64::from(g.material) << 16);
            }
            h.write(r.path.len() as u64);
            h.write(u64::from(r.move_cooldown));
            h.write(u64::from(r.leaving));
            h.write(r.loot.map_or(0, |l| 1 + l.value()));
        }
        self.monsters.hash_into(&mut h);
        h.write(self.combat_log.len() as u64);
        for byte in self.combat_log.back().map_or(&[][..], |l| l.as_bytes()) {
            h.write(u64::from(*byte));
        }
        for b in &self.bands {
            h.write(u64::from(b.party));
            h.write(u64::from(b.from));
            h.write(u64::from(b.size));
            h.write(b.army.age);
            h.write(b.army.plan as u64);
            h.write(b.army.goal as u64);
            h.write(b.army.plan_age);
            h.write(u64::from(b.army.morale));
            h.write(b.gone.len() as u64);
            h.write(b.loot);
            h.write(u64::from(b.routed));
            h.write(b.reserve.len() as u64);
            if let Some(s) = &b.siege {
                h.write(1 + s.way as u64);
                h.write(s.way_age);
                h.pos(s.camp);
                h.pos(s.aim);
                h.pos(s.front);
            }
            for &p in &b.hazards {
                h.pos(p);
            }
            if let Some(s) = &b.sneak {
                h.write(1 + s.threat as u64);
                h.write(u64::from(s.hidden));
                h.write(u64::from(s.opening));
            }
        }
        for (&(f, p), &t) in &self.trap_lore {
            h.write(u64::from(f));
            h.pos(p);
            h.write(t);
        }
        for (&s, &v) in &self.plunder {
            h.write(u64::from(s));
            h.write(v);
        }
        for (&p, &v) in &self.road_loot {
            h.write(u64::from(p));
            h.write(v);
        }
        for (&s, &t) in &self.raid_rest {
            h.write(u64::from(s));
            h.write(t);
        }
        for w in self.background.words() {
            h.write(w);
        }
        h.write(fingerprint(&(
            &self.world_map.settlements,
            &self.world_map.factions,
        )));
        for &degrees in &self.heat.chunks {
            h.write(degrees as u64);
        }
        for (&p, &d) in &self.fluid.depth {
            h.pos(p);
            h.write(u64::from(d));
        }
        for (&p, &d) in &self.fluid.magma {
            h.pos(p);
            h.write(u64::from(d));
        }
        for (&p, &heavy) in &self.fluid.seeps {
            h.pos(p);
            h.write(u64::from(heavy));
        }
        for &p in &self.fluid.intakes {
            h.pos(p);
        }
        for (&p, &n) in &self.fluid.cisterns {
            h.pos(p);
            h.write(u64::from(n));
        }
        for (&p, &d) in &self.fires.left {
            h.pos(p);
            h.write(u64::from(d));
        }
        if let Some(p) = self.fires.fresh {
            h.pos(p);
        }
        h.write(u64::from(self.ice.frozen));
        for &p in &self.ice.tiles {
            h.pos(p);
        }
        h.write(u64::from(self.snow.depth));
        for (&p, &less) in &self.snow.taken {
            h.pos(p);
            h.write(u64::from(less));
        }
        if let Some(c) = self.world_map.climate {
            h.write(c.temperature as u64);
            h.write(u64::from(c.rain));
        }
        for (id, r) in &self.roles {
            h.write(u64::from(*id));
            h.write(u64::from(r.labors.bits()));
            for p in r.priorities {
                h.write(u64::from(p.level()));
            }
            h.write(u64::from(r.doctor));
            h.write(r.name.len() as u64);
        }
        for (id, b) in &self.burrows {
            h.write(u64::from(*id));
            b.hash_into(&mut h);
        }
        for &w in &self.wealth_log {
            h.write(w);
        }
        self.director.hash_into(&mut h);
        self.needs_log.hash_into(&mut h);
        self.charge.hash_into(&mut h);
        self.hash_curses(&mut h);
        for (_, c) in self.citizens.iter() {
            h.write(u64::from(c.strain.level) | u64::from(c.strain.cast_today) << 8);
        }
        for (&cid, d) in &self.diners {
            h.write(u64::from(cid.index()));
            h.pos(d.seat);
            h.write(u64::from(d.food));
        }
        self.autofort.hash_into(&mut h);
        self.fort.hash_into(&mut h);
        for (&p, &who) in &self.tombs {
            h.pos(p);
            h.write(u64::from(who));
        }
        for (&who, r) in &self.remains {
            h.write(u64::from(who));
            h.write(fingerprint(r));
        }
        if !self.strangers.is_empty() {
            h.write(fingerprint(&self.strangers));
        }
        if !self.mourning.is_empty() {
            h.write(self.mourning.fingerprint());
        }
        self.hash_blood(&mut h);
        self.coinage.hash_into(&mut h);
        for (&p, &bin) in &self.store_wants {
            h.pos(p);
            h.write(bin as u64);
        }
        for (&p, &item) in &self.store_bins {
            h.pos(p);
            h.write(u64::from(item.index()));
        }
        self.jewels.hash_into(&mut h);
        self.hash_statues(&mut h);
        self.hash_belongings(&mut h);
        self.book_state.hash_into(&mut h);
        self.librarian.hash_into(&mut h);
        self.wishes.hash_into(&mut h);
        h.write(self.rank as u64);
        if let Some(realm) = self.capital_of {
            h.write(u64::from(realm));
        }
        h.write(u64::from(self.allow_bans));
        if let Some(d) = &self.demand {
            h.write(fingerprint(d));
        }
        for d in &self.post_demands {
            h.write(fingerprint(d));
        }
        for g in &self.guilds {
            h.write(fingerprint(g));
        }
        if let Some(s) = &self.stay {
            h.write(u64::from(s.party.id));
            h.write(s.party.members.len() as u64);
            h.write(s.kind as u64);
            h.pos(s.at);
            h.write(u64::from(s.days_left));
            h.write(fingerprint(&s.offers));
        }
        for p in &self.petitions {
            h.write(p.visitor.map_or(u64::MAX, |k| k as u64));
            h.write(u64::from(p.party.id));
            h.write(p.party.members.len() as u64);
            h.pos(p.at);
            h.write(u64::from(p.days_left));
            if p.defectors() {
                h.write(1);
            }
            if p.guest_staying() {
                h.write(2);
            }
        }
        for t in self.map.tiles() {
            h.write(u64::from(t.bits()));
        }
        for (id, c) in self.citizens.iter() {
            h.write(u64::from(id.index()));
            h.write(u64::from(id.generation()));
            h.pos(c.pos);
            h.write(c.job.map_or(u64::MAX, |j| u64::from(j.index())));
            h.write(c.path.len() as u64);
            h.write(u64::from(c.move_cooldown));
            h.write(c.body.hash_word());
            h.write(u64::from(c.doctor));
            match c.care {
                None => h.write(u64::MAX),
                Some(Care::Patient { bed }) => h.pos(bed),
                Some(Care::Doctor { patient, left }) => {
                    h.write(u64::from(patient.index()));
                    h.write(u64::from(left));
                }
            }
            h.write(u64::from(c.labors.bits()));
            for p in c.priorities {
                h.write(u64::from(p.level()));
            }
            h.write(c.burrow.map_or(u64::MAX, u64::from));
            h.write(u64::from(c.no_housing));
            for &r in &c.roles {
                h.write(u64::from(r));
            }
            h.write(u64::from(c.override_labors.bits()));
            h.write(u64::from(self.alert.held.contains(&id)));
            h.write(u64::from(c.burn));
            for &i in &c.charms {
                h.write(u64::from(i.index()));
            }
            h.write(pack(&[
                (u64::from(c.feelings.stress), 16),
                (u64::from(c.feelings.sulk), 0),
            ]));
            h.write(pack(&[
                (u64::from(c.ring_mark.days), 32),
                (u64::from(c.ring_mark.toll), 16),
                (u64::from(c.ring_mark.peak), 0),
            ]));
            for t in &c.feelings.thoughts {
                h.write(thought_code(t.kind));
                h.write(t.until);
            }
            for b in &c.bonds.list {
                h.write(u64::from(b.other));
                h.write(b.score as u64);
            }
            h.write(u64::from(c.arrived));
            h.write(c.person.map_or(u64::MAX, u64::from));
            if let Some(e) = c.expecting {
                h.write(e.father.map_or(u64::MAX, u64::from));
                h.write(e.due);
            }
            for need in Need::ALL {
                h.write(u64::from(c.needs.get(need)));
            }
            if let Some(e) = c.errand {
                h.write(e.need as u64);
                h.pos(e.at);
            }
            if let Some(e) = c.envoy {
                h.write(pack(&[(u64::from(e.town), 8), (e.treaty as u64, 0)]));
                h.pos(e.at);
            }
            if let Some(j) = c.jail {
                h.pos(j.cell);
                h.write(pack(&[(j.until, 32), (u64::from(j.crime), 0)]));
            }
            if let Some(haul) = c.haul {
                h.pos(haul.from);
                h.pos(haul.to);
                h.write(u64::from(haul.material));
                h.write(pack(&[
                    (u64::from(haul.amount), 1),
                    (u64::from(haul.carrying), 0),
                ]));
            }
            let fetch = c.build.map(|b| (b.site, b.fetch));
            for (at, fetch) in fetch.into_iter().chain(c.craft.map(|c| (c.shop, c.fetch))) {
                h.pos(at);
                if let Some(f) = fetch {
                    h.pos(f.from);
                    h.write(u64::from(f.material));
                    h.write(pack(&[
                        (u64::from(f.amount), 1),
                        (u64::from(f.carrying), 0),
                    ]));
                }
            }
        }
        for (&p, pile) in &self.piles {
            h.pos(p);
            h.write(u64::from(pile.material));
            h.write(u64::from(pile.amount));
            h.write(pack(&[
                (u64::from(pile.reserved), 16),
                (u64::from(pile.incoming), 0),
            ]));
            h.write(u64::from(pile.age));
        }
        for &p in &self.stockpile {
            h.pos(p);
        }
        h.write(u64::MAX);
        for &p in &self.planned_stockpile {
            h.pos(p);
        }
        self.hash_traffic(&mut h);
        for (&p, &f) in &self.furniture {
            h.pos(p);
            h.write(f.code());
            if let Furniture::Belt(d) = f {
                h.write(u64::from(d));
            }
        }
        for (id, z) in self.zones.iter() {
            h.write(u64::from(id.index()));
            h.write(z.kind as u64);
            h.pos(z.area.min());
            h.pos(z.area.max());
            h.write(z.owner.map_or(u64::MAX, |o| u64::from(o.index())));
            for s in &z.shared {
                h.write(u64::from(s.index()));
            }
            h.write(u64::from(z.locked));
            h.write(z.filter.map_or(u64::MAX, u64::from));
            h.write(u64::from(z.priority));
            if let Some(g) = z.guild {
                h.write(u64::from(g));
            }
        }
        for (&p, l) in &self.belt_loads {
            h.pos(p);
            h.write(u64::from(l.material));
            h.write(u64::from(l.amount) << 16 | u64::from(l.progress));
        }
        for (&p, c) in &self.carts {
            h.pos(p);
            h.write(u64::from(c.material));
            h.write(u64::from(c.amount) << 32 | u64::from(c.progress) << 8 | u64::from(c.heading));
            h.write(u64::from(c.returning) << 32 | u64::from(c.entry_z as u32));
        }
        self.housing.hash_into(&mut h);
        self.hash_housing(&mut h);
        for (&p, s) in &self.sites {
            h.pos(p);
            h.write(s.piece.code());
            for d in s.delivered {
                h.write(u64::from(d));
            }
            for m in s.lead {
                h.write(u64::from(m));
            }
            h.write(s.builder.map_or(u64::MAX, |c| u64::from(c.index())));
            h.write(u64::from(s.progress));
            h.write(s.item.map_or(u64::MAX, |i| u64::from(i.index())));
            let mut picks = s.material.iter();
            h.write(picks.next().map_or(u64::MAX, u64::from));
            if let Some(second) = picks.next() {
                h.write(u64::from(second));
            }
        }
        for holder in self.posts {
            h.write(holder.map_or(u64::MAX, |c| u64::from(c.index())));
        }
        h.write(fingerprint(&self.election));
        self.hash_justice(&mut h);
        self.hash_prisoners(&mut h);
        self.hash_threats(&mut h);
        self.hash_missions(&mut h);
        self.hash_writes(&mut h);
        self.hash_spells(&mut h);
        for (&p, w) in &self.workshops {
            h.pos(p);
            h.write(pack(&[
                (u64::from(w.recipe), 48),
                (u64::from(w.keeps.len() as u16), 32),
                (u64::from(w.orders), 16),
                (u64::from(w.held), 0),
            ]));
            h.write(u64::from(w.from_queue));
            for q in &w.queue {
                h.write(pack(&[
                    (u64::from(q.recipe), 48),
                    (u64::from(q.count), 16),
                    (u64::from(q.made), 0),
                ]));
            }
            for k in &w.keeps {
                h.write(pack(&[(u64::from(k.recipe), 16), (u64::from(k.keep), 0)]));
            }
            h.write(w.worker.map_or(u64::MAX, |c| u64::from(c.index())));
            h.write(w.owner.map_or(u64::MAX, |c| u64::from(c.index())));
            h.write(u64::from(w.progress));
            h.write(u64::from(w.held_as));
            for &(m, n) in &w.mix {
                h.write(pack(&[(u64::from(m), 16), (u64::from(n), 0)]));
            }
            h.write(w.barrel.map_or(u64::MAX, |i| u64::from(i.index())));
            h.write(w.refused.len() as u64);
            for &m in &w.refused {
                h.write(u64::from(m));
            }
            h.write(pack(&[
                (u64::from(w.min_skill), 16),
                (u64::from(w.max_skill), 8),
                (u64::from(w.burrow_input), 0),
            ]));
            h.write(w.allowed.len() as u64);
            for c in &w.allowed {
                h.write(pack(&[
                    (u64::from(c.index()), 32),
                    (u64::from(c.generation()), 0),
                ]));
            }
            for link in [&w.take_from, &w.give_to] {
                h.write(link.len() as u64);
                for &p in link {
                    h.pos(p);
                }
            }
        }
        for (id, item) in self.items.iter() {
            h.write(pack(&[
                (u64::from(id.index()), 32),
                (u64::from(id.generation()), 0),
            ]));
            h.write(pack(&[
                (item.kind as u64, 0),
                (item.quality as u64, 8),
                (u64::from(item.material), 16),
                (u64::from(item.brew), 40),
            ]));
            h.write(item.maker.map_or(u64::MAX, u64::from));
            h.write(item.book.map_or(u64::MAX, u64::from));
            h.write(item.magic.map_or(u64::MAX, |m| m.hash_word()));
            h.write(item.artifact.map_or(u64::MAX, u64::from));
            h.pos(item.at);
            h.write(item.carrier.map_or(u64::MAX, |c| u64::from(c.index())));
        }
        for (_, c) in self.citizens.iter() {
            h.write(c.skills.hash_word());
            h.write(c.mind.hash_word());
            if let Some(k) = c.carry {
                h.write(pack(&[
                    (u64::from(k.item.index()), 1),
                    (u64::from(k.carrying), 0),
                ]));
                h.pos(k.to);
            }
            if let Some(hunt) = c.hunt {
                h.write(pack(&[
                    (u64::from(hunt.animal.index()), 32),
                    (u64::from(hunt.tame), 31),
                    (u64::from(hunt.aim), 0),
                ]));
            }
            if let Some(f) = c.build.and_then(|b| b.item) {
                h.write(pack(&[
                    (u64::from(f.item.index()), 1),
                    (u64::from(f.carrying), 0),
                ]));
            }
            if let Some(k) = c.climb {
                h.write(pack(&[
                    (u64::from(k.item.index()), 2),
                    (u64::from(k.carrying), 1),
                    (u64::from(k.up), 0),
                ]));
                h.pos(k.spot);
            }
            if let Some(t) = c.tool {
                h.write(u64::from(t.item.index()) << 1 | u64::from(t.held));
            }
            if let Some(s) = c.skipped {
                h.write(s as u64 + 1);
            }
            if let Some(q) = c.build.and_then(|b| b.up) {
                h.pos(q);
            }
            if let Some(p) = c.perch {
                h.write(pack(&[(u64::from(p.height), 1), (u64::from(p.down), 0)]));
            }
        }
        for (id, a) in self.animals.iter() {
            h.write(pack(&[
                (u64::from(id.index()), 32),
                (u64::from(id.generation()), 0),
            ]));
            h.write(pack(&[(a.species as u64, 0), (u64::from(a.fleeing), 8)]));
            h.pos(a.pos);
            for &p in &a.path {
                h.pos(p);
            }
            h.write(pack(&[
                (u64::from(a.move_cooldown), 32),
                (u64::from(a.rest), 0),
            ]));
            h.write(a.hunter.map_or(u64::MAX, |c| u64::from(c.index())));
            if let Some(home) = a.home {
                h.pos(home);
            }
            h.write(a.order.map_or(0, |o| o as u64 + 1));
            h.write(u64::from(a.hunger));
            h.write(a.owner.map_or(u64::MAX, |c| u64::from(c.index())));
            h.write(a.ready.map_or(0, u64::from));
            h.write(u64::from(a.wounds) | u64::from(a.noted) << 8);
        }
        for (&p, plot) in &self.farms {
            h.pos(p);
            h.write(plot.crop.map_or(u64::MAX, |c| {
                pack(&[(c.kind as u64, 16), (u64::from(c.growth), 0)])
            }));
            h.write(plot.farmer.map_or(u64::MAX, |c| u64::from(c.index())));
            h.write(plot.fertilized_until);
            h.write(pack(&[
                (u64::from(plot.fertilize), 0),
                (u64::from(plot.fed), 1),
            ]));
            h.write(plot.spreader.map_or(u64::MAX, |c| u64::from(c.index())));
        }
        for (&p, b) in &self.bins {
            h.pos(p);
            h.write(pack(&[
                (u64::from(b.rotted), 32),
                (u64::from(b.fertilizer), 0),
            ]));
            h.write(u64::from(b.soil));
            h.write(b.started);
        }
        for (&p, e) in &self.engines {
            h.pos(p);
            h.write(
                e.kind as u64
                    | u64::from(e.facing) << 8
                    | u64::from(e.hold_fire) << 16
                    | u64::from(e.loaded) << 17
                    | u64::from(e.ammo) << 18
                    | u64::from(e.reload) << 32,
            );
        }
        for (&p, s) in &self.scraps {
            h.pos(p);
            h.write(pack(&[
                (u64::from(s.amount), 16),
                (u64::from(s.claimed), 0),
            ]));
        }
        for (&p, who) in &self.soil_orders {
            h.pos(p);
            h.write(who.map_or(u64::MAX, |c| u64::from(c.index())));
        }
        for (_, c) in self.citizens.iter() {
            if let Some(k) = c.compost {
                h.pos(k.from);
                h.pos(k.to);
                h.write(pack(&[
                    (k.kind as u64, 0),
                    (u64::from(k.carrying), 8),
                    (u64::from(k.amount), 16),
                ]));
                h.write(u64::from(k.progress));
            }
        }
        for (_, c) in self.citizens.iter() {
            if let Some(f) = c.farm {
                h.pos(f.plot);
                h.write(u64::from(f.progress));
                if let Some(s) = f.seed {
                    h.pos(s.from);
                    h.write(u64::from(s.carrying));
                }
            }
        }
        for s in &self.squads {
            h.write(s.members.len() as u64 | (s.animals.len() as u64) << 8);
            for m in &s.members {
                h.write(u64::from(m.index()));
            }
            for a in &s.animals {
                h.write(u64::from(a.index()));
            }
            h.write(s.name.len() as u64);
            for want in s.loadout {
                h.write(match want {
                    Want::Nothing => 0,
                    Want::Any => 1,
                    Want::Kind(k) => 2 + k as u64,
                    Want::BestForFoe => u64::MAX,
                });
            }
            match s.schedule {
                Schedule::Off => h.write(0),
                Schedule::Train => h.write(1),
                Schedule::Patrol(b) => h.write(2 | u64::from(b) << 8),
                Schedule::Station(p) => {
                    h.write(3);
                    h.pos(p);
                }
            }
            match s.order {
                None => h.write(0),
                Some(Order::Kill(r)) => h.write(1 | u64::from(r.index()) << 8),
                Some(Order::Move(p)) => {
                    h.write(2);
                    h.pos(p);
                }
            }
            h.write(u64::from(s.equipping));
        }
        for (_, c) in self.citizens.iter() {
            for w in &c.arms.worn {
                h.write(w.kind as u64 | u64::from(w.quality as u8) << 8);
            }
            h.write(u64::from(c.arms.ammo));
            match c.arms.duty {
                None => {}
                Some(Duty::Fetch { item, at }) => {
                    h.write(1 | u64::from(item.index()) << 8);
                    h.pos(at);
                }
                Some(Duty::Go { at, left }) => {
                    h.write(2 | u64::from(left) << 8);
                    h.pos(at);
                }
                Some(Duty::Drill { at, left }) => {
                    h.write(3 | u64::from(left) << 8);
                    h.pos(at);
                }
            }
        }
        for (_, c) in self.citizens.iter() {
            h.write(c.faith.deity.map_or(u64::MAX, u64::from));
            h.write(c.faith.prayed);
            if let Some(p) = c.pray {
                h.pos(p.at);
                h.write(u64::from(p.left));
            }
        }
        for (_, c) in self.citizens.iter() {
            h.write(c.revelry.last);
            h.write(c.revelry.heard);
            if let Some(s) = c.revelry.show {
                h.write(pack(&[
                    (u64::from(s.form), 16),
                    (u64::from(s.audience), 8),
                    (u64::from(s.score), 0),
                ]));
                h.write(s.tick);
            }
            if let Some(r) = c.revel {
                h.pos(r.at);
                h.write(u64::from(r.left));
            }
            h.write(c.read_last);
            h.write(c.joined);
            for &f in &c.languages {
                h.write(f as u64);
            }
            for &b in &c.had_read {
                h.write(u64::from(b));
            }
            if c.lore_taken != 0 {
                h.write(u64::from(c.lore_taken));
            }
            if let Some(k) = c.crew {
                h.pos(k.engine);
                h.pos(k.from);
                h.write(u64::from(k.carrying) | u64::from(k.idle) << 8 | (k.role as u64) << 40);
            }
            if let Some(r) = c.reading {
                h.pos(r.at);
                h.write(u64::from(r.book) << 16 | u64::from(r.left));
            }
        }
        h.write(self.people.pantheon.len() as u64);
        h.write(self.people.arts.len() as u64);
        self.hash_mechs(&mut h);
        self.hash_first_star(&mut h);
        self.hash_ring_world(&mut h);
        self.hash_relics(&mut h);
        self.hash_postings(&mut h);
        self.hash_strolls(&mut h);
        if let Some(cid) = self.played() {
            h.write(u64::from(cid.index()));
        }
        self.hash_bag(&mut h);
        for (&p, &i) in &self.placed {
            h.pos(p);
            h.write(u64::from(i.index()));
        }
        for (&p, &m) in &self.door_made {
            h.pos(p);
            h.write(u64::from(m));
        }
        for (&p, parts) in &self.part_made {
            h.pos(p);
            for &m in parts {
                h.write(u64::from(m));
            }
        }
        for (&p, feller) in &self.orchard {
            h.pos(p);
            h.write(feller.map_or(u64::MAX, |c| u64::from(c.index())));
        }
        for (&p, kinds) in &self.line_kinds {
            h.pos(p);
            for word in kinds.hash_words() {
                h.write(word);
            }
        }
        for (&p, t) in &self.trees {
            h.pos(p);
            h.write(pack(&[(u64::from(t.growth), 1), (u64::from(t.marked), 0)]));
            h.write(t.feller.map_or(u64::MAX, |c| u64::from(c.index())));
        }
        for (&p, plant) in &self.plants {
            h.pos(p);
            h.write(pack(&[
                (plant.kind as u64, 32),
                (u64::from(plant.age), 16),
                (u64::from(plant.rest), 1),
                (u64::from(plant.ripe), 0),
            ]));
            h.write(plant.picker.map_or(u64::MAX, |c| u64::from(c.index())));
        }
        for &p in &self.gather_zone {
            h.pos(p);
        }
        for (_, c) in self.citizens.iter() {
            if let Some(f) = c.forage {
                h.pos(f.bush);
                h.write(u64::from(f.progress));
            }
        }
        for (&p, pieces) in &self.planned_sites {
            h.pos(p);
            for piece in pieces {
                h.write(piece.code());
            }
        }
        for &p in &self.flatten {
            h.pos(p);
        }
        for &p in &self.planned_engrave {
            h.pos(p);
        }
        for &p in &self.planned_roofs {
            h.pos(p);
        }
        for set in [&self.planned_farms, &self.order_marks] {
            h.write(set.len() as u64);
            for &p in set {
                h.pos(p);
            }
        }
        for (&p, &m) in &self.wished {
            h.pos(p);
            h.write(u64::from(m));
        }
        for (&bottom, &top) in &self.wells {
            h.pos(bottom);
            h.write(top as u64);
        }
        for (&p, &m) in self.wished_second.iter().chain(&self.well_picks) {
            h.pos(p);
            h.write(u64::from(m));
        }
        for &p in &self.replacing {
            h.pos(p);
        }
        for (id, j) in self.jobs.iter() {
            h.write(u64::from(id.index()));
            h.pos(j.target);
            h.write(j.kind as u64);
            h.write(u64::from(j.priority.level()));
            h.write(pack(&[
                (u64::from(j.blueprint), 0),
                (u64::from(j.follow_vein), 1),
            ]));
            h.write(j.worker.map_or(u64::MAX, |c| u64::from(c.index())));
            h.write(u64::from(j.progress));
        }
        h.finish()
    }
}

/// Pushes every open job workable from `p` with its rank, the priority
/// index. A citizen works a tile from any horizontal neighbour, or a stair
/// from the stair directly above it.
fn open_jobs_workable_from(
    map: &Map,
    reach: &Reach,
    jobs: &Store<Job>,
    waits: &Waits,
    p: Pos,
    lift: u8,
    out: &mut Vec<(u8, JobId)>,
) {
    const AROUND: [(i32, i32, i32); 9] = [
        (0, 0, -1),
        (-1, -1, 0),
        (0, -1, 0),
        (1, -1, 0),
        (-1, 0, 0),
        (1, 0, 0),
        (-1, 1, 0),
        (0, 1, 0),
        (1, 1, 0),
    ];
    for (dx, dy, dz) in AROUND {
        let target = p.offset(dx, dy, dz);
        if !map.get(target).is_some_and(Tile::designated) {
            continue;
        }
        let Some(&job_id) = waits.job_at.get(&target) else {
            continue;
        };
        let job = jobs.get(job_id).expect("job_at points at live jobs");
        if job.is_open() && !waits.holds(job) && workable_from(map, p, target, job.kind, 0) {
            out.push((job.priority.index() as u8, job_id));
        }
    }
    if lift > 0 {
        open_jobs_above(map, reach, jobs, waits, p, lift, out);
    }
}

/// Open jobs up to `lift` levels above `p` that nobody reaches from the
/// ground, which a step would let a worker at `p` work.
fn open_jobs_above(
    map: &Map,
    reach: &Reach,
    jobs: &Store<Job>,
    waits: &Waits,
    p: Pos,
    lift: u8,
    out: &mut Vec<(u8, JobId)>,
) {
    let Some(region) = reach.region(map, p) else {
        return;
    };
    for dz in 1..=i32::from(lift) {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let target = p.offset(dx, dy, dz);
                if !map.get(target).is_some_and(Tile::designated) {
                    continue;
                }
                let Some(&job_id) = waits.job_at.get(&target) else {
                    continue;
                };
                let job = jobs.get(job_id).expect("job_at points at live jobs");
                if job.is_open() && !waits.holds(job) && !grounded_in(map, reach, job, region) {
                    out.push((job.priority.index() as u8, job_id));
                }
            }
        }
    }
}

/// Whether `job` can be worked from the ground in `region`.
fn grounded_in(map: &Map, reach: &Reach, job: &Job, region: u32) -> bool {
    work_spots(map, job, 0).any(|q| reach.region(map, q) == Some(region))
}

/// Open jobs left by rank in a region one search covered.
struct Region {
    stamp: u32,
    left: [u16; Priority::LEVELS],
}

impl Region {
    fn best(&self) -> Option<u8> {
        self.left.iter().position(|&n| n > 0).map(|r| r as u8)
    }
}

fn known_ore(tile: Tile) -> bool {
    tile.revealed() && material::is_vein(tile.material())
}

/// Where a vein is followed from `p`: up and down only by stairs, which
/// can be walked; other digs follow it along the level.
fn vein_neighbours(p: Pos, kind: DigKind) -> impl Iterator<Item = Pos> {
    neighbours_3d(p).filter(move |n| n.z == p.z || kind == DigKind::Stair)
}

/// The 26 tiles around `p`.
fn neighbours_3d(p: Pos) -> impl Iterator<Item = Pos> {
    (-1..=1).flat_map(move |dz| {
        (-1..=1).flat_map(move |dy| {
            (-1..=1)
                .filter(move |&dx| (dx, dy, dz) != (0, 0, 0))
                .map(move |dx| p.offset(dx, dy, dz))
        })
    })
}

/// Tiles a citizen could stand on to work `job`, with a step that lifts
/// `lift` levels.
fn work_spots<'a>(map: &'a Map, job: &Job, lift: u8) -> impl Iterator<Item = Pos> + 'a {
    let (target, kind) = (job.target, job.kind);
    (-i32::from(lift)..=1).flat_map(move |dz| {
        (-1..=1).flat_map(move |dy| {
            (-1..=1)
                .map(move |dx| target.offset(dx, dy, dz))
                .filter(move |&p| {
                    p != target && map.walkable(p) && workable_from(map, p, target, kind, lift)
                })
        })
    })
}

/// Levels `target` lies above `at` when it is within one tile sideways.
fn rise_to(at: Pos, target: Pos) -> Option<u8> {
    let up = target.z - at.z;
    ((1..=2).contains(&up) && (target.x - at.x).abs() <= 1 && (target.y - at.y).abs() <= 1)
        .then_some(up as u8)
}

/// Whether a worker at `at` can work `target`, standing on a step that
/// lifts `lift` levels (0 for none).
fn workable_from(map: &Map, at: Pos, target: Pos, kind: DigKind, lift: u8) -> bool {
    at.touches_horizontally(target)
        || (kind == DigKind::Stair
            && at == target.up()
            && map.get(at).is_some_and(|t| t.shape() == Shape::Stair))
        || rise_to(at, target).is_some_and(|up| up <= lift)
}

/// A hash of anything that derives `Hash`, for the state hash.
fn fingerprint(value: &impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut h);
    h.finish()
}

struct Fnv(u64);

impl Fnv {
    fn new() -> Fnv {
        Fnv(0xcbf2_9ce4_8422_2325)
    }

    fn write(&mut self, v: u64) {
        for b in v.to_le_bytes() {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }

    fn pos(&mut self, p: Pos) {
        self.write(p.x as u64);
        self.write(p.y as u64);
        self.write(p.z as u64);
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

/// A stable number for a thought kind, for the state hash.
fn thought_code(kind: ThoughtKind) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    kind.hash(&mut hasher);
    hasher.finish()
}

/// Packs `(value, shift)` parts into one word for the state hash.
fn pack(parts: &[(u64, u32)]) -> u64 {
    parts.iter().fold(0, |word, &(v, shift)| word | v << shift)
}

/// Whether `tick` is the `at`th of every `period` ticks.
fn on_beat(tick: u64, period: u64, at: u64) -> bool {
    tick % period == at
}

#[cfg(test)]
mod tests {
    use super::testkit::{self, Z};
    use super::*;
    use crate::{Climate, Hunt};

    #[test]
    fn packed_parts_are_shifted_and_or_ed() {
        assert_eq!(pack(&[]), 0);
        assert_eq!(pack(&[(3, 4), (1, 0)]), 49);
        assert_eq!(pack(&[(1, 0), (1, 0)]), 1);
        assert_eq!(pack(&[(5, 8), (2, 1), (1, 0)]), 0x505);
    }

    #[test]
    fn each_cavern_layer_is_announced_once() {
        let mut w = testkit::hall();
        let at = Pos::new(5, 5, Z);
        let mut map = w.map.clone();
        map.set(
            Pos::new(6, 5, Z),
            Tile::new(material::CAVERN_FLOORS[1], Shape::Floor).with_revealed(true),
        );
        w.map = map;
        let before = w.events().len();
        w.note_caverns(at);
        let broken = |w: &World| {
            w.events()[before..]
                .iter()
                .filter(|e| matches!(e, Event::CavernBroken { .. }))
                .count()
        };
        assert_eq!(broken(&w), 1, "the first dig announces it");
        w.note_caverns(at);
        assert_eq!(broken(&w), 1, "the second says nothing");
        let broke: Vec<_> = w.events()[before..]
            .iter()
            .filter(|e| matches!(e, Event::CavernBroken { .. }))
            .collect();
        assert!(matches!(
            broke[0],
            Event::CavernBroken { layer: 1, at: p } if *p == Pos::new(6, 5, Z)
        ));
        assert_eq!(w.caverns_found, [false, true, false]);
    }

    #[test]
    fn beats_fall_on_one_tick_in_a_period() {
        assert!(on_beat(11, 25, 11));
        assert!(on_beat(36, 25, 11));
        assert!(!on_beat(12, 25, 11));
        assert!(!on_beat(25, 25, 11));
        assert!(!on_beat(62, 25, 11));
    }

    fn hunter(w: &mut World, tame: bool, tend: bool) -> CitizenId {
        let id = testkit::citizen(w, 0, 0);
        let animal = w
            .animals
            .iter()
            .next()
            .map(|(a, _)| a)
            .expect("an animal in the hall");
        w.citizens.get_mut(id).unwrap().hunt = Some(Hunt {
            animal,
            aim: 0,
            tame,
            tend,
            join: false,
        });
        id
    }

    #[test]
    fn taming_and_tending_hunts_need_the_taming_labor() {
        for (tame, tend, keep, drop) in [
            (true, false, Labors::TAMING, Labors::HUNTING),
            (false, true, Labors::TAMING, Labors::HUNTING),
            (false, false, Labors::HUNTING, Labors::TAMING),
        ] {
            let mut w = testkit::hall();
            w.spawn_animal(Pos::new(5, 5, Z), animals::Species::Fernstag, false);
            let id = hunter(&mut w, tame, tend);
            w.apply(Command::SetLabors {
                citizen: id,
                labors: keep,
            });
            assert!(w.citizens.get(id).unwrap().hunt.is_some(), "{tame} {tend}");
            w.apply(Command::SetLabors {
                citizen: id,
                labors: drop,
            });
            assert!(w.citizens.get(id).unwrap().hunt.is_none(), "{tame} {tend}");
        }
    }

    fn snowy_world() -> (World, u64) {
        let mut w = testkit::hall();
        w.world_map.climate = Some(Climate {
            temperature: -100,
            rain: 100,
        });
        let (_, _, depth) = w.map.size();
        for z in Z + 1..depth {
            w.map.set(
                Pos::new(1, 0, z),
                crate::Tile::new(crate::material::STONE, crate::Shape::Open),
            );
        }
        let snow = (0..100_000u64)
            .step_by(crate::DAY_TICKS as usize)
            .find(|&t| {
                w.tick = t;
                w.weather() == weather::Weather::Snow
            })
            .expect("a snowy day");
        (w, snow)
    }

    #[test]
    fn walking_under_open_sky_in_snow_is_slower() {
        let (mut w, snow) = snowy_world();
        let clear = (0..100_000u64)
            .step_by(crate::DAY_TICKS as usize)
            .find(|&t| {
                w.tick = t;
                w.weather() == weather::Weather::Clear
            })
            .expect("a clear day");
        for (tick, extra) in [(snow, 1), (clear, 0)] {
            let id = testkit::citizen(&mut w, 0, 0);
            w.tick = tick;
            let c = w.citizens.get_mut(id).unwrap();
            c.path = vec![Pos::new(1, 0, Z)];
            let shift = c.mind.step_shift(tick);
            w.move_citizens();
            let c = w.citizens.get(id).unwrap();
            assert_eq!(c.pos, Pos::new(1, 0, Z));
            assert_eq!(
                c.move_cooldown,
                (MOVE_TICKS - 1 + extra).saturating_add_signed(shift)
            );
            w.citizens.remove(id);
        }
    }

    #[test]
    fn a_worn_speed_trait_quickens_steps_and_off_it_they_slow_again() {
        use charms::kit;
        let (mut w, _) = snowy_world();
        let clear = (0..100_000u64)
            .step_by(crate::DAY_TICKS as usize)
            .find(|&t| {
                w.tick = t;
                w.weather() == weather::Weather::Clear
            })
            .expect("a clear day");
        let id = testkit::citizen(&mut w, 0, 0);
        let cooldown = |w: &mut World| {
            let c = w.citizens.get_mut(id).unwrap();
            c.pos = Pos::new(0, 0, Z);
            c.move_cooldown = 0;
            c.path = vec![Pos::new(1, 0, Z)];
            w.move_citizens();
            w.citizens.get(id).unwrap().move_cooldown
        };
        w.tick = clear;
        let plain = cooldown(&mut w);
        let item = kit::wear(&mut w, id, TraitEffect::Speed, 4);
        assert_eq!(cooldown(&mut w), plain - 1);
        kit::take_off(&mut w, id, item);
        assert_eq!(cooldown(&mut w), plain);
    }

    fn dig_at(w: &mut World, p: Pos, kind: DigKind, wall: bool) -> JobId {
        if wall {
            w.map.set(p, Tile::new(material::STONE, Shape::Wall));
            w.reach.rebuild(&w.map);
        }
        w.submit(Command::Designate {
            area: Area::single(p),
            order: DigOrder::new(kind),
        });
        w.apply_pending();
        w.ensure_dig_depth();
        w.job_at[&p]
    }

    fn jobs_above(w: &World, p: Pos, lift: u8) -> Vec<JobId> {
        let waits = Waits::new(&w.trees, &w.orchard, &w.dig_depth, &w.job_at);
        let mut out = Vec::new();
        open_jobs_above(&w.map, &w.reach, &w.jobs, &waits, p, lift, &mut out);
        out.into_iter().map(|(_, id)| id).collect()
    }

    #[test]
    fn a_job_a_level_up_is_offered_only_while_it_is_open() {
        let mut w = testkit::hall();
        let miner = testkit::citizen(&mut w, 3, 3);
        let p = Pos::new(10, 8, Z);
        let job = dig_at(&mut w, p.up(), DigKind::Floor, true);
        assert_eq!(jobs_above(&w, p, 1), [job]);
        w.jobs.get_mut(job).unwrap().worker = Some(miner);
        assert!(jobs_above(&w, p, 1).is_empty(), "someone is on it");
    }

    /// Channels over the 3 by 3 floor tiles round `middle`: the middle one
    /// is deepest in, so the four beside it wait for it.
    fn channel_block(w: &mut World, middle: Pos) -> Vec<(Pos, JobId)> {
        let mut jobs = Vec::new();
        for dy in -1..=1 {
            for dx in -1..=1 {
                let p = middle.offset(dx, dy, 0);
                jobs.push((p, dig_at(w, p, DigKind::Channel, false)));
            }
        }
        jobs
    }

    #[test]
    fn channels_that_wait_on_a_deeper_one_are_not_offered_a_level_up() {
        let mut w = testkit::hall();
        let p = Pos::new(10, 8, Z);
        let jobs = channel_block(&mut w, p.up());
        let waits = Waits::new(&w.trees, &w.orchard, &w.dig_depth, &w.job_at);
        let (held, free): (Vec<_>, Vec<_>) = jobs
            .iter()
            .map(|&(_, id)| id)
            .partition(|&id| waits.holds(w.jobs.get(id).unwrap()));
        assert_eq!((held.len(), free.len()), (4, 5), "the sides wait");
        let mut offered = jobs_above(&w, p, 1);
        offered.sort();
        let mut free = free;
        free.sort();
        assert_eq!(offered, free);
    }

    fn miner_regions(w: &World, miner: CitizenId) -> bool {
        let set = w.regions_with_miner_work(0);
        let at = w.citizens.get(miner).unwrap().pos;
        set[w.reach.region(&w.map, at).unwrap() as usize]
    }

    #[test]
    fn an_idle_miners_region_has_work_only_in_open_jobs_that_are_not_held() {
        let mut w = testkit::hall();
        let miner = testkit::citizen(&mut w, 3, 3);
        assert!(!miner_regions(&w, miner), "no jobs");
        let job = dig_at(&mut w, Pos::new(10, 8, Z), DigKind::Floor, true);
        assert!(miner_regions(&w, miner), "an open job");
        w.jobs.get_mut(job).unwrap().worker = Some(miner);
        assert!(!miner_regions(&w, miner), "taken");

        let mut w = testkit::hall();
        let miner = testkit::citizen(&mut w, 3, 3);
        let jobs = channel_block(&mut w, Pos::new(10, 8, Z));
        assert!(miner_regions(&w, miner), "the middle is open");
        let waits = Waits::new(&w.trees, &w.orchard, &w.dig_depth, &w.job_at);
        let free: Vec<JobId> = jobs
            .iter()
            .map(|&(_, id)| id)
            .filter(|&id| !waits.holds(w.jobs.get(id).unwrap()))
            .collect();
        for id in free {
            w.jobs.get_mut(id).unwrap().worker = Some(miner);
        }
        assert!(!miner_regions(&w, miner), "the sides wait on the middle");
    }
}
