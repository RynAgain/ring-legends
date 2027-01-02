use crate::{
    AnimalId, AnimalOrder, CitizenId, CropKind, FactionId, Furniture, Housing, ItemId, ItemKind,
    JobId, Link, MaterialId, MechKind, Need, PartyId, PersonId, Piece, Pos, Purpose, Quality,
    SettlementId, Species, Stamp, TreatyKind, VisitorKind, ZoneId, ZoneKind,
};

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum DigKind {
    /// Wall becomes floor.
    Floor,
    /// Wall or floor becomes an up/down stair.
    Stair,
    /// Wall or floor is removed, leaving open space. A wall directly below
    /// becomes a ramp, so the hole can be walked down into.
    Channel,
    /// Wall becomes a ramp up to the next level.
    Ramp,
    /// Stair or ramp is levelled back to floor.
    Remove,
    /// A built wall, floor, stair, ramp, workshop, furniture or mechanism is
    /// taken down and its material drops as goods. Natural rock is dug.
    Deconstruct,
}

impl DigKind {
    pub const ALL: [DigKind; 6] = [
        DigKind::Floor,
        DigKind::Stair,
        DigKind::Channel,
        DigKind::Ramp,
        DigKind::Remove,
        DigKind::Deconstruct,
    ];

    pub fn can_dig(self, shape: crate::Shape) -> bool {
        use crate::Shape::{Floor, Ramp, Stair, Wall};
        match self {
            DigKind::Floor | DigKind::Ramp => shape == Wall,
            DigKind::Stair | DigKind::Channel => matches!(shape, Wall | Floor),
            DigKind::Remove => matches!(shape, Stair | Ramp),
            DigKind::Deconstruct => matches!(shape, Wall | Floor | Stair | Ramp),
        }
    }
}

/// Job priority: 1 is done first, 7 last.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct Priority(u8);

impl Priority {
    pub const HIGHEST: Priority = Priority(1);
    pub const LOWEST: Priority = Priority(7);
    pub const DEFAULT: Priority = Priority(4);
    pub const LEVELS: usize = 7;

    /// Clamped into 1..=7.
    pub fn new(level: u8) -> Priority {
        Priority(level.clamp(Self::HIGHEST.0, Self::LOWEST.0))
    }

    pub fn level(self) -> u8 {
        self.0
    }

    /// 0 for the highest priority.
    pub fn index(self) -> usize {
        usize::from(self.0 - 1)
    }
}

impl Default for Priority {
    fn default() -> Priority {
        Priority::DEFAULT
    }
}

/// Kinds of work a citizen will take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Labors(u16);

impl Labors {
    pub const NONE: Labors = Labors(0);
    pub const MINING: Labors = Labors(1);
    pub const HAULING: Labors = Labors(1 << 1);
    pub const BUILDING: Labors = Labors(1 << 2);
    pub const CRAFTING: Labors = Labors(1 << 3);
    pub const WOODCUTTING: Labors = Labors(1 << 4);
    pub const HUNTING: Labors = Labors(1 << 5);
    pub const FARMING: Labors = Labors(1 << 6);
    pub const TAMING: Labors = Labors(1 << 7);
    /// Copying and writing books at a scriptorium.
    pub const WRITING: Labors = Labors(1 << 8);
    /// Forge, smelter and anvil work.
    pub const SMITHING: Labors = Labors(1 << 9);
    /// Tending the sick and hurt as a doctor.
    pub const MEDICINE: Labors = Labors(1 << 10);
    pub const ALL: Labors = Labors(0b111_1111_1111);

    pub fn contains(self, other: Labors) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn with(self, other: Labors) -> Labors {
        Labors(self.0 | other.0)
    }

    /// The labors in both.
    pub fn and(self, other: Labors) -> Labors {
        Labors(self.0 & other.0)
    }

    /// The labors open to someone of `age`: hauling and farming for older
    /// children, everything for adults (see 13).
    pub fn for_age(folk: crate::Folk, age: i32) -> Labors {
        match age {
            _ if age < folk.hauling_age() => Labors::NONE,
            _ if age < folk.farming_age() => Labors::HAULING,
            _ if age < folk.adult_age() => Labors::HAULING.with(Labors::FARMING),
            _ => Labors::ALL,
        }
    }

    /// What a new citizen of `age` starts with: nothing for a child, who
    /// is set to work by hand.
    pub fn starting(folk: crate::Folk, age: i32) -> Labors {
        if age < folk.adult_age() {
            Labors::NONE
        } else {
            Labors::default()
        }
    }

    /// `self` with each labor in `other` flipped.
    pub fn toggle(self, other: Labors) -> Labors {
        Labors(self.0 ^ other.0)
    }

    pub fn bits(self) -> u16 {
        self.0
    }
}

impl Default for Labors {
    /// Every labor but hunting, which would send citizens after any
    /// animal on the map.
    fn default() -> Labors {
        Labors::ALL.toggle(Labors::HUNTING)
    }
}

/// Which tiles in an area a designation takes.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Select {
    #[default]
    All,
    /// Only tiles known to be ore.
    Ore,
    /// Known ore, plus every known ore tile connected to it. Digging a vein
    /// tile designates the ore it uncovers, so the vein is followed out.
    Vein,
}

/// What a designation asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct DigOrder {
    pub kind: DigKind,
    pub priority: Priority,
    /// Planned but not yet to be worked. Activate it later.
    pub blueprint: bool,
    pub select: Select,
}

impl DigOrder {
    pub fn new(kind: DigKind) -> DigOrder {
        DigOrder {
            kind,
            priority: Priority::DEFAULT,
            blueprint: false,
            select: Select::All,
        }
    }

    pub fn priority(self, priority: Priority) -> DigOrder {
        DigOrder { priority, ..self }
    }

    pub fn blueprint(self, blueprint: bool) -> DigOrder {
        DigOrder { blueprint, ..self }
    }

    pub fn select(self, select: Select) -> DigOrder {
        DigOrder { select, ..self }
    }
}

/// Inclusive box of tiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Area {
    min: Pos,
    max: Pos,
}

impl Area {
    pub fn new(a: Pos, b: Pos) -> Area {
        Area {
            min: Pos::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z)),
            max: Pos::new(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z)),
        }
    }

    pub fn single(p: Pos) -> Area {
        Area { min: p, max: p }
    }

    pub fn min(self) -> Pos {
        self.min
    }

    pub fn max(self) -> Pos {
        self.max
    }

    pub fn contains(self, p: Pos) -> bool {
        (self.min.x..=self.max.x).contains(&p.x)
            && (self.min.y..=self.max.y).contains(&p.y)
            && (self.min.z..=self.max.z).contains(&p.z)
    }

    /// The part of this area inside a map of `size` tiles, if any.
    pub fn clamped(self, size: (i32, i32, i32)) -> Option<Area> {
        let min = Pos::new(self.min.x.max(0), self.min.y.max(0), self.min.z.max(0));
        let max = Pos::new(
            self.max.x.min(size.0 - 1),
            self.max.y.min(size.1 - 1),
            self.max.z.min(size.2 - 1),
        );
        (min.x <= max.x && min.y <= max.y && min.z <= max.z).then_some(Area { min, max })
    }

    /// Positions in z, then y, then x order.
    pub fn positions(self) -> impl Iterator<Item = Pos> {
        let Area { min, max } = self;
        (min.z..=max.z).flat_map(move |z| {
            (min.y..=max.y).flat_map(move |y| (min.x..=max.x).map(move |x| Pos::new(x, y, z)))
        })
    }
}

/// Everything a player (or a script, or a test) can do to the world.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Command {
    SpawnCitizen {
        at: Pos,
    },
    /// A citizen who is `person` from the register, if they live and are
    /// not one already.
    SpawnPerson {
        at: Pos,
        person: PersonId,
    },
    /// A citizen leaves to ask a town's faction for a treaty (see 15).
    SendEnvoy {
        citizen: CitizenId,
        town: SettlementId,
        treaty: TreatyKind,
    },
    /// A squad leaves for a town on a mission (see 14).
    SendMission {
        squad: u32,
        town: SettlementId,
        kind: crate::MissionKind,
    },
    /// The colony declares a realm Hostile (see 15).
    DeclareHostile {
        faction: FactionId,
    },
    /// The colony makes peace with a hostile realm.
    MakePeace {
        faction: FactionId,
    },
    /// The answer to the terms a realm at war offers.
    AnswerTerms {
        faction: FactionId,
        reply: crate::TermsReply,
    },
    /// The answer to a petition by a party waiting at the edge (see 15).
    AnswerPetition {
        party: PartyId,
        accept: bool,
    },
    /// The answer to an envoy who asks the colony for the First Star.
    AnswerRingDemand {
        give: bool,
    },
    /// Takes the book a visiting scholar offers at `index`, paying what
    /// is asked.
    TakeBook {
        index: u8,
    },
    /// A tame animal grazing around `at`, as embark stock.
    SpawnTame {
        at: Pos,
        species: Species,
    },
    /// Makes an item at `at`, as embark supplies or for testing.
    AddItem {
        at: Pos,
        kind: ItemKind,
        material: MaterialId,
    },
    Designate {
        area: Area,
        order: DigOrder,
    },
    CancelDesignation {
        area: Area,
    },
    SetPriority {
        area: Area,
        priority: Priority,
    },
    /// Turns designations into blueprints, or blueprints into live jobs.
    SetBlueprint {
        area: Area,
        blueprint: bool,
    },
    /// Marks walkable tiles as a floor stockpile, or clears them.
    SetStockpile {
        area: Area,
        on: bool,
    },
    SetLabors {
        citizen: CitizenId,
        labors: Labors,
    },
    /// The citizen picks up the First Star, wherever it lies free, and puts it on.
    PutOnRing {
        citizen: CitizenId,
    },
    /// The citizen puts on a magic ring or amulet lying free; each of its
    /// traits then works for them (see `world/charms.rs`).
    WearMagic {
        citizen: CitizenId,
        item: ItemId,
    },
    /// The citizen takes a magic item off and sets it down where they stand.
    RemoveMagic {
        citizen: CitizenId,
        item: ItemId,
    },
    /// The wearer takes the First Star off and sets it down. After weeks they
    /// refuse; see [`Command::ForceOffRing`].
    TakeOffRing {
        citizen: CitizenId,
    },
    /// The First Star is wrenched from a wearer who will not give it up. It
    /// shakes them, the more the longer it was worn.
    ForceOffRing {
        citizen: CitizenId,
    },
    /// Names a citizen to a post, taking them from any other post and
    /// the post from its holder.
    Appoint {
        post: crate::Post,
        citizen: CitizenId,
    },
    /// Empties a post.
    /// Refuses the noble's demand, taking what failing costs.
    RefuseDemand,
    /// Lets nobles ban exports, or stops them.
    AllowBans {
        on: bool,
    },
    /// Sets how hard the storyteller pushes.
    SetDifficulty {
        difficulty: crate::Difficulty,
    },
    /// Picks how far sieges may dig; none follows the difficulty.
    SetSiegeDig {
        mode: Option<crate::SiegeDig>,
    },
    /// Holds raids, sneaks and arrivals back, or lets them come.
    /// Sets how far the auto fort runs one part (0 off, 1 advise, 2 plan,
    /// 3 auto).
    SetAutoLevel {
        part: crate::AutoPart,
        level: u8,
    },
    /// Limits where a part may act; `None` lifts the limit.
    SetAutoArea {
        part: crate::AutoPart,
        area: Option<Area>,
    },
    SetAutoPreset {
        preset: crate::Preset,
    },
    /// Where the auto fort builds a kind of room.
    SetAutoFavour {
        room: crate::RoomFor,
        favour: crate::Favour,
    },
    /// Issues the commands of a pending item and drops it.
    AcceptPending {
        id: u32,
    },
    RejectPending {
        id: u32,
    },
    AcceptAllPending,
    /// Takes back an auto action, where it has an inverse.
    UndoAuto {
        id: u32,
    },
    PauseThreats {
        on: bool,
    },
    Dismiss {
        post: crate::Post,
    },
    /// Passes judgement on a crime whose culprit is named.
    Sentence {
        crime: u32,
        verdict: crate::Verdict,
    },
    /// Moves a lot of goods into or out of the offer to the caravan at
    /// the depot.
    TradeLot {
        side: crate::TradeSide,
        material: crate::MaterialId,
        add: bool,
    },
    /// Takes everything off the table.
    TradeClear,
    /// Swaps the goods when the offer is fair.
    TradeAccept,
    /// Marks a citizen to treat the hurt, or not.
    SetDoctor {
        citizen: CitizenId,
        on: bool,
    },
    /// Pours water onto the open tiles of the area (7 deep), or takes the
    /// water off them. It flows from there.
    PourWater {
        area: Area,
        on: bool,
    },
    /// Sets a cart on the track at `at`, or takes the one there away.
    PlaceCart {
        at: Pos,
        on: bool,
    },
    /// Lights the open tiles of the area, or puts the fires out.
    LightFire {
        area: Area,
        on: bool,
    },
    /// Raises the alert: civilians shelter in the burrow.
    RaiseAlert {
        shelter: u32,
    },
    /// Lifts the alert.
    ReleaseAlert,
    /// Picks the burrow the alert shelters civilians in.
    SetShelter {
        shelter: Option<u32>,
    },
    /// Sets what able adults do while raiders are about.
    SetAlertLevel {
        level: crate::world::AlertLevel,
    },
    /// Raises the alert on its own when a raid is seen, or stops.
    SetAlertAuto {
        on: bool,
    },
    /// Makes a new squad, up to ten.
    AddSquad,
    RemoveSquad {
        squad: u32,
    },
    RenameSquad {
        squad: u32,
        name: String,
    },
    /// Puts an adult in a squad, out of any other.
    JoinSquad {
        squad: u32,
        citizen: CitizenId,
    },
    LeaveSquad {
        citizen: CitizenId,
    },
    SetLoadout {
        squad: u32,
        slot: crate::world::Slot,
        want: crate::world::Want,
    },
    SetSchedule {
        squad: u32,
        schedule: crate::world::Schedule,
    },
    /// Orders the squad to kill a raider or move to a tile, or stands the
    /// order down.
    OrderSquad {
        squad: u32,
        order: Option<crate::world::Order>,
    },
    /// Orders the squad at a tile: to kill the raider there if one
    /// stands on it, else to move there.
    OrderAt {
        squad: u32,
        at: Pos,
    },
    /// Has the squad's members fetch and wear what the loadout lacks.
    EquipSquad {
        squad: u32,
    },
    /// Puts a tame animal in a squad, or takes it out.
    SquadAnimal {
        squad: u32,
        animal: crate::world::AnimalId,
        on: bool,
    },
    /// Makes a new, empty burrow.
    AddBurrow,
    /// Removes a burrow; its citizens are free again.
    RemoveBurrow {
        burrow: u32,
    },
    /// Adds the tiles of the area to a burrow, or takes them out.
    PaintBurrow {
        burrow: u32,
        area: Area,
        on: bool,
    },
    /// Names a burrow (its district).
    RenameBurrow {
        burrow: u32,
        name: String,
    },
    /// Housing rules for a burrow's citizens, or the colony's for `None`.
    SetBurrowHousing {
        burrow: u32,
        housing: Option<Housing>,
    },
    /// Beds a burrow wants beyond its citizens.
    SetBurrowSpare {
        burrow: u32,
        spare: u16,
    },
    /// Holds a citizen to a burrow, or frees them for `None`.
    AssignBurrow {
        citizen: CitizenId,
        burrow: Option<u32>,
    },
    /// Makes a role: a copy of `copy`, or an empty one.
    AddRole {
        copy: Option<crate::RoleId>,
    },
    /// Removes a role from the colony and from everyone who holds it.
    RemoveRole {
        role: crate::RoleId,
    },
    RenameRole {
        role: crate::RoleId,
        name: String,
    },
    /// How soon a role takes one labor, or `None` to leave it out. Every
    /// holder follows.
    SetRoleLabor {
        role: crate::RoleId,
        labor: Labors,
        priority: Option<Priority>,
    },
    SetRoleDoctor {
        role: crate::RoleId,
        on: bool,
    },
    /// Gives each citizen exactly these roles, first role first, and
    /// lifts the labors they set by hand.
    SetCitizenRoles {
        citizens: Vec<CitizenId>,
        roles: Vec<crate::RoleId>,
    },
    /// Adds a role to the end of each citizen's roles.
    AddCitizenRole {
        citizens: Vec<CitizenId>,
        role: crate::RoleId,
    },
    /// Holds each citizen to a burrow, or frees them for `None`.
    AssignBurrows {
        citizens: Vec<CitizenId>,
        burrow: Option<u32>,
    },
    /// Frees and unlocks the bedroom of each citizen.
    FreeBedrooms {
        citizens: Vec<CitizenId>,
    },
    /// How soon the citizen takes one labor (1 first, 7 last). Also turns
    /// the labor on, if they are old enough for it.
    SetLaborPriority {
        citizen: CitizenId,
        labor: Labors,
        priority: Priority,
    },
    /// Every layer of `stamp` with its anchor at `at`. Stockpile cells on
    /// tiles still to be dug become stockpile when the dig is done.
    /// Drops goods at `at`, or on the nearest tile that takes them, as
    /// embark supplies or for testing.
    AddGoods {
        at: Pos,
        material: MaterialId,
        amount: u16,
    },
    /// Puts furniture down at once, as embark furniture or for testing.
    PlaceFurniture {
        area: Area,
        furniture: Furniture,
    },
    /// A construction site on each free plain floor tile of the area.
    /// Builders bring stone or ore and put the piece together.
    /// [`Command::CancelDesignation`] removes sites.
    PlanFurniture {
        area: Area,
        furniture: Furniture,
    },
    /// Plans a wall of blocks on every free plain floor tile of the area.
    /// Builders bring the blocks and raise it.
    PlanWall {
        area: Area,
        /// The one material builders bring, or any.
        material: Option<MaterialId>,
    },
    /// Plans a new wall over each wall and a new floor over each floor of
    /// the area, made of what the builders bring. The old one is swapped
    /// out at once when the new material is at the tile, so a room stays
    /// sealed. The old material drops as goods.
    PlanReplace {
        area: Area,
        material: Option<MaterialId>,
    },
    /// Plans a floor of a block or wood on every open tile of the area that
    /// a wall holds up: over open air, or as a roof over a room. Builders
    /// bring the material, from a step when no floor is beside.
    PlanFloor {
        area: Area,
        material: Option<MaterialId>,
    },
    /// Levels the columns of the area to its own level: trees felled,
    /// rock above cut away, and what lies below built up, until each is
    /// floor with open air above. Blocked columns are left, and say why.
    Flatten {
        area: Area,
    },
    /// Joins every level of the area by stairs in each of its columns.
    /// The colony digs a stair where a tile is rock and builds one where
    /// it is floor or open air, bottom up.
    PlanStairwell {
        area: Area,
    },
    /// Turns each stair of the area into a ramp where open space is above
    /// it, and each ramp into a stair. Takes no material.
    SwapSlopes {
        area: Area,
    },
    /// Plans a ramp on every free floor tile of the
    /// area that has open space above it.
    PlanRamp {
        area: Area,
    },
    /// Puts a lever, bridge or spike trap down at once on every tile of
    /// the area it fits, for testing and embarking.
    PlaceMechanism {
        area: Area,
        kind: MechKind,
    },
    /// A construction site for a lever, bridge or spike trap on each tile
    /// of the area it fits. Builders bring a mechanism made at a
    /// stonecutter, and what else the piece takes.
    PlanMechanism {
        area: Area,
        kind: MechKind,
    },
    /// As `PlanMechanism`, with a door or hatch built of `material`
    /// only (none for any: planks or blocks first, metal last).
    PlanMechanismOf {
        area: Area,
        kind: MechKind,
        material: Option<MaterialId>,
    },
    /// Links the lever at `lever` to the bridge or trap at `target`, or
    /// cuts the link.
    LinkLever {
        lever: Pos,
        target: Pos,
        on: bool,
    },
    /// Links the lever, pressure plate or sensor at `source` to the
    /// bridge, trap or piston at `target`, or cuts the link.
    LinkSignal {
        source: Pos,
        target: Pos,
        on: bool,
    },
    /// Points the sensor at `at` at the stockpile or zone holding `watch`
    /// (None clears it) and sets the depth a water sensor trips at.
    SetSensor {
        at: Pos,
        watch: Option<Pos>,
        level: u8,
    },
    /// Sets whether the spike trap at `at` is rearmed by a citizen after it
    /// fires, or resets on its own.
    SetTrapReset {
        at: Pos,
        by_hand: bool,
    },
    /// Lets out what the cage trap at `at` holds: a beast goes free, tame
    /// or wild; a raider walks off.
    OpenCage {
        at: Pos,
        tame: bool,
    },
    /// Queues a pull of the lever at `lever`: the nearest free adult
    /// walks to it and throws it.
    PullLever {
        lever: Pos,
    },
    /// Shuts or opens the floodgate or grate at `at`, or locks or unlocks
    /// the door or hatch there.
    SetGate {
        at: Pos,
        shut: bool,
    },
    /// Sets the reach (1 to 3), facing (east, west, south, north) and
    /// safety of the piston wall at `at`, while it is drawn back.
    SetPiston {
        at: Pos,
        reach: u8,
        facing: u8,
        safety: bool,
    },
    /// Turns the ballista at `at` to its next side when `turn`, and holds
    /// or frees the fire of the engine.
    SetEngine {
        at: Pos,
        turn: bool,
        hold_fire: bool,
    },
    /// Puts `count` of recipe `recipe` at the back of the build queue of
    /// the workshop at `at`.
    QueueAdd {
        at: Pos,
        recipe: u8,
        count: u16,
    },
    /// Takes the build queue line at `index` out.
    QueueRemove {
        at: Pos,
        index: usize,
    },
    /// Moves the build queue line at `index` to `to`.
    QueueMove {
        at: Pos,
        index: usize,
        to: usize,
    },
    /// Sets the total of the build queue line at `index`; at or under
    /// what it has made, it ends.
    QueueSetCount {
        at: Pos,
        index: usize,
        count: u16,
    },
    /// Ends every build queue line of the workshop at `at`.
    QueueClear {
        at: Pos,
    },
    /// Plants a sapling, or a grown tree, on soil open to the sky with
    /// nothing on it.
    PlantTree {
        at: Pos,
        grown: bool,
    },
    /// Marks the farm plots of the area to be fertilized each season, or
    /// stops doing so.
    SetFertilize {
        area: Area,
        on: bool,
    },
    /// Orders soil spread on the bare rock floors of the area, or cancels
    /// the orders.
    SpreadSoil {
        area: Area,
        on: bool,
    },
    /// Sets every farmable floor tile of the area aside as a farm plot,
    /// or clears plots and their crops.
    SetFarm {
        area: Area,
        on: bool,
    },
    /// Chooses what the farm plot on `at` grows, or all the plots joined
    /// to it when `field` is set: one crop, on the plots whose light it
    /// suits, or `None` for the default of the light.
    SetPlotCrop {
        at: Pos,
        crop: Option<CropKind>,
        field: bool,
    },
    /// Puts a wild animal on a walkable tile.
    SpawnAnimal {
        at: Pos,
        species: Species,
    },
    /// Settlers who walk in together at the map edge, with provisions
    /// dropped where they arrive. Sent to reclaim a lost colony.
    SendSettlers {
        count: u16,
        provisions: Vec<(MaterialId, u16)>,
    },
    /// Gives the animals now in the area an order: wild ones to tame,
    /// tame ones to slaughter, or none.
    MarkAnimals {
        area: Area,
        order: Option<AnimalOrder>,
    },
    /// The citizen adopts the first free tame animal in the area that
    /// does not graze, as a pet that follows them. With no citizen, frees
    /// the pets in the area.
    AdoptPets {
        area: Area,
        citizen: Option<CitizenId>,
    },
    /// Marks the trees in the area for felling, or unmarks them.
    MarkTrees {
        area: Area,
        on: bool,
    },
    /// Adds the walkable tiles of the area to the Gather zone, where
    /// ripe berries and fallen fruit are gathered, or takes them out.
    SetGather {
        area: Area,
        on: bool,
    },
    /// Puts a wild plant on the map, as the ground of a site starts with.
    PlantWild {
        at: Pos,
        kind: crate::PlantKind,
        grown: bool,
    },
    /// Orders the blood in the area cleaned, or takes the order back.
    MarkGore {
        area: Area,
        on: bool,
    },
    /// Orders the stone in the area smoothed, or takes the order back.
    MarkSmooth {
        area: Area,
        on: bool,
    },
    /// Orders the stone in the area engraved, or takes the order back.
    MarkEngrave {
        area: Area,
        on: bool,
    },
    /// Sets a keep line of the workshop at `at`: how many units of
    /// `recipe`'s product the colony keeps. 0 removes the line; the other
    /// lines are left as they are.
    KeepSet {
        at: Pos,
        recipe: u8,
        keep: u16,
    },
    /// The citizen casts a spell they know: it takes charge and builds
    /// strain, then works on the tiles around them.
    Cast {
        citizen: CitizenId,
        spell: crate::SpellId,
    },
    /// Queues a book at the scriptorium at `at`. A copy takes its medium
    /// from the book it copies.
    WriteBook {
        at: Pos,
        kind: crate::WriteKind,
        medium: crate::Medium,
    },
    /// Ends the scriptorium's write orders.
    ClearWrites {
        at: Pos,
    },
    /// Lets the workshop at `at` take an ingredient, or stops it. Only
    /// inputs of the workshop's own recipes count.
    SetIngredient {
        at: Pos,
        material: MaterialId,
        allowed: bool,
    },
    /// Adds a citizen to the profile of the workshop at `at`, or takes
    /// them off. While the profile names anyone, only they work there.
    SetAllowed {
        at: Pos,
        citizen: CitizenId,
        allowed: bool,
    },
    /// Sets the crafting skill the workshop at `at` asks of its crafters,
    /// `min` to `max` (both 0 to 20; 20 as `max` is no cap).
    SetSkillRange {
        at: Pos,
        min: u8,
        max: u8,
    },
    /// Holds the input of the workshop at `at` to piles in the burrow it
    /// stands in, or lifts that.
    SetBurrowInput {
        at: Pos,
        on: bool,
    },
    /// Links the stockpile `tile` belongs to (its tiles joined side by
    /// side on that level) to the workshop at `at`, or unlinks it.
    LinkStockpile {
        at: Pos,
        tile: Pos,
        link: Link,
        on: bool,
    },
    /// Replaces the zones the area touches with one zone, or none.
    SetZone {
        area: Area,
        zone: Option<ZoneKind>,
    },
    /// Sets what the warehouse zone holding `at` takes (`None` is any
    /// goods) and its priority, 0 to 2.
    SetWarehouse {
        at: Pos,
        filter: Option<MaterialId>,
        priority: u8,
    },
    /// Gives the guildhall zone holding `at` to the guild of that labor
    /// slot, or to none. A labor with no guild is ignored.
    SetGuildhall {
        at: Pos,
        guild: Option<u8>,
    },
    /// Locks a bedroom to a citizen, who leaves any other bedroom. `None`
    /// frees it and hands it back to the housing policy.
    AssignBedroom {
        zone: ZoneId,
        citizen: Option<CitizenId>,
    },
    SetHousing {
        housing: Housing,
    },
    /// Holds citizens out of the housing policy (or lets them back in), so
    /// a bedroom freed for them is not handed straight back.
    SetNoHousing {
        citizens: Vec<CitizenId>,
        flag: bool,
    },
    /// Takes up the flagged moves of these citizens; an empty list takes
    /// them all.
    AcceptHousingMoves {
        citizens: Vec<CitizenId>,
    },
    /// Drops the flagged moves of these citizens, and does not flag the
    /// same move again; an empty list drops them all.
    DismissHousingMoves {
        citizens: Vec<CitizenId>,
    },
    PlaceStamp {
        stamp: Stamp,
        at: Pos,
        priority: Priority,
        blueprint: bool,
        /// Who gets the room if it is a bedroom or office.
        owner: Option<CitizenId>,
        /// The one material builders bring for its walls, floors and doors
        /// that can be made of it, or any.
        material: Option<MaterialId>,
    },
    /// Orders at idle workshops for the furniture waiting inside the
    /// area, which a placed stamp does by itself.
    MakeSiteItems {
        area: Area,
    },
    /// What the auto fort's Defence part has done: the way down it walled
    /// off, and the wall tiles that take metal before anything else.
    /// `on` false forgets them again.
    MarkDefence {
        closed: Vec<Pos>,
        metal: Vec<Pos>,
        on: bool,
    },
    /// Orders the next phase of the fort plan (`fortplan::plan`, by index)
    /// at the fit kept for this world. The first clears the slopes off the
    /// footprint; a later one waits for trees on its cells. Ignored unless
    /// it is the next phase.
    PlaceFortPhase {
        phase: u8,
    },
    /// Forgets the fort plan, so the auto fort's Layout pass has the ground
    /// again. Orders already given stay.
    ResetFortPlan,
    /// The same answer to every family that has asked to join.
    AnswerAllPetitions {
        accept: bool,
    },
    /// Assigns, releases or changes the group of a siege engine.
    ManEngine {
        at: Pos,
        edit: crate::ManEdit,
    },
    /// The player becomes this citizen, or nobody.
    Play {
        citizen: Option<CitizenId>,
    },
    /// Walks the citizen the player is to a tile near them.
    Walk {
        to: Pos,
    },
    /// The citizen the player is does this with what is at `at`.
    Do {
        at: Pos,
        deed: crate::Deed,
    },
    /// The citizen the player is goes on by themselves, with all they
    /// carry, until the player takes over again.
    LiveOn,
    /// Takes the thing in this slot in hand.
    HoldSlot {
        slot: u8,
    },
    /// The citizen the player is stops the work they are at.
    LetGo,
    /// [`Command::QueueAdd`] naming the exact material to use while there
    /// is some.
    QueueAddOf {
        at: Pos,
        recipe: u8,
        count: u16,
        stuff: MaterialId,
    },
    /// [`Command::KeepSet`] that also names the material, 0 for any.
    KeepSetOf {
        at: Pos,
        recipe: u8,
        keep: u16,
        stuff: MaterialId,
    },
    /// As `PlanFurniture`, `PlanStairwell`, `PlanRamp` and `PlanMechanism`,
    /// with builders bringing only `materials`.
    PlanPiece {
        area: Area,
        piece: crate::Piece,
        materials: crate::Picks,
    },
    /// Lets the automatic judge sentence solved crimes, or stops it.
    SetAutoJudge {
        on: bool,
    },
    /// The automatic judge's jail days for one rung: the first, second,
    /// third or later offence, from 0.
    SetJailDays {
        rung: u8,
        days: u8,
    },
    /// Refuses what the holder of `post` asks for.
    RefusePostDemand {
        post: crate::Post,
    },
    /// An action of the Debug panel. It marks the fort's save.
    Debug(crate::DebugAction),
    /// How many boxes or barrels the store joined to `at` holds.
    SetStoreBins {
        at: Pos,
        bin: crate::StoreBin,
        count: u16,
    },
    /// The citizen puts on plain jewellery lying free.
    WearJewel {
        citizen: CitizenId,
        item: ItemId,
    },
    /// The citizen takes plain jewellery off and sets it down where they
    /// stand.
    RemoveJewel {
        citizen: CitizenId,
        item: ItemId,
    },
    /// Lets the librarian ask for copies and translations, or stops them.
    SetLibraryOrders {
        on: bool,
    },
    /// Whether people write books of their own wish.
    SetOwnBooks {
        on: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Death {
    Need(Need),
    OldAge,
    /// Cut down by raiders.
    Slain,
    Fire,
    /// Bled out from an untreated wound.
    Bled,
    /// Under a piston wall.
    Crushed,
    /// Mauled by a giant wild animal.
    Mauled,
    /// Rotted away: an undead body at the end of its corruption, or a
    /// body wasted by it.
    Rotted,
    /// Beaten to death in a tantrum. A beating is not a raid, so it does
    /// not start the director's recovery window.
    Beaten,
    /// Worn out by ley strain: a caster's cast went wrong.
    Strained,
    /// Killed by the colony's own trap, whoever sprang it. No raider dealt
    /// the blow, so it does not start the director's recovery window.
    Trapped,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Event {
    /// The auto fort did something on its own.
    AutoDid {
        at: Option<Pos>,
        text: String,
    },
    CitizenSpawned {
        citizen: CitizenId,
        at: Pos,
    },
    SpawnRejected {
        at: Pos,
    },
    /// A dig let a lake or river in, and the orders next to it wait as plans.
    DigStruckWater {
        at: Pos,
    },
    /// Miners dug into a cavern layer (0 the shallowest) for the first time.
    CavernBroken {
        layer: u8,
        at: Pos,
    },
    AnimalSpawned {
        animal: AnimalId,
        at: Pos,
    },
    Planted {
        at: Pos,
        crop: CropKind,
    },
    Harvested {
        at: Pos,
        crop: CropKind,
        amount: u16,
    },
    /// A book left the colony.
    BookLost {
        book: crate::BookId,
        reason: crate::LossReason,
        at: Pos,
    },
    /// A tree or piece of furniture burnt away.
    BurntOut {
        at: Pos,
    },
    /// Fire broke out where nothing was burning; `at` is the first tile lit.
    FireStarted {
        at: Pos,
    },
    /// An animal died in flames.
    AnimalBurnt {
        species: Species,
        at: Pos,
    },
    AnimalKilled {
        species: Species,
        at: Pos,
        by: CitizenId,
    },
    AnimalTamed {
        species: Species,
        at: Pos,
        by: CitizenId,
    },
    /// An aggressive giant came within sight of the colony.
    GiantSeen {
        species: Species,
        at: Pos,
    },
    /// A tame animal starved.
    AnimalStarved {
        species: Species,
        at: Pos,
    },
    /// A tame animal had young.
    AnimalBorn {
        species: Species,
        at: Pos,
    },
    /// Wild animals wandered in from the edge of the map.
    AnimalsArrived {
        species: Species,
        at: Pos,
        count: u16,
    },
    JobAssigned {
        job: JobId,
        citizen: CitizenId,
    },
    JobAbandoned {
        job: JobId,
        citizen: CitizenId,
    },
    JobCancelled {
        job: JobId,
    },
    TileDug {
        at: Pos,
        material: MaterialId,
        kind: DigKind,
    },
    Hauled {
        to: Pos,
        material: MaterialId,
        amount: u16,
    },
    NeedMet {
        citizen: CitizenId,
        need: Need,
    },
    /// A citizen performed a dance, poem or music at a tavern. `form` is
    /// an index into the register's art forms and `score` runs 0 to 5.
    Performed {
        citizen: CitizenId,
        form: u16,
        audience: u8,
        score: u8,
    },
    /// A citizen ate or drank something they like. The mood stream reads it.
    Relished {
        citizen: CitizenId,
        material: MaterialId,
    },
    /// A citizen's stress broke and they smashed `broke`, if anything was near.
    Tantrum {
        citizen: CitizenId,
        at: Pos,
        broke: Option<Furniture>,
    },
    CitizenDied {
        citizen: CitizenId,
        at: Pos,
        cause: Death,
    },
    /// A baby or child taken in place of dying.
    CitizenSpiritedAway {
        citizen: CitizenId,
        at: Pos,
    },
    /// Two citizens became partners.
    Paired {
        a: CitizenId,
        b: CitizenId,
    },
    /// A child is on the way, due [`crate::PREGNANCY_TICKS`] from now.
    /// `father` is `None` for an elf who conceived alone.
    Conceived {
        mother: CitizenId,
        father: Option<CitizenId>,
    },
    CitizenBorn {
        citizen: CitizenId,
        mother: CitizenId,
        at: Pos,
    },
    /// The last citizen died.
    ColonyLost,
    SettlersArrived {
        at: Pos,
        count: u16,
    },
    /// No edge of the map could be walked onto.
    SettlersTurnedBack,
    BedroomAssigned {
        citizen: CitizenId,
        zone: ZoneId,
    },
    Built {
        at: Pos,
        piece: Piece,
    },
    /// A citizen threw the lever at `at`.
    /// A piston wall slid out, crushing `crushed` folk, or drew back.
    PistonMoved {
        at: Pos,
        crushed: u16,
    },
    LeverPulled {
        at: Pos,
    },
    /// A spike trap fired at `at`.
    TrapSprung {
        at: Pos,
    },
    /// A workshop finished an order and left its product on the bench.
    Crafted {
        at: Pos,
        material: MaterialId,
        amount: u16,
    },
    TreeFelled {
        at: Pos,
        wood: u16,
    },
    /// A workshop finished an item and left it on the bench.
    ItemMade {
        at: Pos,
        item: ItemId,
        kind: ItemKind,
        quality: Quality,
    },
    /// A hauler put an item down on a stockpile.
    ItemStored {
        item: ItemId,
        at: Pos,
    },
    /// A party left a town for the colony.
    PartySetOut {
        party: PartyId,
        purpose: Purpose,
        from: SettlementId,
        count: u16,
    },
    /// Migrants walked onto the map; each also has a `CitizenSpawned`.
    MigrantsArrived {
        from: SettlementId,
        at: Pos,
        count: u16,
    },
    /// Migrants reached the edge and wait for an answer.
    PetitionRaised {
        party: PartyId,
        from: SettlementId,
        count: u16,
        defectors: bool,
    },
    /// The player turned migrants away; they walk home.
    MigrantsTurnedAway {
        party: PartyId,
        from: SettlementId,
        count: u16,
    },
    /// Nobody answered the petition in time; the migrants walk home.
    PetitionLapsed {
        party: PartyId,
        from: SettlementId,
        count: u16,
    },
    /// An artifact of the lore reached the colony as an item.
    ArtifactArrived {
        artifact: u16,
        at: Pos,
        how: crate::Arrival,
    },
    /// A craftsman fell into a strange mood and asks for material.
    InspirationStruck {
        citizen: CitizenId,
    },
    /// A strange mood ended, with a masterwork made or without.
    InspirationPassed {
        citizen: CitizenId,
        artifact: Option<u16>,
    },
    /// Guests were let in and lodge at the tavern.
    VisitStarted {
        from: SettlementId,
        kind: VisitorKind,
        count: u16,
    },
    /// Guests were turned away or let the wait run out and walk home.
    VisitTurnedAway {
        from: SettlementId,
        kind: VisitorKind,
        count: u16,
    },
    /// The stay is over and the guests walk home.
    VisitEnded {
        from: SettlementId,
        kind: VisitorKind,
        count: u16,
    },
    /// A party found no edge to walk onto and went home.
    PartyTurnedBack {
        party: PartyId,
    },
    /// Migrants found the colony under raid, passed it by and walked on
    /// to another town of their own faction.
    MigrantsPassedBy {
        party: PartyId,
        from: SettlementId,
        to: SettlementId,
        count: u16,
    },
    /// A faction's ruler died and the heir took over the same day.
    RulerSucceeded {
        faction: FactionId,
        old: PersonId,
        new: PersonId,
    },
    /// A party reached the town it set out from, or the one it passed on to.
    PartyHome {
        party: PartyId,
        from: SettlementId,
    },
    DefectorsArrived {
        from: SettlementId,
        at: Pos,
        count: u16,
    },
    DefectorsSettled {
        from: SettlementId,
        town: SettlementId,
        count: u16,
    },
    /// Defectors not taken in at the edge went looking elsewhere.
    DefectorsMovedOn {
        from: SettlementId,
        count: u16,
    },
    /// An envoy walked back onto the map with the town's answer. The
    /// envoy is a citizen again, with their own `CitizenSpawned`.
    EnvoyReturned {
        from: SettlementId,
        kind: TreatyKind,
        agreed: bool,
        at: Pos,
    },
    /// A caravan left its goods at the map edge.
    /// A squad on a mission fought at the town.
    MissionFought {
        party: PartyId,
        town: SettlementId,
        kind: crate::MissionKind,
        won: bool,
        fallen: u8,
    },
    /// A squad walked back onto the map; each also has a `CitizenSpawned`.
    MissionReturned {
        town: SettlementId,
        kind: crate::MissionKind,
        won: bool,
        fallen: u8,
        at: Pos,
    },
    /// An envoy on the way to the edge lost their way and stays.
    EnvoyStopped {
        citizen: CitizenId,
        town: SettlementId,
    },
    CaravanArrived {
        from: SettlementId,
        at: Pos,
    },
    /// A caravan reached the depot and waits to trade.
    CaravanAtDepot {
        from: SettlementId,
        at: Pos,
    },
    /// A caravan left the depot for home.
    CaravanLeft {
        from: SettlementId,
    },
    /// Goods changed hands with a caravan.
    Traded {
        from: SettlementId,
    },
    /// A caravan found no broker to trade with and left its goods.
    CaravanTurnedAway {
        from: SettlementId,
        at: Pos,
    },
    /// The colony rose to a higher rank.
    RankRose {
        rank: crate::Rank,
    },
    /// A noble reached the colony and took the noble post.
    NobleArrived {
        citizen: CitizenId,
    },
    /// The ruler of the realm came to live in the colony.
    MonarchArrived {
        citizen: CitizenId,
    },
    /// Skilled citizens of a labor formed a guild.
    GuildFormed {
        labor: u8,
    },
    /// A guild lost its members and fell apart.
    GuildDisbanded {
        labor: u8,
    },
    /// The guild got its hall.
    GuildHallMet {
        labor: u8,
    },
    /// The guild's hall demand ran out unmet.
    GuildDemandFailed {
        labor: u8,
    },
    /// The noble asked something of the colony.
    DemandMade {
        ask: crate::Ask,
        realm: FactionId,
    },
    DemandMet {
        ask: crate::Ask,
    },
    DemandFailed {
        ask: crate::Ask,
    },
    /// The holder of a post asked something of the colony.
    PostDemandMade {
        post: crate::Post,
        ask: crate::Ask,
    },
    PostDemandMet {
        post: crate::Post,
        ask: crate::Ask,
    },
    PostDemandFailed {
        post: crate::Post,
        ask: crate::Ask,
    },
    /// A citizen broke the peace. The culprit is not told until solved.
    CrimeCommitted {
        crime: u32,
        kind: crate::CrimeKind,
        at: Pos,
    },
    /// The sheriff named the culprit.
    CrimeSolved {
        crime: u32,
        culprit: CitizenId,
    },
    /// The player passed judgement.
    Sentenced {
        crime: u32,
        verdict: crate::Verdict,
    },
    /// A prisoner served their days.
    Released {
        citizen: CitizenId,
    },
    /// The citizens chose a leader, who gave up `gave_up` for it.
    LeaderElected {
        citizen: CitizenId,
        votes: u16,
        gave_up: Option<crate::Post>,
    },
    /// A post's holder died or left, so the post is empty.
    PostEmpty {
        post: crate::Post,
    },
    /// An envoy came to ask for the First Star.
    RingDemanded {
        realm: crate::FactionId,
        from: crate::SettlementId,
    },
    /// Word reached the colony of a deed in a town it knows, the entry
    /// being its place in the history.
    WorldNews {
        entry: u32,
    },
    /// A treaty ran out.
    TreatyEnded {
        faction: FactionId,
        kind: TreatyKind,
    },
    /// A realm went to war with the colony.
    WarBegun {
        faction: FactionId,
    },
    /// A realm at war offers tribute to end it.
    TermsOffered {
        faction: FactionId,
        tribute: u32,
    },
    /// A war ended, by peace or by dying away.
    WarEnded {
        faction: FactionId,
    },
    /// The colony's realm sent its army against a realm at war with it.
    ReliefCame {
        faction: FactionId,
    },
    /// A town with a trade treaty asked for goods.
    ExportAsked {
        town: SettlementId,
    },
    /// A trade met the town's request.
    ExportMet {
        town: SettlementId,
    },
    /// The town's request ran out unmet.
    ExportMissed {
        town: SettlementId,
    },
    /// A raid from `from` is within a few days of the colony.
    RaidSeen {
        party: PartyId,
        from: SettlementId,
        count: u16,
        days: u32,
    },
    /// Raiders walked onto the map; the colony is under attack.
    RaidArrived {
        from: SettlementId,
        at: Pos,
        count: u16,
    },
    /// A sneaking band was seen, or an ambush sprang.
    SneakSeen {
        from: SettlementId,
        at: Pos,
        threat: crate::Threat,
        count: u16,
    },
    /// Snatchers carried a child off.
    ChildTaken {
        person: crate::PersonId,
        from: SettlementId,
        at: Pos,
    },
    /// A siege army has a new way of getting in: digging toward `aim`,
    /// laying ladders or waiting to starve the colony out.
    SiegePlan {
        from: SettlementId,
        way: crate::Way,
        at: Pos,
        aim: Pos,
    },
    /// Too many raiders fell, so the rest broke and ran.
    RaidFled {
        from: SettlementId,
    },
    /// The last raider left the map, or died on it.
    RaidLeft {
        from: SettlementId,
        survivors: u16,
        loot: u32,
    },
    /// Surviving raiders reached the town they set out from.
    RaidHome {
        party: PartyId,
        from: SettlementId,
        survivors: u16,
        loot: u32,
    },
    /// A raider was killed on the map.
    RaiderSlain {
        at: Pos,
    },
    /// A megabeast walked onto the map.
    BeastComes {
        at: Pos,
    },
    /// A forgotten beast woke in the deepest cavern opened.
    ForgottenBeast {
        at: Pos,
    },
    /// Miners broke into the deep realm and something came up.
    DeepStirs {
        at: Pos,
    },
    /// A monster was killed on the map.
    MonsterSlain {
        at: Pos,
    },
    /// Somebody finished a book of their own wish.
    OwnBookWritten {
        citizen: CitizenId,
        book: crate::BookId,
        at: Pos,
    },
    /// A beast or giant killed raiders.
    BeastKilledRaiders {
        by: String,
        folk: crate::Folk,
        from: SettlementId,
        count: u16,
        at: Pos,
    },
    /// A beast or giant killed a tame animal.
    BeastKilledAnimal {
        by: String,
        species: Species,
        at: Pos,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn area_normalises_and_clamps() {
        let area = Area::new(Pos::new(5, -2, 3), Pos::new(-1, 4, 3));
        assert_eq!(area.min(), Pos::new(-1, -2, 3));
        let clamped = area.clamped((4, 4, 4)).unwrap();
        assert_eq!(clamped.min(), Pos::new(0, 0, 3));
        assert_eq!(clamped.max(), Pos::new(3, 3, 3));
        assert_eq!(clamped.positions().count(), 16);
        assert_eq!(Area::single(Pos::new(9, 9, 9)).clamped((4, 4, 4)), None);
    }

    /// Saves hold commands by number: waiting orders and the auto fort's
    /// undo. A new command goes last, or older saves give other orders.
    #[test]
    fn commands_keep_their_numbers_in_saves() {
        for (command, number) in [
            (Command::AnswerRingDemand { give: true }, 8),
            (Command::ResetFortPlan, 142),
            (Command::AnswerAllPetitions { accept: true }, 143),
            (
                Command::RefusePostDemand {
                    post: crate::Post::Leader,
                },
                156,
            ),
            (
                Command::SetStoreBins {
                    at: Pos::default(),
                    bin: crate::StoreBin::Barrel,
                    count: 2,
                },
                158,
            ),
        ] {
            let bytes = postcard::to_extend(&command, Vec::new()).unwrap();
            let (read, _): (u32, _) = postcard::take_from_bytes(&bytes).unwrap();
            assert_eq!(read, number, "{command:?}");
        }
    }

    #[test]
    fn priority_clamps_to_seven_levels() {
        assert_eq!(Priority::new(0), Priority::HIGHEST);
        assert_eq!(Priority::new(9), Priority::LOWEST);
        assert_eq!(Priority::new(3).index(), 2);
        assert_eq!(Priority::LOWEST.index(), Priority::LEVELS - 1);
    }

    #[test]
    fn labors_open_with_age_by_the_folk() {
        for folk in [
            crate::Folk::Men,
            crate::Folk::Dwarf,
            crate::Folk::Elf,
            crate::Folk::Orc,
        ] {
            let (h, f, a) = (folk.hauling_age(), folk.farming_age(), folk.adult_age());
            assert_eq!(Labors::for_age(folk, h - 1), Labors::NONE);
            assert_eq!(Labors::for_age(folk, h), Labors::HAULING);
            assert_eq!(Labors::for_age(folk, f - 1), Labors::HAULING);
            assert_eq!(
                Labors::for_age(folk, f),
                Labors::HAULING.with(Labors::FARMING)
            );
            assert_eq!(
                Labors::for_age(folk, a - 1),
                Labors::HAULING.with(Labors::FARMING)
            );
            assert_eq!(Labors::for_age(folk, a), Labors::ALL);
            assert_eq!(Labors::starting(folk, a - 1), Labors::NONE);
            assert_eq!(Labors::starting(folk, a), Labors::default());
        }
    }
}
