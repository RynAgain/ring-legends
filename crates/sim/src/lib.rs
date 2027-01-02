//! Headless, deterministic Ring Legends simulation. No engine dependency:
//! clients send [`Command`]s and read state and [`Event`]s.

mod arcane;
mod arena;
mod army;
mod arts;
mod atlas;
mod beast;
mod book;
mod command;
mod faith;
pub mod fortplan;
mod grievance;
mod ground;
mod history;
mod inherit;
mod known;
mod lesser;
mod ley;
mod looks;
mod lore;
mod magic;
mod map;
mod mind;
pub mod names;
mod names_block;
mod order;
mod ownbook;
mod ownwords;
mod party;
mod path;
mod people;
mod pos;
mod reach;
mod replay;
mod rng;
mod road;
mod rule;
mod save;
mod settings;
mod settlement;
mod skills;
mod stamp;
mod store;
mod surface;
mod territory;
mod tile;
mod treaty;
mod world;
mod worldgen;

/// How the ring is introduced: its elvish name, then what everyone calls it.
pub const FIRST_STAR_TITLE: &str = "Anisylu, the First Star";

pub use arcane::Effect as SpellEffect;
pub use arcane::{
    APTITUDE_ONE_IN, CastBlock, DEEPSTONE, EMBERS, FOUNDATION_LEVEL, ROT, SCHOOLS, SPELL_COUNT,
    SPELLS, SPELLS_PER_SCHOOL, SchoolDef, SchoolId, SpellDef, SpellId, Spells, WARDINGS,
    cast_blocks, has_aptitude,
};
pub use arena::{ARENA_SURFACE, arena_middle, arena_world};
pub use army::{ARMY_MAX, ARMY_STAY, Army, ArmyGoal, ArmyPlan, Clash, clash};
pub use arts::{ArtForm, ArtKind};
pub use atlas::{
    ATLAS_SIZES, Atlas, Biome, HILLS_AT, MOUNTAINS_AT, Region, SEA_LEVEL, SiteInfo, Taken,
    WATER_REACH, Water, place_name,
};
pub use beast::{BEAST_NAMES, BeastDef, BeastKind, Megabeast};
pub use book::{
    Book, BookId, Drift, HISTORY_BOOK_ENTRIES, Knowledge, KnowledgeKind, LossReason, Medium,
};
pub use command::{Area, Command, Death, DigKind, DigOrder, Event, Labors, Priority, Select};
pub use faith::{Deity, SPHERES};
pub use grievance::{Feuds, Grievance, Outcome, Wrong};
pub use ground::{
    Aquifer, CAVERN_HEADROOM, DEEP_LEVELS, Flora, Ground, SKY, TALL_LEVELS, TALL_SKY, Terrain,
    sky_for,
};
pub use history::{
    ArtifactAct, Entry, Happened, History, Mark, Method, Motive, Names, Seg, StarHands, Step,
    Subject, Trace, life_of, plain,
};
pub use known::Known;
pub use lesser::{Element, LesserRing, RingHands};
pub use ley::{Alignment, LeyNode, alignment, corruption_word, ley_word};
pub use looks::{Beard, Dress, Dye, Eyes, Face, FaceMark, Hair, HairStyle, Looks, Nose};
pub use lore::{
    Arrival, Artifact, Cause, Feat, Goal, GoalKind, Grudge, Holder, Library, Lore, Ruin, War, Work,
};
pub use magic::{
    Limiter, MAX_POWER, Magic, TRAITS, TraitDef, TraitEffect, TraitId, arcane_tier, craft_tier,
    material_tier,
};
pub use map::{CHUNK, Map};
pub use mind::{Attribute, Facet, Mind, TASTES};
pub use order::{FIRST_MASTERS, WizardOrder, derived_arcane};
pub use ownbook::{Fact, Foe, OwnForm, Tie, Voice, Word, own_form, own_words};
pub use party::{MissionKind, Party, PartyId, Purpose, Shelter, Threat, VisitorKind};
pub use people::{
    Allegiance, DAY_TICKS, DAYS_PER_YEAR, DeathCause, Folk, GRAPHED_FOLK, Gone, HISTORY_LENGTHS,
    HISTORY_YEARS, Home, LifeStage, ORCS_PER_MAN_OR_ELF, PREGNANCY_TICKS, Person, PersonId,
    Register, Sex, TOWN_ROOM, WILD_PER_MAN_OR_ELF, YEAR_TICKS,
};
pub use pos::Pos;
pub use replay::Replay;
pub use rng::Rng;
pub use road::{ROAD_REACH, Road, TOUCH_REACH};
pub use save::{LoadError, SAVE_VERSION, save_debug_used};
pub use settings::{
    BEAST_CHOICES, MOST_BEASTS, MOST_VOLCANOES, MOST_WARRENS, VOLCANO_CHOICES, WARREN_CHOICES,
    WARREN_ROOM_CHOICES, WorldSettings,
};
pub use settlement::{
    FAME_WEALTH, FORGET_YEARS, FOUNDER_GOODWILL, Faction, FactionId, LAND_PER_TOWN, MAX_FACTIONS,
    MAX_TOWNS, MAX_WARRENS, MIN_FACTIONS, MIN_TOWNS, MOST_GOODWILL, Relations, Settlement,
    SettlementId, SettlementKind, SuccessionLaw, TOWN_SPACING, TOWNS_PER_FACTION,
    UPLAND_PER_WARREN, WARREN_SPACING, WARREN_STANDING, WORD_SLOWNESS, WorldMap, crossing_days,
    direction, form_factions, form_warren_factions, place_warrens, road_days, standing,
};
pub use skills::{LABORS, MAX_LEVEL, Skills, labor_index, shift_roll, slowness, trade, work_ticks};
pub use stamp::{Cell, Stamp, misfit};
pub use store::{Id, Store};
pub use surface::{Column, REGION_CHUNKS, REGION_TILES, Square, Surface, middle_corner};
pub use tile::{MaterialId, Shape, Tile, material};
pub use treaty::{ColonyWar, ExportRequest, TermsReply, Treaty, TreatyKind, Tributary};
pub use world::CourtNeed;
pub use world::LibraryWaits;
pub use world::PIT_HOLDS;
pub use world::TEACH_PERIOD;
pub use world::layout;
pub use world::{
    AGGRO_RANGE, AIM_TICKS, ASSIGN_PERIOD, Animal, AnimalId, AnimalOrder, Arm, ArmsCategory,
    BALLISTA_AMMO, BALLISTA_RANGE, BED_REST_PER_TICK, BERRIES_PER_PICK, BREED_PERIOD, BRIDGE_RETRY,
    BUILD_MATERIALS, BUILD_TICKS, BUILD_TRIPS_PER_PASS, BenchStock, Bin, Bridge, Build,
    CARAVAN_GOODWILL, CARAVAN_LOAD, CARAVAN_STAY_DAYS, CARRY, CARRY_TRIPS_PER_PASS, CATAPULT_MAX,
    CATAPULT_MIN, CISTERN_CAPACITY, CLEAN_TICKS, CLIMB_TICKS, COMPOST_TICKS,
    COMPOST_TRIPS_PER_PASS, CRAFT_TRIPS_PER_PASS, CRANK_PERCENT, CROWDED, Carry, Citizen,
    CitizenId, Clean, Climate, Compost, CompostKind, Craft, Crop, CropKind, DIG_TICKS,
    ENVOY_GOODWILL, Effect, Engine, EngineKind, Engrave, Engraving, EnvoyOrder, Errand, Expecting,
    FARM_TRIPS_PER_PASS, FELL_TICKS, FELL_TRIPS_PER_PASS, FERTILIZED_TICKS, FLEE_STEPS,
    FLEE_TREE_STEPS, FORSAKEN_AFTER, FRESH_PASSES, FRUIT_PER_TREE, Faith, Farm, Fell, Fetch,
    Forage, Furniture, GATHER, GATHER_REACH, GIANT_TAMER_LEVEL, GROW_PERIOD, GROWN_AT, Gate, Gear,
    Giant, HARVEST_TICKS, HAUL_TRIPS_PER_PASS, HERD_CAP, HUNGRY_AT, HUNT_TRIPS_PER_PASS, Habits,
    Haul, Held, Housing, HousingMove, HousingRule, Hunt, ITEMS_PER_TILE, Item, ItemFetch, ItemId,
    ItemKind, Job, JobId, KeepLine, Lever, Link, MIGRANT_GOODWILL, MIGRANT_MAX, MIGRANT_STANDING,
    MIGRATE_PERIOD, MOST_EDGE, MOTOR_UNITS, MOVE_TICKS, Mech, MechKind, MoveWhy, NEEDS, Need,
    NeedDef, Needs, PASTURE_RANGE, PERISHABLE, PETITION_DAYS, PICK_TICKS, PICK_TRIPS_PER_PASS,
    PISTON_REACH, PLANT_TICKS, POWER_PERIOD, PRAY_EVERY, PRAY_TICKS, PRISON_DAYS, PRODUCE_PERIOD,
    PUMP_LIFT, PUMP_UNITS, Part, Perch, Petition, Picks, Piece, Pile, Piston, Plant, PlantKind,
    Plate, Plot, PowerInfo, PowerRole, Pray, Prisoner, Product, PumpInfo, Quality, QueueLine,
    REGROW_DAYS, RELOAD_TICKS, REST_PER_TICK, ROT_PERIOD, ROT_SHARE, Reason, Recipe, SAPLING_WOOD,
    SCATTER, SCREW_LIFT, SCREW_PUMP_UNITS, SEASON_TICKS, SEED_RANGE, SENSOR_FULL, SENSOR_LEVEL,
    SENSOR_RANGE, SHOT_RANGE, SLOWEST_PERCENT, SMOOTH_TICKS, SNOW_MOST, SPREAD_TICKS, SPROUT_TRIES,
    STARVE_AT, STOCKPILE_CAPACITY, STONE_DAMAGE, Scraps, Season, Sensor, Site, Slot, Smooth,
    Species, Stage, Stock, TAME_TICKS, TEND_TICKS, THINK_PERIOD, TIDY_REACH, TIDY_TRIPS_PER_PASS,
    TILES_PER_LOSS, TRADE_GOODWILL, TRADE_LOT, TRAP_DAMAGE, TRAP_RESET, TRAP_SPENT,
    TREADMILL_REACH, TREADMILL_UNITS, TREE_HEIGHT, TREE_LEVELS, TREE_TOP, TREE_WOOD,
    TURN_AWAY_STANDING, Temper, TradeSide, Trap, Tree, TreePart, Violation, Visit,
    WATER_WHEEL_UNITS, WAVE_WEALTH, WEAPON_HITS, WEAPON_USES, WELL_DEPTH, WELL_REACH, WHEEL_DEPTH,
    WILD_CAP, Wait, WealthSource, Weather, Wetness, Wind, Workshop, WorkshopKind, World, Zone,
    ZoneId, ZoneKind, ZoneNeed, biome_goods, gear_word, goods_value, loadout_for_wealth,
    takes_kinds, unit_value,
};
pub use world::{
    AUTO_LOG_CAP, AUTO_PENDING_MAX, Advice, AutoFort, AutoPart, Caps, Done, Favour, FixGoal,
    Pending, Phase, Preset, RoomFor,
};
pub use world::{Alert, AlertLevel};
pub use world::{
    Arms, Duty, MAX_MEMBERS, MAX_SQUADS, Order, SLOTS, SQUAD_FLEE_AT, Schedule, Squad, Want, Worn,
    kinds_for, slot_name,
};
pub use world::{
    Ask, DEMAND_DAYS, DEMAND_FAILED_STANDING, DEMAND_MET_STANDING, DIRECTOR_LOG_CAP, Demand,
    Difficulty, MOST_DEMANDS, Place, PostDemand, Rank, RankStage, STAGES, SiegeDig,
};
pub use world::{BAG_SLOTS, Bag, Deed, Lack, Load};
pub use world::{
    BELT_SIDES, BeltInfo, BeltLoad, WAREHOUSE_FILTERS, WAREHOUSE_TILES, WAREHOUSE_TOP,
};
pub use world::{BLEED_PERIOD, Body, BodyPart, Care, Injury, MAX_SEVERITY, TREAT_TICKS, Wound};
pub use world::{BLOOD_CAP, BloodKind, BloodLook, BloodMark, MOST_BLOOD, POOL_AT, SPLASH_AT};
pub use world::{BOW_RANGE, Blow, DOWN_AT, LOG_CAP, QUIVER, points_on_beast};
pub use world::{BOXED_GOODS, BOXED_ITEMS, StoreBin, Stored, tile_holds};
pub use world::{
    Band, HEALTH, HURT_AT, Loot, RAID_ANGER, RAID_CHANCE, RAID_GRACE, RAID_LOAD, RAID_MAX,
    RAID_MIN_ADULTS, RAID_SHARE, RAID_STANDING, RAID_STAY, RAID_WARNING_DAYS, RAID_WEALTH, Raider,
    RaiderId, SIEGE_MAX, SIEGE_MIN, SIEGE_MIN_ADULTS, SIGHT, STRIKE_TICKS, Siege, Way, compass,
};
pub use world::{
    BedsRow, DayCount, HISTORY_DAYS, MachinesRow, NeedsLog, NeedsReport, SeatsRow, StockRow,
    StoreRow, StoreTier, Trend, WaterRow, WorkshopRow,
};
pub use world::{Bond, Bonds, FRIEND_AT, MAX_BONDS, RIVAL_AT};
pub use world::{BookOffer, JOIN_ONE_IN, Relics, Stay, Strange, VISIT_DAYS};
pub use world::{CART_CAPACITY, Cart, CartInfo, LIFT_TICKS};
pub use world::{
    CAST_CHARGE, Charge, FOCUS_CHARGE, LEY_PERIOD, MAX_STRAIN, SAFE_STRAIN, Strain, TAINT_STRAIN,
    injury_percent, limit_blocks,
};
pub use world::{COIN_PERCENT, CUT_PERCENT, Mint, SEAT_COIN_PERCENT, TOWN_COIN_PERCENT};
pub use world::{CONQUER_DAYS, Kit, Mission};
pub use world::{
    CORRUPTED_AT, CURSE_PERIOD, CURSED_ONE_IN, Curse, CurseKind, LIFT_CASTS, MANY_CASTERS,
    MAX_CORRUPTION, Pressure, WARD_EASE, WARD_REACH, WASTING_AT, curse_of,
};
pub use world::{Captive, Sneak};
pub use world::{Crime, CrimeKind, Fate, JAIL_CHOICES, Jail, Verdict};
pub use world::{
    DISSOLVE_BELOW, FORM_MEMBERS, GUILD_DAYS, Guild, HALL_FAILED_MOOD, HALL_LEVELS, HALL_MET_MOOD,
    SKILLED_LEVEL,
};
pub use world::{DISTRICT_NAME_MAX, DISTRICT_SPARE_MAX, DistrictBeds};
pub use world::{DebugAction, DebugEvent};
pub use world::{
    FINE_PLACE_MOOD, FINE_ROOM, GLAD_EVERY_DAYS, GRAND_PLACE_MOOD, GRAND_ROOM, SPLENDID_ROOM, Worth,
};
pub use world::{FLOOD_WARNING, NEAR_MAGMA, StampPlan, StepCounts};
pub use world::{FORT_TIMEOUT, FORT_TREE_HOLDS, FortFit, FortHold, FortRun};
pub use world::{FRAYED_AT, Feelings, Mood, STRAINED_AT, STRESS_MAX, Thought, ThoughtKind};
pub use world::{
    FirstStar, GIVE_STANDING, REFUSE_STANDING, RING_DEMAND_DAYS, RingDemand, RingMark, RingWish,
    RingWord, WornStage,
};
pub use world::{Form, Source, Stuff, StuffDef, form_of, stuff_of};
pub use world::{
    HOSTILE_STANDING, PEACE_STANDING, REQUEST_DAYS, REQUEST_MET_STANDING, REQUEST_MISSED_STANDING,
};
pub use world::{LEGEND_START, lore_magic};
pub use world::{
    LIBRARY_CAP, NOTABLE_SCORE, READ_EVERY, READ_TICKS, REVEL_EVERY, REVEL_TICKS, Reading, Revel,
    Revelry, Show,
};
pub use world::{LastTrip, Remains};
pub use world::{Likeness, Pose, STATUE_REACH, Statue, statue_points};
pub use world::{MAX_ROLES, Role, RoleId};
pub use world::{MOST_PULL, Post, UNMANAGED_ORDERS, blurred};
pub use world::{ManEdit, Posting, SHIFT_TICKS, engine_posts};
pub use world::{Monster, MonsterAttack, MonsterBreed};
pub use world::{PutAway, Sets};
pub use world::{WRITE_QUEUE, WRITE_TICKS, WriteKind, WriteOrder, labor_name, write_needs};
pub use worldgen::Worldgen;
