//! What the player has open and picked: the [`View`] and its rules.

use super::*;

#[derive(Resource)]
pub(crate) struct View {
    /// The key list is open.
    pub(crate) help: bool,
    /// A tile for the camera to centre on next frame.
    pub(crate) look_at: Option<Pos>,
    pub(crate) z: i32,
    /// Open air shows the first level below it, darker the further down
    /// (2.5D view).
    pub(crate) deep: bool,
    /// The map is seen from a corner as blocks (isometric view).
    pub(crate) iso: bool,
    /// Quarter turns of the isometric view.
    pub(crate) rot: u8,
    /// The tile the pointer shows in the isometric view, at the level it
    /// stands on, where that is not the viewed level.
    pub(crate) seen: Option<Pos>,
    /// The tint over the viewed level.
    pub(crate) overlay: overlay::Overlay,
    pub(crate) tool: Tool,
    pub(crate) hover: Option<Pos>,
    pub(crate) drag_start: Option<Pos>,
    /// Levels above and below the dragged one the stairwell tool joins.
    pub(crate) well_up: u8,
    pub(crate) well_down: u8,
    pub(crate) selected: Option<CitizenId>,
    /// Whose eyes the player is looking through, if anyone's.
    pub(crate) first_person: Option<CitizenId>,
    /// The camera keeps on the selected citizen.
    pub(crate) follow: bool,
    pub(crate) pointer_on_ui: bool,
    pub(crate) priority: Priority,
    pub(crate) select: Select,
    pub(crate) blueprint: bool,
    /// The material asked of the piece in hand.
    pub(crate) choice: Choice,
    /// The material asked of stamps and of filling an area; none is any.
    pub(crate) stamp_material: Option<sim::MaterialId>,
    /// Drags paint tile by tile instead of marking a box.
    pub(crate) brush: bool,
    /// Last tile the brush touched while the button is held.
    pub(crate) painted: Option<Pos>,
    /// The burrow the burrow tools paint and the panel shows.
    pub(crate) burrow: Option<u32>,
    /// The auto fort part whose area the next drag sets.
    pub(crate) auto_part: Option<sim::AutoPart>,
    /// The squad the squads panel shows.
    pub(crate) squad: Option<usize>,
    /// The roles panel: the role shown, and the bulk set.
    pub(crate) roles: roles::State,
    /// What is picked in the missions panel.
    pub(crate) mission: missions::Draft,
    /// The post the posts panel appoints to.
    pub(crate) post: Option<Post>,
    /// The crime the justice panel shows.
    pub(crate) crime: Option<u32>,
    pub(crate) editing: Option<Field>,
    pub(crate) typed: String,
    /// Text entry used this frame's keys, so hotkeys ignore them.
    pub(crate) keys_taken: bool,
    /// Camera scale: world units per screen pixel.
    pub(crate) zoom: f32,
    pub(crate) zoom_request: Option<f32>,
    /// Wheel notches of zoom waiting for the camera, from the buttons.
    pub(crate) zoom_notches: f32,
    /// How a notch of zoom feels, kept for the player.
    pub(crate) feel: feel::Feel,
    /// The live key for each row of [`KEYS`].
    pub(crate) binds: Vec<Bind>,
    /// The row of `binds` waiting for its new key.
    pub(crate) rebinding: Option<usize>,
    /// The settings panel shows the key list.
    pub(crate) keys_page: bool,
    /// Where `feel` is kept; none in tests.
    pub(crate) feel_dir: Option<std::path::PathBuf>,
    pub(crate) stamps: Vec<Stamp>,
    /// Repeats of hand placements, and the stamp offered for them.
    pub(crate) suggest: suggest::Suggest,
    /// Index of the current stamp in `stamps`.
    pub(crate) stamp: usize,
    /// The box and copies of the fill-area tool.
    pub(crate) fill: stamps::Fill,
    /// The fix the player is looking at, until Accept or Cancel.
    pub(crate) fix: Option<planner::FixPreview>,
    /// The fort plan buttons' preview fit and what stands in the way.
    pub(crate) fort: crate::fort::FortUi,
    /// A stamp's placements held back until the player says who gets its room.
    pub(crate) pending: Option<stamps::Pending>,
    /// The Needs row to mark, from the Fix a click came from.
    pub(crate) fix_row: Option<alerts::FixKind>,
    /// Result of the last capture, shown until the tool changes.
    pub(crate) status: Option<String>,
    /// The marks and plans Undo takes back.
    pub(crate) undo: undo::Undo,
    /// The workshop or bedroom whose page the side panel shows.
    pub(crate) site_page: Option<hud::SitePage>,
    /// The stockpile tile clicked to open a room's page; the page shows
    /// the boxes and barrels of its store.
    pub(crate) store_at: Option<Pos>,
    /// The machine seat whose list of citizens is open.
    pub(crate) engine_pick: Option<(Pos, u8)>,
    /// The tab of the citizen inspector, and of a workshop's page.
    pub(crate) card_tab: ui::inspector::CardTab,
    pub(crate) shop_tab: ui::inspector::ShopTab,
    /// Stockpiles clicked on the map are linked to the open workshop.
    pub(crate) linking: Option<Link>,
    /// What new books at a scriptorium are written on.
    pub(crate) write_medium: sim::Medium,
    /// The workshop page lists every crafter to allow.
    pub(crate) choose_workers: bool,
    /// The metal a forge order will name, none for any.
    pub(crate) order_metals: std::collections::BTreeMap<usize, sim::MaterialId>,
    pub(crate) order_kinds: pages::OrderKinds,
    /// The next bridge or trap clicked is linked to the lever on the page.
    pub(crate) lever_link: bool,
    /// Category whose tools the toolbar shows.
    pub(crate) category: Option<Category>,
    /// The menu (Save, Load, Settings, Help) is open.
    pub(crate) menu: bool,
    /// The workshops past the first few show in the Build tray.
    pub(crate) more_shops: bool,
    /// The group the Build tray is narrowed to; none shows every group.
    pub(crate) build_group: Option<BuildGroup>,
    /// What the Build tray is narrowed to by name.
    pub(crate) build_find: String,
    /// Debug details show in the hover box and citizen card.
    pub(crate) debug: bool,
    /// What the Debug panel has picked.
    pub(crate) cheats: crate::panels::debug::State,
    pub(crate) panel: Option<Panel>,
    /// Where the reader of the history panel is.
    pub(crate) legends: legends::State,
    /// The Needs panel's last read of the world.
    pub(crate) needs: Option<planner::Snapshot>,
    /// Citizen lists put those needing attention first.
    pub(crate) attention_sort: bool,
    /// What the citizen list is narrowed to, by name or what they do.
    pub(crate) citizen_filter: String,
    /// The Units panel's group, find text and the unit the camera is on.
    pub(crate) units: units::State,
    /// The news filter drawer is open.
    pub(crate) news_filters: bool,
    /// What the key help is narrowed to.
    pub(crate) help_filter: String,
    /// The page open in the world panel; none shows the list.
    pub(crate) world_page: Option<hud::WorldPage>,
    /// The treaty an envoy is sent to ask for.
    pub(crate) offer: TreatyKind,
    /// The citizen picked to go as envoy.
    pub(crate) envoy: Option<CitizenId>,
    /// Whether the combat log in the alert stack is open.
    pub(crate) combat_log_open: bool,
    /// The tab each hub was last on.
    pub(crate) last_tab: [Panel; 3],
}

/// Whether a chest or wardrobe stands at `at`.
fn holds_own(world: &World, at: Pos) -> bool {
    matches!(
        world.furniture().get(&at),
        Some(Furniture::Chest | Furniture::Wardrobe)
    )
}

impl View {
    pub(crate) fn order(&self, kind: DigKind) -> DigOrder {
        DigOrder::new(kind)
            .priority(self.priority)
            .blueprint(self.blueprint)
            .select(self.select)
    }

    /// The dragged area stretched by the levels set for the stairwell.
    pub(crate) fn well_area(&self, area: Area) -> Area {
        let (lo, hi) = (area.min(), area.max());
        Area::new(
            lo.offset(0, 0, -i32::from(self.well_down)),
            hi.offset(0, 0, i32::from(self.well_up)),
        )
    }

    /// What is asked of `tool`: any unless it is the piece the choice was
    /// made for.
    pub(crate) fn picks_for(&self, tool: Tool) -> sim::Picks {
        match tool {
            Tool::Stamp | Tool::FillArea => self.stamp_material.into(),
            _ if self.choice.tool == Some(choice_key(tool)) => {
                let [first, second] = self.choice.picks;
                sim::Picks::new(first, second)
            }
            _ => sim::Picks::Any,
        }
    }

    /// The one material asked of `tool`, for a piece of one part.
    pub(crate) fn material_for(&self, tool: Tool) -> Option<sim::MaterialId> {
        self.picks_for(tool).iter().next()
    }

    /// A piece was picked to build: it starts at any, and asks if it is
    /// made of raw material.
    fn pick_anew(&mut self) {
        if !matches!(self.tool, Tool::Build(_) | Tool::Replace) {
            return;
        }
        self.choice = Choice {
            tool: Some(choice_key(self.tool)),
            ..Choice::default()
        };
        if !parts(self.tool).is_empty() {
            self.open_materials();
        }
    }

    fn open_materials(&mut self) {
        self.choice.answered = [false; 2];
        self.panel = Some(Panel::Materials);
        self.world_page = None;
        self.site_page = None;
    }

    /// Takes a click on the material page: `part` is set for the Any of
    /// one part of a piece of two. The page closes once each part has had
    /// its click.
    fn choose(&mut self, part: Option<u8>, material: Option<sim::MaterialId>) {
        let parts = parts(self.tool);
        if matches!(self.tool, Tool::Stamp | Tool::FillArea) {
            self.stamp_material = material;
        } else if !parts.is_empty() {
            if self.choice.tool != Some(choice_key(self.tool)) {
                self.choice = Choice {
                    tool: Some(choice_key(self.tool)),
                    ..Choice::default()
                };
            }
            let part = part.map(usize::from).or_else(|| {
                let class = sim::material::class(material?);
                parts.iter().position(|p| p.materials.contains(&class))
            });
            match part {
                Some(i) if i < parts.len() => {
                    self.choice.picks[i] = material;
                    self.choice.answered[i] = true;
                }
                _ => {
                    self.choice.picks = [None; 2];
                    self.choice.answered = [true; 2];
                }
            }
            if !self.choice.answered[..parts.len()].iter().all(|&a| a) {
                return;
            }
        }
        if self.panel == Some(Panel::Materials) {
            self.panel = None;
        }
    }

    /// `any`, or the order that carries the materials asked for.
    fn picked(&self, area: Area, piece: Piece, any: Command) -> Command {
        match self.picks_for(self.tool) {
            sim::Picks::Any => any,
            materials => Command::PlanPiece {
                area,
                piece,
                materials,
            },
        }
    }

    /// What the current tool does to `area`, if anything.
    #[cfg(test)]
    pub(crate) fn command(&self, area: Area) -> Option<Command> {
        self.command_in(None, area)
    }

    /// As `command`, with the world for tools that need it.
    pub(crate) fn command_in(&self, world: Option<&World>, area: Area) -> Option<Command> {
        Some(match self.tool {
            Tool::Dig(kind) => Command::Designate {
                area,
                order: self.order(kind),
            },
            Tool::Cancel => Command::CancelDesignation { area },
            Tool::Prioritize => Command::SetPriority {
                area,
                priority: self.priority,
            },
            Tool::Activate => Command::SetBlueprint {
                area,
                blueprint: false,
            },
            Tool::Stockpile(on) => Command::SetStockpile { area, on },
            Tool::Build(piece @ Piece::Furniture(furniture)) => {
                self.picked(area, piece, Command::PlanFurniture { area, furniture })
            }
            Tool::Build(Piece::Wall) => Command::PlanWall {
                area,
                material: self.material_for(self.tool),
            },
            Tool::Build(Piece::Floor) => Command::PlanFloor {
                area,
                material: self.material_for(self.tool),
            },
            Tool::Build(Piece::Stair) => {
                let area = self.well_area(area);
                self.picked(area, Piece::Stair, Command::PlanStairwell { area })
            }
            Tool::Flatten => Command::Flatten { area },
            Tool::Convert => Command::SwapSlopes { area },
            Tool::Replace => Command::PlanReplace {
                area,
                material: self.material_for(self.tool),
            },
            Tool::Build(Piece::Ramp) => self.picked(area, Piece::Ramp, Command::PlanRamp { area }),
            Tool::Build(Piece::Mechanism(kind @ (MechKind::Door | MechKind::Hatch))) => {
                match self.material_for(self.tool) {
                    Some(material) => Command::PlanMechanismOf {
                        area,
                        kind,
                        material: Some(material),
                    },
                    None => Command::PlanMechanism { area, kind },
                }
            }
            Tool::Build(piece @ Piece::Mechanism(kind)) => {
                self.picked(area, piece, Command::PlanMechanism { area, kind })
            }
            Tool::Zone(zone) => Command::SetZone { area, zone },
            Tool::Fell(on) => Command::MarkTrees { area, on },
            Tool::Gather(on) => Command::SetGather { area, on },
            Tool::Clean(on) => Command::MarkGore { area, on },
            Tool::Engrave(on) => Command::MarkEngrave { area, on },
            Tool::Smooth(on) => Command::MarkSmooth { area, on },
            Tool::Farm(on) => Command::SetFarm { area, on },
            Tool::Fertilize(on) => Command::SetFertilize { area, on },
            Tool::Soil(on) => Command::SpreadSoil { area, on },
            Tool::Animals(order) => Command::MarkAnimals { area, order },
            Tool::Adopt(on) => Command::AdoptPets {
                area,
                citizen: if on { Some(self.selected?) } else { None },
            },
            Tool::Squad(aim) => {
                let (squad, at) = (squads::current(world?, self.squad)? as u32, area.min());
                match aim {
                    squads::Aim::Order => Command::OrderAt { squad, at },
                    squads::Aim::Station => Command::SetSchedule {
                        squad,
                        schedule: sim::Schedule::Station(at),
                    },
                }
            }
            Tool::Burrow(on) => Command::PaintBurrow {
                burrow: self.burrow?,
                area,
                on,
            },
            Tool::Water(on) => Command::PourWater { area, on },
            Tool::Fire(on) => Command::LightFire { area, on },
            Tool::Cart(on) => Command::PlaceCart { at: area.min(), on },
            Tool::Debug(tool) => tool.command(area),
            Tool::AutoArea => Command::SetAutoArea {
                part: self.auto_part?,
                area: Some(area),
            },
            Tool::Select | Tool::Capture | Tool::Stamp | Tool::FillArea => return None,
        })
    }

    /// Adult citizens who could go as envoy, in the order they arrived.
    pub(crate) fn adults(world: &World) -> Vec<CitizenId> {
        world
            .citizens()
            .iter()
            .filter(|&(id, _)| world.stage_of(id) == sim::LifeStage::Adult)
            .map(|(id, _)| id)
            .collect()
    }

    /// The citizen who would go: the one picked, else the one selected,
    /// else the first adult.
    pub(crate) fn picked_envoy(&self, world: &World) -> Option<CitizenId> {
        let adults = Self::adults(world);
        [self.envoy, self.selected]
            .into_iter()
            .flatten()
            .find(|c| adults.contains(c))
            .or_else(|| adults.first().copied())
    }

    /// Writes the zoom settings where the player keeps them.
    pub(crate) fn keep_feel(&self) {
        if let Some(dir) = &self.feel_dir {
            let _ = self.feel.save(dir);
        }
    }

    /// Writes the key changes where the player keeps them.
    pub(crate) fn keep_keys(&self) {
        if let Some(dir) = &self.feel_dir {
            let _ = keys::save(dir, &self.binds);
        }
    }

    pub(crate) fn step_level(&mut self, step: i32, levels: i32) {
        self.z = (self.z + step).clamp(0, levels - 1);
    }

    pub(crate) fn act(&mut self, action: Action) {
        let before = self.tool;
        self.apply(action);
        if self.tool != before && self.panel == Some(Panel::Materials) && !has_choice(self.tool) {
            self.panel = None;
        }
        if self.tool != before && !matches!(action, Action::Category(_)) {
            self.category = self.tool.home(self.category);
        }
    }

    pub(crate) fn apply(&mut self, action: Action) {
        match action {
            Action::Tool(tool) => {
                let before = choice_key(self.tool);
                self.tool = match (self.tool, tool) {
                    (Tool::Zone(kind), Tool::Zone(_)) => Tool::Zone(Tool::next_zone(kind)),
                    (Tool::Build(Piece::Furniture(Furniture::Belt(d))), Tool::Build(_))
                        if tool == BELT_TOOL =>
                    {
                        Tool::Build(Piece::Furniture(Furniture::Belt((d + 1) % 4)))
                    }
                    (Tool::Build(piece), Tool::Build(_)) => Tool::Build(Tool::next_piece(piece)),
                    (Tool::Cart(on), Tool::Cart(_)) => Tool::Cart(!on),
                    (Tool::Fell(on), Tool::Fell(_)) => Tool::Fell(!on),
                    (Tool::Gather(on), Tool::Gather(_)) => Tool::Gather(!on),
                    (Tool::Clean(on), Tool::Clean(_)) => Tool::Clean(!on),
                    (Tool::Engrave(on), Tool::Engrave(_)) => Tool::Engrave(!on),
                    (Tool::Smooth(on), Tool::Smooth(_)) => Tool::Smooth(!on),
                    (Tool::Farm(on), Tool::Farm(_)) => Tool::Farm(!on),
                    (Tool::Fertilize(on), Tool::Fertilize(_)) => Tool::Fertilize(!on),
                    (Tool::Soil(on), Tool::Soil(_)) => Tool::Soil(!on),
                    (Tool::Adopt(on), Tool::Adopt(_)) => Tool::Adopt(!on),
                    (Tool::Animals(order), Tool::Animals(_)) => Tool::Animals(match order {
                        Some(AnimalOrder::Tame) => Some(AnimalOrder::Slaughter),
                        Some(AnimalOrder::Slaughter) => None,
                        None => Some(AnimalOrder::Tame),
                    }),
                    _ => tool,
                };
                self.drag_start = None;
                self.status = None;
                if choice_key(self.tool) != before {
                    self.pick_anew();
                }
            }
            Action::Pick(tool) => {
                self.tool = tool;
                self.category = tool.home(self.category).or(self.category);
                self.drag_start = None;
                self.status = None;
                self.pick_anew();
            }
            Action::Category(c) => {
                self.category = (self.category != Some(c)).then_some(c);
                // A tool left over from another category would keep its
                // name on screen under this category's tray.
                if self.category.is_some() && self.tool.category() != self.category {
                    self.tool = Tool::Select;
                    self.drag_start = None;
                    self.status = None;
                }
            }
            Action::Hub(hub) => {
                let open = self.panel.filter(|&p| Hub::of(p) == Some(hub));
                let last = match self.last_tab[hub.index()] {
                    Panel::Debug if self.feel.debug_panel == 0 => hub.tabs()[0],
                    last => last,
                };
                self.apply(Action::Panel(open.unwrap_or(last)));
            }
            Action::Chip(chip) => {
                if self.panel != Some(chip.panel()) {
                    self.apply(Action::Panel(chip.panel()));
                }
            }
            Action::Panel(p) => {
                self.panel = (self.panel != Some(p)).then_some(p);
                if let Some(hub) = Hub::of(p) {
                    self.last_tab[hub.index()] = p;
                }
                self.world_page = None;
                self.site_page = None;
                self.linking = None;
            }
            Action::AutoSetArea(part) => {
                self.auto_part = Some(part);
                self.tool = Tool::AutoArea;
            }
            Action::Fix(kind) => {
                self.fix_row = Some(kind);
                self.panel = Some(Panel::Needs);
                self.world_page = None;
                self.site_page = None;
                self.linking = None;
            }
            Action::ToggleSort => self.attention_sort = !self.attention_sort,
            Action::CardTab(tab) => self.card_tab = tab,
            Action::ShopTab(tab) => self.shop_tab = tab,
            Action::ClearFilter => self.citizen_filter.clear(),
            Action::Page(page) => self.world_page = Some(page),
            Action::CycleOffer => {
                let i = TreatyKind::ALL.iter().position(|&k| k == self.offer);
                self.offer = TreatyKind::ALL[(i.unwrap_or(0) + 1) % TreatyKind::ALL.len()];
            }
            Action::CycleEnvoy
            | Action::SendEnvoy
            | Action::Declare(_)
            | Action::MakePeace(_)
            | Action::Terms(..)
            | Action::Answer(..)
            | Action::AnswerAll(_)
            | Action::RingAnswer(_) => {}
            Action::ToggleCombatLog => self.combat_log_open = !self.combat_log_open,
            Action::WealthMeter => {
                self.panel = Some(Panel::Stock);
                self.world_page = None;
                self.site_page = None;
                self.linking = None;
            }
            Action::SelectCitizen(id) => {
                self.selected = Some(id);
                self.units.tracked = None;
            }
            Action::ToggleFollow => {
                self.follow =
                    !self.follow && (self.selected.is_some() || self.units.tracked.is_some());
            }
            Action::NextStamp => {
                self.stamp = (self.stamp + 1) % self.stamps.len().max(1);
                self.fill.restamp();
                self.stamp_tool();
            }
            Action::RotateStamp
                if matches!(self.tool, Tool::Build(Piece::Furniture(Furniture::Belt(_)))) =>
            {
                if let Tool::Build(Piece::Furniture(Furniture::Belt(d))) = self.tool {
                    self.tool = Tool::Build(Piece::Furniture(Furniture::Belt((d + 1) % 4)));
                }
            }
            Action::RotateStamp | Action::MirrorStamp => {
                if let Some(stamp) = self.stamps.get_mut(self.stamp) {
                    *stamp = if action == Action::RotateStamp {
                        stamp.rotated()
                    } else {
                        stamp.mirrored()
                    };
                }
                self.fill.restamp();
                self.stamp_tool();
            }
            Action::FillMore => self.fill.more(),
            Action::FillFewer => self.fill.fewer(),
            Action::FillMost => self.fill.most(),
            Action::FillCancel | Action::FillAccept => self.fill.clear(),
            Action::FixCancel | Action::FixAccept => self.fix = None,
            Action::PriorityDown => {
                self.priority = Priority::new(self.priority.level().saturating_sub(1));
            }
            Action::PriorityUp => self.priority = Priority::new(self.priority.level() + 1),
            Action::PriorityCycle => {
                self.priority = if self.priority == Priority::LOWEST {
                    Priority::HIGHEST
                } else {
                    Priority::new(self.priority.level() + 1)
                };
            }
            Action::CycleSelect => self.select = next_select(self.select),
            Action::ToggleBlueprint => self.blueprint = !self.blueprint,
            Action::OpenMaterials => {
                if has_choice(self.tool) {
                    self.open_materials();
                }
            }
            Action::SetMaterial(m) => self.choose(None, m),
            Action::PartAny(part) => self.choose(Some(part), None),
            Action::WellUp => self.well_up = (self.well_up + 1) % (MAX_WELL + 1),
            Action::WellDown => self.well_down = (self.well_down + 1) % (MAX_WELL + 1),
            Action::ToggleBrush => {
                self.brush = !self.brush;
                self.drag_start = None;
                self.painted = None;
            }
            Action::Edit(field) => {
                self.editing = Some(field);
                self.typed.clear();
            }
            Action::PickBurrow(id) => self.burrow = Some(id),
            Action::Squad(squads::Edit::Pick(i)) => self.squad = Some(i),
            Action::Mission(pick) => self.mission.pick(pick),
            Action::PickPost(post) => self.post = Some(post),
            Action::OpenPost(post) => {
                self.post = Some(post);
                self.panel = None;
                self.apply(Action::Panel(Panel::Posts));
            }
            Action::PickCrime(id) => self.crime = Some(id),
            Action::ZoomIn => self.zoom_notches += 1.0,
            Action::ZoomOut => self.zoom_notches -= 1.0,
            Action::LevelUp | Action::LevelDown => {}
            Action::NextZoomStep => {
                self.feel.next_zoom_step();
                self.keep_feel();
            }
            Action::NextTrackpad => {
                self.feel.next_trackpad();
                self.keep_feel();
            }
            Action::NextUiScale => {
                self.feel.next_ui_scale();
                self.keep_feel();
            }
            Action::PrevZoomStep => {
                self.feel.prev_zoom_step();
                self.keep_feel();
            }
            Action::PrevTrackpad => {
                self.feel.prev_trackpad();
                self.keep_feel();
            }
            Action::PrevUiScale => {
                self.feel.prev_ui_scale();
                self.keep_feel();
            }
            Action::ToggleNewsFilters => self.news_filters = !self.news_filters,
            Action::ClearHelpFilter => self.help_filter.clear(),
            Action::PickOffer(kind) => self.offer = kind,
            Action::NextNameTags => {
                self.feel.next_name_tags();
                self.keep_feel();
            }
            Action::ToggleOtherPlans => {
                self.feel.toggle_other_plans();
                self.keep_feel();
            }
            Action::ToggleBlood => {
                self.feel.toggle_blood();
                self.keep_feel();
            }
            Action::SetOverlay(overlay) => self.overlay = overlay,
            Action::GoLevel(_) => {}
            Action::TogglePause | Action::Speed(_) => {}
            Action::Pan(_)
            | Action::PanAlt(_)
            | Action::LevelKey(_)
            | Action::LevelKeyAlt(_)
            | Action::ZoomKeyIn
            | Action::ZoomKeyOut
            | Action::Undo
            | Action::Stamp(_)
            | Action::SpawnCitizen => {}
            Action::KeysPage => {
                self.keys_page = !self.keys_page;
                self.rebinding = None;
            }
            Action::Rebind(i) => {
                self.rebinding = if self.rebinding == Some(i) {
                    None
                } else {
                    Some(i)
                };
            }
            Action::KeysReset => {
                self.binds = KEYS.to_vec();
                self.rebinding = None;
                self.keep_keys();
            }
            Action::KeysDfish => {
                keys::dfish(&mut self.binds);
                self.rebinding = None;
                self.keep_keys();
            }
            Action::ToggleDoctor
            | Action::WearRing
            | Action::WearMagic(..)
            | Action::TakeOffMagic(..)
            | Action::WearJewel(..)
            | Action::TakeOffJewel(..)
            | Action::WorkCell(..)
            | Action::WorkCellLower(..)
            | Action::NewBurrow
            | Action::Squad(_)
            | Action::Roles(_)
            | Action::Housing(_)
            | Action::Spells(_)
            | Action::Units(_)
            | Action::ToggleAlert
            | Action::CycleAlertLevel
            | Action::ToggleAlertAuto
            | Action::PickShelter(_)
            | Action::RemoveBurrow(_)
            | Action::CycleBurrow(_)
            | Action::District(_)
            | Action::Appoint(..)
            | Action::Dismiss(_)
            | Action::Sentence(..)
            | Action::ToggleAutoJudge
            | Action::JailDays(..)
            | Action::TradeLot(..)
            | Action::TradeClear
            | Action::TradeAccept
            | Action::RefuseDemand
            | Action::RefusePostDemand(_)
            | Action::ToggleBans
            | Action::ToggleLibraryOrders
            | Action::ToggleOwnBooks
            | Action::AutoLevel(..)
            | Action::AutoPreset(_)
            | Action::AutoFavour(..)
            | Action::AutoClearArea(_)
            | Action::AutoAccept(_)
            | Action::AutoReject(_)
            | Action::AutoAcceptAll
            | Action::AutoUndo(_)
            | Action::CycleDifficulty
            | Action::SetDifficulty(_)
            | Action::SetSiegeDig(_)
            | Action::PickEnvoy(_)
            | Action::TogglePauseThreats
            | Action::CycleHousing
            | Action::AssignRoom
            | Action::MoreOrders
            | Action::FewerOrders
            | Action::ToggleAllowed
            | Action::MoreKept
            | Action::FewerKept
            | Action::GiveRoom(..)
            | Action::GiveHall(..)
            | Action::MakeFurniture(_)
            | Action::StampOwner(_)
            | Action::History(_)
            | Action::OpenSubject(_)
            | Action::TakeBook(_)
            | Action::AlertPause(_)
            | Action::AlertShown(_)
            | Action::ClearAlert(_)
            | Action::Link(_) => {}
            Action::Shop(at, edit) => {
                self.site_page = Some(hud::SitePage::Workshop(at));
                if edit == ShopEdit::ChooseWorkers {
                    self.choose_workers = !self.choose_workers;
                }
                if let ShopEdit::Metal(base, metal) = edit {
                    let base = usize::from(base);
                    match metal {
                        Some(m) => self.order_metals.insert(base, m),
                        None => self.order_metals.remove(&base),
                    };
                }
                self.order_kinds.take(at, edit);
                if edit == ShopEdit::NextMedium {
                    self.write_medium = match self.write_medium {
                        sim::Medium::Scroll => sim::Medium::Codex,
                        sim::Medium::Codex => sim::Medium::Slab,
                        sim::Medium::Slab => sim::Medium::Scroll,
                    };
                }
            }
            Action::PickLink(at, link) => {
                self.site_page = Some(hud::SitePage::Workshop(at));
                self.linking = (self.linking != Some(link)).then_some(link);
            }
            Action::Lever(at, edit) => {
                self.site_page = Some(hud::SitePage::Lever(at));
                if edit == LeverEdit::Arm {
                    self.lever_link = !self.lever_link;
                }
            }
            Action::Piston(at, _) => self.site_page = Some(hud::SitePage::Piston(at)),
            Action::Gate(at) => self.site_page = Some(hud::SitePage::Gate(at)),
            Action::TrapReset(at) | Action::OpenCage(at, _) => {
                self.site_page = Some(hud::SitePage::Sink(at))
            }
            Action::Engine(at, edit) => {
                self.site_page = Some(hud::SitePage::Engine(at));
                if let EngineEdit::Pick(seat) = edit {
                    self.engine_pick = Some((at, seat)).filter(|&p| self.engine_pick != Some(p));
                }
            }
            Action::Warehouse(zone, _) => self.site_page = Some(hud::SitePage::Warehouse(zone)),
            // A room has these rows on its own page.
            Action::Store(at, ..) => {
                if self.site_page.and_then(hud::SitePage::zone).is_none() {
                    self.site_page = Some(hud::SitePage::Store(at));
                }
            }
            Action::Farm(at, _) => self.site_page = Some(hud::SitePage::Farm(at)),
            Action::OpenBook(id) => self.site_page = Some(hud::SitePage::Book(id)),
            Action::Back => {
                self.back();
            }
            Action::ToggleHelp => self.help = !self.help,
            Action::Toggle25d => self.deep = !self.deep,
            Action::ToggleIso => self.iso = !self.iso,
            Action::TurnLeft => self.rot = (self.rot + 3) % 4,
            Action::TurnRight => self.rot = (self.rot + 1) % 4,
            Action::CycleOverlay => self.overlay = self.overlay.next(),
            Action::Menu => self.menu = !self.menu,
            // `dispatch` takes it, needing the sim.
            Action::FirstPerson | Action::PlayAuto | Action::PlayOrders | Action::PlayPage => {}
            Action::CloseCard => {
                self.selected = None;
                self.units.tracked = None;
                self.follow = false;
            }
            Action::MoreShops => self.more_shops = !self.more_shops,
            Action::BuildGroup(group) => self.build_group = group,
            Action::ClearBuildFind => self.build_find.clear(),
            Action::ToggleDebug => self.debug = !self.debug,
            Action::Cheat(cheat) => self.cheats.apply(cheat),
            Action::ToggleDebugPanel => {
                self.feel.debug_panel = 1 - self.feel.debug_panel.min(1);
                if self.feel.debug_panel == 0 {
                    self.cheats.jump = None;
                    if matches!(self.tool, Tool::Debug(_)) {
                        self.tool = Tool::Select;
                    }
                }
                self.keep_feel();
            }
            Action::Reclaim | Action::QuickSave | Action::QuickLoad | Action::ToTitle => {}
            Action::FortPhase(_) | Action::FortReset => {}
            Action::Goto(p) => {
                self.z = p.z;
                self.look_at = Some(p);
            }
        }
    }

    /// The order an action sends to the world, if it changes the world
    /// rather than the view.
    pub(crate) fn world_command(&self, action: Action, world: &World) -> Option<Command> {
        match action {
            Action::Reclaim => world.lost().then(reclaim),
            Action::Cheat(cheat) => self.cheats.command(cheat, self.selected),
            Action::Answer(party, accept) => Some(Command::AnswerPetition { party, accept }),
            Action::AnswerAll(accept) => Some(Command::AnswerAllPetitions { accept }),
            Action::RingAnswer(give) => Some(Command::AnswerRingDemand { give }),
            Action::TakeBook(index) => Some(Command::TakeBook { index }),
            Action::Declare(faction) => Some(Command::DeclareHostile { faction }),
            Action::MakePeace(faction) => Some(Command::MakePeace { faction }),
            Action::Terms(faction, reply) => Some(Command::AnswerTerms { faction, reply }),
            Action::SendEnvoy => {
                let Some(hud::WorldPage::Town(town)) = self.world_page else {
                    return None;
                };
                let citizen = self.picked_envoy(world)?;
                world
                    .envoy_blocked(citizen, town)
                    .is_none()
                    .then_some(Command::SendEnvoy {
                        citizen,
                        town,
                        treaty: self.offer,
                    })
            }
            Action::ToggleDoctor => {
                let citizen = self.selected?;
                let on = !world.citizens().get(citizen)?.doctor;
                Some(Command::SetDoctor { citizen, on })
            }
            Action::WearRing => {
                let citizen = self.selected?;
                if world.ring_grips(citizen) {
                    Some(Command::ForceOffRing { citizen })
                } else if world.first_star().wearer == Some(citizen) {
                    Some(Command::TakeOffRing { citizen })
                } else {
                    Some(Command::PutOnRing { citizen })
                }
            }
            Action::WearMagic(citizen, item) => world
                .can_wear(citizen, item)
                .then_some(Command::WearMagic { citizen, item }),
            Action::TakeOffMagic(citizen, item) => world
                .citizens()
                .get(citizen)
                .is_some_and(|c| c.charms.contains(&item))
                .then_some(Command::RemoveMagic { citizen, item }),
            Action::WearJewel(citizen, item) => world
                .can_wear_jewel(citizen, item)
                .then_some(Command::WearJewel { citizen, item }),
            Action::TakeOffJewel(citizen, item) => world
                .jewels_of(citizen)
                .contains(&item)
                .then_some(Command::RemoveJewel { citizen, item }),
            Action::WorkCell(citizen, labor) => work_cell_command(world, citizen, labor),
            Action::WorkCellLower(citizen, labor) => work_cell_lower_command(world, citizen, labor),
            Action::Appoint(post, citizen) => Some(Command::Appoint { post, citizen }),
            Action::Dismiss(post) => Some(Command::Dismiss { post }),
            Action::Sentence(crime, verdict) => Some(Command::Sentence { crime, verdict }),
            Action::ToggleAutoJudge => Some(Command::SetAutoJudge {
                on: !world.auto_judge(),
            }),
            Action::JailDays(rung, days) => Some(Command::SetJailDays { rung, days }),
            Action::TradeLot(side, material, add) => Some(Command::TradeLot {
                side,
                material,
                add,
            }),
            Action::TradeClear => Some(Command::TradeClear),
            Action::TradeAccept => Some(Command::TradeAccept),
            Action::RefuseDemand => Some(Command::RefuseDemand),
            Action::RefusePostDemand(post) => Some(Command::RefusePostDemand { post }),
            Action::ToggleBans => Some(Command::AllowBans {
                on: !world.allows_bans(),
            }),
            Action::ToggleLibraryOrders => Some(Command::SetLibraryOrders {
                on: !world.library_orders(),
            }),
            Action::ToggleOwnBooks => Some(Command::SetOwnBooks {
                on: !world.own_books(),
            }),
            Action::AutoLevel(part, level) => Some(Command::SetAutoLevel { part, level }),
            Action::AutoPreset(preset) => Some(Command::SetAutoPreset { preset }),
            Action::AutoFavour(room, favour) => Some(Command::SetAutoFavour { room, favour }),
            Action::AutoClearArea(part) => Some(Command::SetAutoArea { part, area: None }),
            Action::AutoAccept(id) => Some(Command::AcceptPending { id }),
            Action::AutoReject(id) => Some(Command::RejectPending { id }),
            Action::AutoAcceptAll => Some(Command::AcceptAllPending),
            Action::AutoUndo(id) => Some(Command::UndoAuto { id }),
            Action::CycleDifficulty => Some(Command::SetDifficulty {
                difficulty: world.difficulty().next(),
            }),
            Action::SetDifficulty(difficulty) => Some(Command::SetDifficulty { difficulty }),
            Action::SetSiegeDig(mode) => Some(Command::SetSiegeDig { mode }),
            Action::TogglePauseThreats => Some(Command::PauseThreats {
                on: !world.threats_paused(),
            }),
            Action::NewBurrow => Some(Command::AddBurrow),
            Action::Squad(edit) => squads::command(world, self.squad, self.burrow, edit),
            Action::Roles(edit) => roles::command(world, &self.roles, edit),
            Action::Housing(click) => homes::command(world, click),
            Action::Spells(click) => spells::command(click),
            Action::Mission(pick) => missions::command(world, &self.mission, pick),
            Action::ToggleAlert => alert_command(world, self.burrow),
            Action::CycleAlertLevel => Some(Command::SetAlertLevel {
                level: world.alert().level.next(),
            }),
            Action::ToggleAlertAuto => Some(Command::SetAlertAuto {
                on: !world.alert().auto,
            }),
            Action::PickShelter(shelter) => Some(Command::SetShelter {
                shelter: Some(shelter),
            }),
            Action::RemoveBurrow(burrow) => Some(Command::RemoveBurrow { burrow }),
            Action::CycleBurrow(citizen) => {
                let now = world.citizens().get(citizen)?.burrow;
                let ids: Vec<u32> = world.burrows().keys().copied().collect();
                let burrow = match now.and_then(|b| ids.iter().position(|&i| i == b)) {
                    None if now.is_none() => ids.first().copied(),
                    Some(at) => ids.get(at + 1).copied(),
                    None => ids.first().copied(),
                };
                Some(Command::AssignBurrow { citizen, burrow })
            }
            Action::District(edit) => district_command(world, edit),
            Action::CycleHousing => {
                let next = match housing_index(world.housing()) + 1 {
                    n if n < HOUSING.len() => n,
                    _ => 0,
                };
                Some(Command::SetHousing {
                    housing: housing(HOUSING[next].0),
                })
            }
            Action::AssignRoom => {
                let (zone, z) = world.zone_at(self.hover?)?;
                matches!(z.kind, ZoneKind::Bedroom | ZoneKind::Office).then_some(
                    Command::AssignBedroom {
                        zone,
                        citizen: self.selected,
                    },
                )
            }
            Action::Link(link) => {
                let Some(hud::SitePage::Workshop(at)) = self.site_page else {
                    return None;
                };
                link_command(world, at, self.hover?, link)
            }
            Action::MoreKept => shop_command(world, self.hover?, ShopEdit::MoreKept),
            Action::FewerKept => shop_command(world, self.hover?, ShopEdit::FewerKept),
            Action::MoreOrders => shop_command(world, self.hover?, ShopEdit::MoreOrders),
            Action::FewerOrders => shop_command(world, self.hover?, ShopEdit::FewerOrders),
            Action::ToggleAllowed => {
                shop_command(world, self.hover?, ShopEdit::Allow(self.selected?))
            }
            Action::Shop(at, edit) => shop_command(world, at, edit),
            Action::Lever(lever, edit) => lever_command(world, lever, edit),
            Action::Piston(at, edit) => piston_command(world, at, edit),
            Action::Gate(at) => gate_command(world, at),
            Action::OpenCage(at, tame) => Some(Command::OpenCage { at, tame }),
            Action::TrapReset(at) => match world.mechanisms().get(&at) {
                Some(Mech::Trap(t)) => Some(Command::SetTrapReset {
                    at,
                    by_hand: !t.by_hand,
                }),
                _ => None,
            },
            Action::Engine(at, edit) => engine_command(world, at, edit),
            Action::Warehouse(zone, edit) => warehouse_command(world, zone, edit),
            Action::Farm(at, edit) => farm_command(world, at, edit),
            Action::Store(at, bin, more) => store_command(world, at, bin, more),
            Action::MakeFurniture(zone) => world
                .zones()
                .get(zone)
                .map(|z| Command::MakeSiteItems { area: z.area }),
            Action::GiveRoom(zone, citizen) => world
                .zones()
                .get(zone)
                .is_some_and(|z| matches!(z.kind, ZoneKind::Bedroom | ZoneKind::Office))
                .then_some(Command::AssignBedroom { zone, citizen }),
            Action::GiveHall(zone, guild) => world
                .zones()
                .get(zone)
                .filter(|z| z.kind == ZoneKind::Guildhall)
                .map(|z| Command::SetGuildhall {
                    at: z.area.min(),
                    guild,
                }),
            _ => None,
        }
    }

    /// A select-tool click on the map. The citizen near it is selected, but
    /// a click on the citizen already selected goes on to the site under
    /// them, so a room they stand in (a sleeper in their bedroom) can still
    /// be opened. True when it reached the site, not a new citizen.
    pub(crate) fn pick_citizen_or_site(
        &mut self,
        world: &World,
        picked: Option<CitizenId>,
    ) -> bool {
        let again = picked.is_some() && picked == self.selected;
        self.selected = picked;
        if picked.is_some() && !again {
            return false;
        }
        self.click_site(world);
        true
    }

    /// A left click on the map with the select tool and no citizen near:
    /// links a stockpile while linking, else opens the page of the
    /// workshop or bedroom clicked, or closes the page on bare ground.
    pub(crate) fn click_site(&mut self, world: &World) -> Option<Command> {
        let at = self.hover?;
        if self.lever_link {
            return self.click_lever_target(world, at);
        }
        if let Some(link) = self.linking {
            let Some(hud::SitePage::Workshop(shop)) = self.site_page else {
                self.linking = None;
                return None;
            };
            let command = link_command(world, shop, at, link);
            if command.is_some() {
                self.linking = None;
            }
            return command;
        }
        self.engine_pick = None;
        self.store_at = Some(at).filter(|at| world.stockpile().contains(at));
        self.site_page = if let Some(m) = world
            .monsters()
            .iter()
            .find(|m| m.pos == at && !m.breed.is_fauna())
        {
            Some(hud::SitePage::Beast(
                crate::beastlore::Great::Monster(m.id),
                None,
            ))
        } else if let Some(bench) = world.workshop_at(at) {
            Some(hud::SitePage::Workshop(bench))
        } else if world
            .mechanisms()
            .get(&at)
            .is_some_and(|m| m.source().is_some())
        {
            Some(hud::SitePage::Lever(at))
        } else if matches!(
            world.mechanisms().get(&at),
            Some(Mech::Bridge(_) | Mech::Trap(_))
        ) {
            Some(hud::SitePage::Sink(at))
        } else if matches!(world.mechanisms().get(&at), Some(Mech::Piston(_))) {
            Some(hud::SitePage::Piston(at))
        } else if matches!(
            world.mechanisms().get(&at),
            Some(
                Mech::PlumbPipe
                    | Mech::Floodgate(_)
                    | Mech::Grate(_)
                    | Mech::Door(_)
                    | Mech::Hatch(_)
            )
        ) {
            Some(hud::SitePage::Gate(at))
        } else if let Some(engine) = world.engine_at(at) {
            Some(hud::SitePage::Engine(engine))
        } else if world.power_info(at).is_some()
            || world.cistern_stored(at).is_some()
            || world.belt_info(at).is_some()
            || world.cart_info(at).is_some()
        {
            Some(hud::SitePage::Power(at))
        } else if let Some(book) = world
            .items_at(at)
            .iter()
            .find_map(|&id| world.items().get(id)?.book)
        {
            Some(hud::SitePage::Book(book))
        } else if world.farms().contains_key(&at) {
            Some(hud::SitePage::Farm(at))
        } else if holds_own(world, at) {
            Some(hud::SitePage::Chest(at))
        } else if world.bodies_at(at).next().is_some() {
            Some(hud::SitePage::Bodies(at))
        } else if world.buried_at(at).is_some() {
            Some(hud::SitePage::Grave(at))
        } else if let Some((id, z)) = world.zone_at(at) {
            Some(match z.kind {
                ZoneKind::Library => hud::SitePage::Library(id),
                ZoneKind::Warehouse => hud::SitePage::Warehouse(id),
                ZoneKind::Bedroom | ZoneKind::Office => hud::SitePage::Bedroom(id),
                _ => hud::SitePage::Zone(id),
            })
        } else {
            self.store_at.map(hud::SitePage::Store)
        };
        None
    }

    /// Links the bridge, trap or piston clicked to the lever, plate or
    /// sensor on the page, or cuts the link if it is there. A sensor takes
    /// any other tile as the one it watches (clicked again, it stops
    /// watching). Linking stays armed until Esc.
    pub(crate) fn click_lever_target(&mut self, world: &World, at: Pos) -> Option<Command> {
        let Some(hud::SitePage::Lever(source)) = self.site_page else {
            self.lever_link = false;
            return None;
        };
        let mech = world.mechanisms().get(&source)?;
        let (_, links) = mech.source()?;
        match (world.mechanisms().get(&at), mech) {
            (Some(target), _) => target.source().is_none().then_some(Command::LinkSignal {
                source,
                target: at,
                on: !links.contains(&at),
            }),
            (None, Mech::Sensor(s)) => Some(Command::SetSensor {
                at: source,
                watch: (s.watch != Some(at)).then_some(at),
                level: s.level,
            }),
            _ => None,
        }
    }

    /// A right click on the map, whatever the tool: selects the citizen
    /// under it, else opens the page of the thing under it. False when
    /// there is nothing to inspect there. A link in progress is left alone.
    pub(crate) fn inspect(&mut self, world: &World, citizen: Option<CitizenId>) -> bool {
        if self.linking.is_some() || self.lever_link {
            return false;
        }
        if citizen.is_some() {
            self.selected = citizen;
            return true;
        }
        let before = (self.site_page, self.store_at);
        self.click_site(world);
        if self.site_page.is_none() {
            (self.site_page, self.store_at) = before;
            return false;
        }
        true
    }

    /// The link key over a workshop opens its page and arms linking.
    pub(crate) fn pick_workshop(&mut self, world: &World, link: Link) {
        if let Some(at) = self.hover.and_then(|at| world.workshop_at(at)) {
            self.site_page = Some(hud::SitePage::Workshop(at));
            self.linking = Some(link);
        }
    }

    /// Closes a page whose workshop or bedroom is gone.
    /// Moves the camera, and the level, to the followed citizen; stops
    /// following when they are gone.
    pub(crate) fn keep_on_followed(&mut self, world: &World) {
        if !self.follow {
            return;
        }
        let at = match self.units.tracked {
            Some(unit) => unit.pos(world),
            None => self
                .selected
                .and_then(|id| world.citizens().get(id))
                .map(|c| c.pos),
        };
        match at {
            Some(at) => {
                self.z = at.z;
                self.look_at = Some(at);
            }
            None => {
                self.follow = false;
                self.units.tracked = None;
            }
        }
    }

    /// Panning by hand lets go of the unit the camera follows.
    pub(crate) fn stop_follow_on_pan(&mut self, keys_panned: bool, middle_held: bool) {
        if keys_panned || middle_held {
            self.follow = false;
        }
    }

    pub(crate) fn drop_stale_page(&mut self, world: &World) {
        let live = match self.site_page {
            Some(hud::SitePage::Workshop(at)) => world.workshops().contains_key(&at),
            Some(hud::SitePage::Lever(at)) => world
                .mechanisms()
                .get(&at)
                .is_some_and(|m| m.source().is_some()),
            Some(hud::SitePage::Sink(at)) => matches!(
                world.mechanisms().get(&at),
                Some(Mech::Bridge(_) | Mech::Trap(_))
            ),
            Some(hud::SitePage::Piston(at)) => {
                matches!(world.mechanisms().get(&at), Some(Mech::Piston(_)))
            }
            Some(hud::SitePage::Gate(at)) => matches!(
                world.mechanisms().get(&at),
                Some(
                    Mech::PlumbPipe
                        | Mech::Floodgate(_)
                        | Mech::Grate(_)
                        | Mech::Door(_)
                        | Mech::Hatch(_)
                )
            ),
            Some(hud::SitePage::Engine(at)) => world.engines().contains_key(&at),
            Some(hud::SitePage::Power(at)) => {
                world.power_info(at).is_some()
                    || world.cistern_stored(at).is_some()
                    || world.belt_info(at).is_some()
                    || world.cart_info(at).is_some()
            }
            Some(hud::SitePage::Warehouse(zone)) => world
                .zones()
                .get(zone)
                .is_some_and(|z| z.kind == ZoneKind::Warehouse),
            Some(hud::SitePage::Bedroom(zone)) => world
                .zones()
                .get(zone)
                .is_some_and(|z| matches!(z.kind, ZoneKind::Bedroom | ZoneKind::Office)),
            Some(hud::SitePage::Zone(zone)) => world.zones().get(zone).is_some(),
            Some(hud::SitePage::Library(zone)) => world
                .zones()
                .get(zone)
                .is_some_and(|z| z.kind == ZoneKind::Library),
            Some(hud::SitePage::Farm(at)) => world.farms().contains_key(&at),
            Some(hud::SitePage::Chest(at)) => holds_own(world, at),
            Some(hud::SitePage::Bodies(at)) => world.bodies_at(at).next().is_some(),
            Some(hud::SitePage::Grave(at)) => world.buried_at(at).is_some(),
            Some(hud::SitePage::Store(at)) => world.stockpile().contains(&at),
            Some(hud::SitePage::Beast(great, _)) => match great {
                crate::beastlore::Great::Monster(id) => world.monsters().iter().any(|m| m.id == id),
                crate::beastlore::Great::Lore(id) => {
                    world.people().lore.beasts.len() > usize::from(id)
                }
            },
            Some(hud::SitePage::Book(_)) | None => true,
        };
        if !live {
            self.site_page = None;
            self.linking = None;
            self.lever_link = false;
        }
    }

    /// Keeps the fill tool if it is the one in use, else the stamp tool.
    pub(crate) fn stamp_tool(&mut self) {
        if self.tool != Tool::FillArea {
            self.tool = Tool::Stamp;
        }
    }

    /// Places the stamps now, or holds them while the player picks who gets
    /// the bedroom or office they make.
    pub(crate) fn place_stamps(&mut self, world: &mut World, commands: Vec<Command>) {
        match stamps::owned_kind(&commands) {
            Some(kind) => {
                self.pending = Some(stamps::Pending { kind, commands });
                self.panel = Some(Panel::Assign);
            }
            None => {
                for command in commands {
                    world.submit(command);
                }
            }
        }
    }

    /// Places the held stamps, the first room going to `owner`; none
    /// leaves it to Housing.
    pub(crate) fn assign_stamp(&mut self, world: &mut World, owner: Option<CitizenId>) {
        if let Some(pending) = self.pending.take() {
            for command in pending.with_owner(owner) {
                world.submit(command);
            }
        }
        if self.panel == Some(Panel::Assign) {
            self.panel = None;
        }
    }

    pub(crate) fn current_stamp(&self) -> Option<&Stamp> {
        self.stamps.get(self.stamp)
    }

    /// One placement of the current stamp per copy tiled across `area`,
    /// stacked up its levels where the stamp stacks.
    pub(crate) fn stamp_commands(&self, area: Area) -> Vec<Command> {
        let Some(stamp) = self.current_stamp() else {
            return Vec::new();
        };
        let stamp = stamps::stacked(stamp, area);
        stamps::copies(&stamp, area)
            .into_iter()
            .map(|at| Command::PlaceStamp {
                stamp: stamp.clone(),
                at,
                priority: self.priority,
                blueprint: self.blueprint,
                owner: None,
                material: self.material_for(Tool::Stamp),
            })
            .collect()
    }

    /// Captures `area` as a new current stamp and saves it to the player's
    /// stamp folder.
    pub(crate) fn capture(&mut self, world: &World, area: Area) {
        let name = stamps::fresh_name(&self.stamps);
        self.capture_as(world, area, &name);
    }

    /// As `capture`, with the player's name for it. False when the box
    /// held nothing.
    pub(crate) fn capture_as(&mut self, world: &World, area: Area, name: &str) -> bool {
        let Some(stamp) = world.capture(area, name) else {
            self.status = Some("Nothing to capture: no digs, dug tiles or stockpiles".into());
            return false;
        };
        let saved = self.stamp_dir().map(|dir| stamps::save(&dir, &stamp));
        self.status = Some(match saved {
            Some(Ok(path)) => format!("Captured {name}, saved to {}", path.display()),
            Some(Err(e)) => format!("Captured {name}, not saved: {e}"),
            None => format!("Captured {name}, not saved: no home folder"),
        });
        self.stamps.push(stamp);
        self.stamp = self.stamps.len() - 1;
        self.tool = Tool::Stamp;
        true
    }

    /// The Build tray's find text, as typed so far while it is being typed.
    pub(crate) fn find_text(&self) -> &str {
        if self.editing == Some(Field::BuildFind) {
            &self.typed
        } else {
            &self.build_find
        }
    }

    /// Whether the Build tray is narrowed by a group or by find text.
    fn narrowed(&self) -> bool {
        self.build_group.is_some() || !self.find_text().is_empty()
    }

    /// Whether the Build tray's group and find text let `tool` show.
    fn in_build_view(&self, tool: Tool) -> bool {
        if tool.category() != Some(Category::Build) {
            return true;
        }
        self.build_group
            .is_none_or(|g| build_group(tool) == Some(g))
            && build_find_matches(tool, self.find_text())
    }

    /// Whether the toolbar shows a button for `action` now. Options show
    /// only while the current tool uses them.
    pub(crate) fn shown(&self, world: &World, action: Action) -> bool {
        let tool = self.tool;
        match action {
            Action::Panel(Panel::Debug) if self.feel.debug_panel == 0 => false,
            Action::Panel(p) => Hub::of(p).is_none_or(|h| self.panel.and_then(Hub::of) == Some(h)),
            Action::Pick(t) => {
                self.category.is_some_and(|c| t.listed_in(c))
                    && (self.more_shops || tool == t || !extra_shop(t) || self.narrowed())
                    && self.in_build_view(t)
            }
            Action::MoreShops => self.category == Some(Category::Build) && !self.narrowed(),
            Action::Stamp(crate::suggest::Act::Room(i)) => {
                self.category == Some(Category::Build)
                    && self.build_group.is_none_or(|g| g == BuildGroup::Rooms)
                    && stamps::STARTER_NAMES.get(i).is_some_and(|name| {
                        name.to_lowercase()
                            .contains(&self.find_text().trim().to_lowercase())
                    })
            }
            Action::FortPhase(i) => {
                self.category == Some(Category::Build)
                    && self.build_group.is_none_or(|g| g == BuildGroup::Rooms)
                    && crate::fort::names()
                        .get(usize::from(i))
                        .is_some_and(|name| {
                            name.to_lowercase()
                                .contains(&self.find_text().trim().to_lowercase())
                        })
            }
            Action::FortReset => {
                self.category == Some(Category::Build)
                    && self.find_text().is_empty()
                    && world.fort_run().is_placed()
            }
            Action::BuildGroup(_) | Action::Edit(Field::BuildFind) => {
                self.category == Some(Category::Build)
            }
            Action::ClearBuildFind => {
                self.category == Some(Category::Build) && !self.find_text().is_empty()
            }
            Action::PriorityCycle => tool.uses_priority(),
            Action::CycleSelect => matches!(tool, Tool::Dig(_)),
            Action::ToggleBlueprint => matches!(tool, Tool::Dig(_) | Tool::Stamp | Tool::FillArea),
            Action::OpenMaterials => has_choice(tool),
            Action::Stamp(crate::suggest::Act::Menu) => {
                matches!(tool, Tool::Stamp | Tool::FillArea)
            }
            Action::WellUp | Action::WellDown => tool == Tool::Build(Piece::Stair),
            Action::ToggleBrush => tool.paints(),
            Action::Undo => !self.undo.is_empty(),
            Action::RotateStamp => matches!(tool, Tool::Stamp | Tool::FillArea) || tool.is_belt(),
            Action::NextStamp | Action::MirrorStamp => matches!(tool, Tool::Stamp | Tool::FillArea),
            Action::FillMore
            | Action::FillFewer
            | Action::FillMost
            | Action::FillAccept
            | Action::FillCancel => tool == Tool::FillArea && self.fill.has_plan(),
            Action::FixAccept | Action::FixCancel => self.fix.is_some(),
            Action::CycleHousing => {
                matches!(tool, Tool::Zone(_)) || self.category == Some(Category::Zones)
            }
            Action::ToggleDoctor => self
                .selected
                .is_some_and(|id| world.citizens().contains(id)),
            Action::WearRing => self.selected.is_some_and(|id| {
                world.citizens().contains(id)
                    && (world.first_star().wearer == Some(id) || world.ring_free())
            }),
            _ => true,
        }
    }

    pub(crate) fn active(&self, action: Action) -> bool {
        match action {
            Action::Tool(Tool::Zone(_)) => matches!(self.tool, Tool::Zone(_)),
            Action::Tool(Tool::Build(_)) => matches!(self.tool, Tool::Build(_)),
            Action::Tool(tool) | Action::Pick(tool) => tool == self.tool,
            Action::Category(c) => self.category == Some(c),
            Action::Panel(p) => self.panel == Some(p),
            Action::Hub(h) => self.panel.and_then(Hub::of) == Some(h),
            Action::ToggleSort => self.attention_sort,
            Action::CardTab(tab) => self.card_tab == tab,
            Action::ShopTab(tab) => self.shop_tab == tab,
            Action::Fix(_)
            | Action::FixAccept
            | Action::FixCancel
            | Action::FortPhase(_)
            | Action::FortReset => false,
            Action::SelectCitizen(id) => self.selected == Some(id),
            Action::Units(units::Click::Track(unit)) => match unit {
                units::Unit::Citizen(id) => self.selected == Some(id),
                other => self.units.tracked == Some(other),
            },
            Action::Units(units::Click::Tab(tab)) => self.units.tab == tab,
            Action::ToggleFollow => self.follow,
            Action::PickBurrow(id) => self.burrow == Some(id),
            Action::Squad(squads::Edit::Pick(i)) => self.squad == Some(i),
            Action::Roles(roles::Edit::Pick(id)) => self.roles.role == Some(id),
            Action::Mission(pick) => self.mission.is_picked(pick),
            Action::PickPost(post) => self.post == Some(post),
            Action::PickCrime(id) => self.crime == Some(id),
            Action::ToggleBlueprint => self.blueprint,
            Action::ToggleBrush => self.brush,
            Action::Edit(field) => self.editing == Some(field),
            Action::History(legends::Act::Focus) => self.legends.typing(),
            Action::ToggleHelp => self.help,
            Action::Toggle25d => self.deep,
            Action::ToggleIso => self.iso,
            Action::CycleOverlay => self.overlay != overlay::Overlay::Off,
            Action::SetOverlay(overlay) => self.overlay == overlay,
            Action::GoLevel(z) => self.z == z,
            Action::Menu => self.menu,
            Action::MoreShops => self.more_shops,
            Action::BuildGroup(group) => self.build_group == group,
            Action::Stamp(crate::suggest::Act::Room(i)) => {
                self.tool == Tool::Stamp && self.stamp == i
            }
            Action::ToggleDebug => self.debug,
            Action::ToggleDebugPanel => self.feel.debug_panel == 1,
            Action::Back
            | Action::Reclaim
            | Action::OpenPost(_)
            | Action::Goto(_)
            | Action::QuickSave
            | Action::QuickLoad
            | Action::TogglePause
            | Action::Speed(_)
            | Action::ZoomIn
            | Action::ZoomOut
            | Action::LevelUp
            | Action::LevelDown
            | Action::TurnLeft
            | Action::TurnRight
            | Action::Pan(_)
            | Action::PanAlt(_)
            | Action::LevelKey(_)
            | Action::LevelKeyAlt(_)
            | Action::ZoomKeyIn
            | Action::ZoomKeyOut
            | Action::SpawnCitizen
            | Action::Cheat(_)
            | Action::Undo
            | Action::Stamp(_)
            | Action::KeysPage
            | Action::Rebind(_)
            | Action::KeysReset
            | Action::KeysDfish
            | Action::NextZoomStep
            | Action::NextTrackpad
            | Action::NextUiScale
            | Action::NextNameTags
            | Action::ToggleOtherPlans
            | Action::ToggleBlood
            | Action::ClearFilter
            | Action::SetDifficulty(_)
            | Action::SetSiegeDig(_)
            | Action::SetMaterial(_)
            | Action::PartAny(_)
            | Action::PickOffer(_)
            | Action::PickEnvoy(_)
            | Action::ToggleNewsFilters
            | Action::PrevZoomStep
            | Action::PrevTrackpad
            | Action::PrevUiScale
            | Action::ClearHelpFilter
            | Action::ClearBuildFind
            | Action::CloseCard
            | Action::ToTitle => false,
            Action::PriorityDown
            | Action::PriorityUp
            | Action::PriorityCycle
            | Action::CycleSelect
            | Action::OpenMaterials
            | Action::WellUp
            | Action::WellDown
            | Action::ToggleDoctor
            | Action::WearRing
            | Action::WearMagic(..)
            | Action::TakeOffMagic(..)
            | Action::WearJewel(..)
            | Action::TakeOffJewel(..)
            | Action::WorkCell(..)
            | Action::WorkCellLower(..)
            | Action::NewBurrow
            | Action::Squad(_)
            | Action::Roles(_)
            | Action::Housing(_)
            | Action::Spells(_)
            | Action::Units(_)
            | Action::ToggleAlert
            | Action::CycleAlertLevel
            | Action::ToggleAlertAuto
            | Action::PickShelter(_)
            | Action::RemoveBurrow(_)
            | Action::CycleBurrow(_)
            | Action::District(_)
            | Action::Appoint(..)
            | Action::Dismiss(_)
            | Action::Sentence(..)
            | Action::ToggleAutoJudge
            | Action::JailDays(..)
            | Action::TradeLot(..)
            | Action::TradeClear
            | Action::TradeAccept
            | Action::NextStamp
            | Action::RotateStamp
            | Action::MirrorStamp
            | Action::FillMore
            | Action::FillFewer
            | Action::FillMost
            | Action::FillAccept
            | Action::FillCancel
            | Action::CycleHousing
            | Action::AssignRoom
            | Action::MoreOrders
            | Action::FewerOrders
            | Action::ToggleAllowed
            | Action::MoreKept
            | Action::FewerKept
            | Action::Page(_)
            | Action::CycleOffer
            | Action::CycleEnvoy
            | Action::SendEnvoy
            | Action::Declare(_)
            | Action::MakePeace(_)
            | Action::Terms(..)
            | Action::Shop(..)
            | Action::GiveRoom(..)
            | Action::GiveHall(..)
            | Action::MakeFurniture(_)
            | Action::StampOwner(_)
            | Action::OpenBook(_)
            | Action::History(_)
            | Action::OpenSubject(_)
            | Action::TakeBook(_)
            | Action::ToggleCombatLog
            | Action::AlertPause(_)
            | Action::AlertShown(_)
            | Action::ClearAlert(_)
            | Action::Answer(..)
            | Action::AnswerAll(_)
            | Action::RingAnswer(_)
            | Action::WealthMeter
            | Action::Link(_) => false,
            Action::PickLink(_, link) => self.linking == Some(link),
            Action::Lever(_, edit) => edit == LeverEdit::Arm && self.lever_link,
            Action::Piston(..)
            | Action::Gate(_)
            | Action::TrapReset(_)
            | Action::OpenCage(..)
            | Action::Engine(..)
            | Action::Warehouse(..)
            | Action::Store(..)
            | Action::Farm(..)
            | Action::RefuseDemand
            | Action::RefusePostDemand(_)
            | Action::ToggleBans
            | Action::ToggleLibraryOrders
            | Action::ToggleOwnBooks
            | Action::AutoLevel(..)
            | Action::AutoPreset(_)
            | Action::AutoFavour(..)
            | Action::AutoSetArea(_)
            | Action::AutoClearArea(_)
            | Action::AutoAccept(_)
            | Action::AutoReject(_)
            | Action::AutoAcceptAll
            | Action::AutoUndo(_)
            | Action::FirstPerson
            | Action::PlayAuto
            | Action::PlayPage
            | Action::PlayOrders
            | Action::CycleDifficulty
            | Action::Chip(_)
            | Action::TogglePauseThreats => false,
        }
    }
}

/// The material asked of the piece in hand, one for each part of its
/// cost. It holds until a piece is picked to build again.
#[derive(Clone, Copy, Default)]
pub(crate) struct Choice {
    tool: Option<Tool>,
    picks: [Option<sim::MaterialId>; 2],
    /// Parts clicked since the page opened.
    answered: [bool; 2],
}

/// A belt turned is still the same piece.
fn choice_key(tool: Tool) -> Tool {
    match tool {
        Tool::Build(Piece::Furniture(Furniture::Belt(_))) => BELT_TOOL,
        _ => tool,
    }
}

/// The parts of what `tool` builds that are made of raw material.
pub(crate) fn parts(tool: Tool) -> &'static [sim::Part] {
    match tool {
        Tool::Build(piece) => piece.cost(),
        Tool::Replace => Piece::Wall.cost(),
        _ => &[],
    }
}

/// Whether the material page has anything to ask of `tool`.
pub(crate) fn has_choice(tool: Tool) -> bool {
    matches!(tool, Tool::Stamp | Tool::FillArea) || !parts(tool).is_empty()
}
