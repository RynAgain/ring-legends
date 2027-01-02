//! Artifacts in the colony (see 05). A lore artifact becomes a real item
//! only when it reaches the colony: given or sold by a visiting scholar,
//! taken from a fallen raider, or found in a ruin near the site. Nothing
//! is laid at embark. The item keeps its index in the lore, so its history
//! shows on hover and in the legends.
//!
//! It is unidentified until a citizen who writes or has arcane studies
//! lie in a library; only then is its history told. The colony's feats
//! add to its legend, which lifts its power, never past what its
//! material can hold. A craftsman of high skill may fall into a strange
//! mood, ask for a material and make a named masterwork; it takes no one's
//! life and no one's wits.

use std::collections::{BTreeMap, BTreeSet};

use super::mood::ThoughtKind;
use super::{CitizenId, Item, ItemId, ItemKind, Quality, World};
use crate::lore::{Arrival, Artifact, Feat, Holder, Work};
use crate::magic::{MAX_POWER, craft_tier, material_tier};
use crate::{
    ArtifactAct, DAY_TICKS, Event, Happened, Labors, LifeStage, Magic, MaterialId, PersonId, Pos,
    Rng, YEAR_TICKS, material, unit_value,
};

/// Ticks between looks at what scholars study.
pub(super) const STUDY_PERIOD: u64 = DAY_TICKS / 2;
pub(super) const STUDY_BEAT: u64 = 37;
/// Ticks between looks at who falls into a strange mood.
pub(super) const MOOD_PERIOD: u64 = DAY_TICKS;
pub(super) const MOOD_BEAT: u64 = 61;
/// Where in the season the ruins are searched.
pub(super) const RUIN_BEAT: u64 = 43;
/// Study a scholar must put in before an artifact is known: one point per
/// level of writing and arcane skill per pass.
const STUDY_NEEDED: u16 = 60;
/// Feats it takes to lift an artifact one tier of legend.
const FEATS_PER_TIER: u8 = 2;
/// The tier of legend an artifact starts at.
pub const LEGEND_START: u8 = 2;
/// Skill level at which a craftsman can fall into a strange mood.
const INSPIRE_LEVEL: u8 = 12;
/// One craftsman in this many, on a day, falls into the mood.
const INSPIRE_ONE_IN: u64 = 60;
/// Ticks a strange mood waits for its material.
const INSPIRE_WAIT: u64 = 6 * DAY_TICKS;
/// Regions from the site in which a ruin gives up an artifact lost there.
const RUIN_REACH: u32 = 3;
/// One search of the ruins in this many finds something.
const RUIN_ONE_IN: u64 = 3;
const MOOD_SALT: u64 = 0x2b9a_6d1c_51e7_f4a3;
const RUIN_SALT: u64 = 0x7c0d_93e2_a864_1b5f;
const MAKE_SALT: u64 = 0x4e1f_08b7_d3a9_c562;

/// Whether a strange mood can make its work of goods of `m`: any stone,
/// metal, gem, demon ash, wood, cloth or hide, never food, seed or ore.
fn mood_takes(m: MaterialId) -> bool {
    use material::Kind;
    match material::kind(m) {
        Kind::Stone | Kind::FineStone | Kind::Precious | Kind::Gem => true,
        Kind::Goods => {
            material::is_bar(m)
                || material::block_stone(m).is_some()
                || matches!(
                    material::class(m),
                    material::WOOD
                        | material::PLANKS
                        | material::CLOTH
                        | material::LEATHER
                        | material::HIDE
                        | material::BONE
                        | material::BEAST_BONE
                        | material::DEMON_ASH
                        | material::WOOL
                )
        }
        _ => false,
    }
}

/// How well a master of `level` makes a strange mood's work: the best
/// masters make masterworks, the rest superior work.
pub fn mood_quality(level: u8) -> Quality {
    if craft_tier(level) >= 4 {
        Quality::Masterwork
    } else {
        Quality::Superior
    }
}

/// A craftsman in a strange mood, asking for material.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Strange {
    pub citizen: CitizenId,
    pub person: PersonId,
    pub work: Work,
    /// The tick the mood passes unanswered.
    pub until: u64,
}

/// What the colony has done with its artifacts.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Relics {
    /// Study put into each artifact so far.
    pub study: BTreeMap<u16, u16>,
    /// Artifacts a scholar has identified.
    pub identified: BTreeSet<u16>,
    /// Feats done while the colony kept each artifact.
    pub feats: BTreeMap<u16, u8>,
    /// The tick each craftsman last fell into a strange mood.
    pub inspired: BTreeMap<PersonId, u64>,
    pub strange: Option<Strange>,
}

/// What an artifact of this work is in the colony.
fn item_of(work: Work) -> (ItemKind, MaterialId) {
    match work {
        Work::Sword => (ItemKind::Sword, material::IRON_BAR),
        Work::Crown => (ItemKind::Helm, material::GOLD),
        Work::Harp => (ItemKind::Pipe, material::SILVER),
        Work::Hammer => (ItemKind::Hammer, material::IRON_BAR),
        Work::Cup => (ItemKind::Amulet, material::GOLD),
        Work::Mask => (ItemKind::Amulet, material::SILVER),
    }
}

fn magic_at(artifact: u16, material: MaterialId, legend: u8) -> Magic {
    let tiers = [material_tier(material), legend, legend];
    Magic::from_tiers(tiers, u64::from(artifact) ^ MAKE_SALT)
}

/// The magic a lore artifact has when it first reaches the colony and
/// the traits its legend can grow into, for the legends pages. Its traits
/// are fixed by its index, so this matches the item it becomes.
pub fn lore_magic(artifact: u16, work: Work, legend: u8) -> Magic {
    magic_at(artifact, item_of(work).1, legend.min(MAX_POWER))
}

impl World {
    /// The item an artifact is, if it lies in the colony.
    pub fn artifact_item(&self, artifact: u16) -> Option<ItemId> {
        self.items
            .iter()
            .find(|(_, i)| i.artifact == Some(artifact))
            .map(|(id, _)| id)
    }

    /// What the colony's item of the artifact is made of.
    pub fn artifact_material(&self, artifact: u16) -> Option<MaterialId> {
        Some(self.items.get(self.artifact_item(artifact)?)?.material)
    }

    /// Whether a scholar has identified the artifact.
    pub fn artifact_identified(&self, artifact: u16) -> bool {
        self.relics.identified.contains(&artifact)
    }

    /// Feats done while the colony kept the artifact.
    pub fn artifact_feats(&self, artifact: u16) -> u8 {
        self.relics.feats.get(&artifact).copied().unwrap_or(0)
    }

    /// The tier of legend an artifact has reached.
    fn legend_of(&self, artifact: u16) -> u8 {
        (LEGEND_START + self.artifact_feats(artifact) / FEATS_PER_TIER).min(MAX_POWER)
    }

    /// The magic of the item an artifact is: its legend, never past what
    /// its material can hold.
    fn artifact_magic(&self, artifact: u16, material: MaterialId) -> Magic {
        magic_at(artifact, material, self.legend_of(artifact))
    }

    /// Brings a lore artifact into the colony as an item at `at`. Nothing
    /// that is already here, or that no one could have carried, comes.
    pub(super) fn bring_artifact(
        &mut self,
        at: Pos,
        artifact: u16,
        how: Arrival,
    ) -> Option<ItemId> {
        let held = self.people.lore.artifacts.get(usize::from(artifact))?;
        if held.holder == Holder::Colony {
            return None;
        }
        let (kind, material) = item_of(held.work);
        let maker = held.maker;
        let magic = self.artifact_magic(artifact, material);
        let item = self.items.insert(Item {
            kind,
            material,
            quality: Quality::Masterwork,
            brew: 0,
            maker: Some(maker),
            book: None,
            magic: Some(magic),
            artifact: Some(artifact),
            at,
            carrier: None,
        });
        self.place_item(item, at);
        self.people.lore.artifacts[usize::from(artifact)].holder = Holder::Colony;
        self.chronicle(Happened::ArtifactColony {
            artifact,
            act: ArtifactAct::Arrived(how),
        });
        self.events
            .push(Event::ArtifactArrived { artifact, at, how });
        Some(item)
    }

    /// Lore artifacts a place or a person keeps that a scholar of `town`
    /// could carry to the colony.
    pub(super) fn scholar_artifact(&self, town: crate::SettlementId, rng: &mut Rng) -> Option<u16> {
        let held: Vec<u16> = self
            .people
            .lore
            .artifacts
            .iter()
            .enumerate()
            .filter(|(_, a)| a.holder == Holder::Place(town))
            .map(|(i, _)| i as u16)
            .collect();
        if held.is_empty() {
            return None;
        }
        Some(held[rng.range_i32(0, held.len() as i32) as usize])
    }

    /// The artifacts of the lore that a fallen raider carried.
    pub(super) fn loot_artifacts(&mut self, person: PersonId, at: Pos) {
        let carried: Vec<u16> = self
            .people
            .lore
            .artifacts
            .iter()
            .enumerate()
            .filter(|(_, a)| a.holder == Holder::Person(person))
            .map(|(i, _)| i as u16)
            .collect();
        for artifact in carried {
            self.bring_artifact(at, artifact, Arrival::Loot);
        }
    }

    /// Each season the ruins near the site may give up an artifact, which
    /// is brought to the library, or failing that the tavern.
    pub(super) fn search_ruins(&mut self) {
        let mut rng = Rng::mixed(self.tick ^ RUIN_SALT);
        if !rng.next_u64().is_multiple_of(RUIN_ONE_IN) {
            return;
        }
        let site = self.world_map.site;
        let lore = &self.people.lore;
        let near: Vec<u16> = self
            .people
            .history
            .entries()
            .iter()
            .filter_map(|e| match e.what {
                Happened::ArtifactLost {
                    artifact,
                    at: Some(p),
                } if lore.is_ruin(p)
                    && lore.artifacts[usize::from(artifact)].holder == Holder::Lost =>
                {
                    let s = &self.world_map.settlements[usize::from(p)];
                    (s.x.abs_diff(site.0) <= RUIN_REACH && s.y.abs_diff(site.1) <= RUIN_REACH)
                        .then_some(artifact)
                }
                _ => None,
            })
            .collect();
        if near.is_empty() {
            return;
        }
        let spot = self
            .library_spots()
            .into_iter()
            .next()
            .or_else(|| self.tavern_spots().into_iter().next());
        let Some(spot) = spot else {
            return;
        };
        let artifact = near[rng.range_i32(0, near.len() as i32) as usize];
        self.bring_artifact(spot, artifact, Arrival::Ruin);
    }

    /// A feat of the colony adds to the legend of the artifact it keeps
    /// that has done least, and its magic is made again to match.
    pub(super) fn add_to_legend(&mut self, feat: Feat) {
        let kept = self
            .items
            .iter()
            .filter_map(|(id, i)| Some((id, i.artifact?)))
            .min_by_key(|&(_, a)| (self.artifact_feats(a), a));
        let Some((id, artifact)) = kept else {
            return;
        };
        let count = self.relics.feats.entry(artifact).or_insert(0);
        *count = count.saturating_add(1);
        let material = self.items.get(id).expect("listed").material;
        let magic = self.artifact_magic(artifact, material);
        self.items.get_mut(id).expect("listed").magic = Some(magic);
        self.refresh_wearers_of(id);
        self.chronicle(Happened::ArtifactColony {
            artifact,
            act: ArtifactAct::Feat(feat),
        });
    }

    /// The artifacts lying in a library are studied by citizens who write
    /// or have arcane skill; each pass adds their skill, and at enough the
    /// artifact is identified in the name of the best of them.
    pub(super) fn run_study(&mut self) {
        let spots = self.library_spots();
        if spots.is_empty() {
            return;
        }
        let lying: Vec<u16> = self
            .items
            .iter()
            .filter(|(_, i)| i.carrier.is_none() && spots.contains(&i.at))
            .filter_map(|(_, i)| i.artifact)
            .filter(|a| !self.relics.identified.contains(a))
            .collect();
        if lying.is_empty() {
            return;
        }
        let mut best: Option<(u16, PersonId)> = None;
        let mut total = 0u16;
        for (id, c) in self.citizens.iter() {
            let Some(person) = c.person else { continue };
            let skill = u16::from(c.skills.level(Labors::WRITING)) + u16::from(c.skills.arcane());
            if skill == 0 || c.jail.is_some() || self.stage_of(id) != LifeStage::Adult {
                continue;
            }
            total += skill;
            if best.is_none_or(|(s, p)| (skill, person) > (s, p)) {
                best = Some((skill, person));
            }
        }
        let Some((_, scholar)) = best else {
            return;
        };
        for artifact in lying {
            let done = self.relics.study.entry(artifact).or_insert(0);
            *done = done.saturating_add(total);
            if *done >= STUDY_NEEDED {
                self.relics.identified.insert(artifact);
                self.chronicle(Happened::ArtifactColony {
                    artifact,
                    act: ArtifactAct::Studied(scholar),
                });
            }
        }
    }

    /// A craftsman of high skill, not moved in the last year, may fall
    /// into a strange mood and ask for a kind of material; with one mood at a
    /// time. When the colony has some of the kind free, the most valuable
    /// is taken and the work is made of it at once
    /// and the mood ends; when the wait runs out the mood passes, and the
    /// maker is sore for it.
    pub(super) fn run_strange_moods(&mut self) {
        if let Some(strange) = self.relics.strange {
            self.answer_strange(strange);
            return;
        }
        let mut rng = Rng::mixed(self.tick ^ MOOD_SALT);
        for (citizen, person) in self.mood_candidates() {
            if !rng.next_u64().is_multiple_of(INSPIRE_ONE_IN) {
                continue;
            }
            self.strike_mood(citizen, person, &mut rng);
            return;
        }
    }

    /// Who a strange mood may strike today.
    pub(super) fn mood_candidates(&self) -> Vec<(CitizenId, PersonId)> {
        let level_of = |c: &super::Citizen| {
            c.skills
                .level(Labors::SMITHING)
                .max(c.skills.level(Labors::CRAFTING))
        };
        self.citizens
            .iter()
            .filter_map(|(id, c)| Some((id, c.person?, level_of(c))))
            .filter(|&(id, p, level)| {
                level >= INSPIRE_LEVEL
                    && self.stage_of(id) == LifeStage::Adult
                    && self
                        .relics
                        .inspired
                        .get(&p)
                        .is_none_or(|&t| self.tick >= t + YEAR_TICKS)
            })
            .map(|(id, p, _)| (id, p))
            .collect()
    }

    /// A strange mood takes `citizen`, who now waits for a material.
    pub(super) fn strike_mood(&mut self, citizen: CitizenId, person: PersonId, rng: &mut Rng) {
        let work = Work::ALL[rng.range_i32(0, Work::ALL.len() as i32) as usize];
        self.relics.inspired.insert(person, self.tick);
        self.relics.strange = Some(Strange {
            citizen,
            person,
            work,
            until: self.tick + INSPIRE_WAIT,
        });
        self.events.push(Event::InspirationStruck { citizen });
    }

    fn answer_strange(&mut self, strange: Strange) {
        let now = self.tick;
        let gone = self.citizens.get(strange.citizen).is_none();
        let best = self
            .trade_stock()
            .into_iter()
            .filter(|&(m, n)| n > 0 && mood_takes(m))
            .map(|(m, _)| m)
            .max_by_key(|&m| (unit_value(m), m));
        if let Some(material) = best.filter(|_| !gone) {
            self.take_goods(material, 1);
            self.goods_version += 1;
            self.relics.strange = None;
            self.make_inspired(strange, material);
        } else if gone || now >= strange.until {
            self.relics.strange = None;
            if let Some(c) = self.citizens.get_mut(strange.citizen) {
                c.feelings.think(ThoughtKind::InspirationLost, now);
            }
            self.events.push(Event::InspirationPassed {
                citizen: strange.citizen,
                artifact: None,
            });
        }
    }

    /// The masterwork of a strange mood: a new named artifact of the lore,
    /// kept by the colony, as good as its material and its maker's skill.
    fn make_inspired(&mut self, strange: Strange, material: MaterialId) {
        let Some(c) = self.citizens.get(strange.citizen) else {
            return;
        };
        let at = c.pos;
        let level = c
            .skills
            .level(Labors::SMITHING)
            .max(c.skills.level(Labors::CRAFTING));
        let year = self.people.year;
        let mut rng = Rng::mixed(self.tick ^ MAKE_SALT);
        let epithets = crate::worldgen::deeds::EPITHETS;
        let start = rng.range_i32(0, epithets.len() as i32) as usize;
        let lore = &mut self.people.lore;
        let name = (0..epithets.len())
            .map(|i| {
                format!(
                    "{} {}",
                    epithets[(start + i) % epithets.len()],
                    strange.work.name()
                )
            })
            .find(|n| lore.artifacts.iter().all(|a| &a.name != n))
            .unwrap_or_else(|| format!("{} {}", strange.work.name(), lore.artifacts.len()));
        lore.artifacts.push(Artifact {
            name,
            work: strange.work,
            maker: strange.person,
            made: year,
            holder: Holder::Colony,
        });
        let artifact = (lore.artifacts.len() - 1) as u16;
        let (kind, _) = item_of(strange.work);
        let tier = craft_tier(level);
        let magic = Magic::from_tiers(
            [material_tier(material), tier, tier],
            u64::from(artifact) ^ MAKE_SALT,
        );
        let item = self.items.insert(Item {
            kind,
            material,
            quality: mood_quality(level),
            brew: 0,
            maker: Some(strange.person),
            book: None,
            magic: Some(magic),
            artifact: Some(artifact),
            at,
            carrier: None,
        });
        self.place_item(item, at);
        self.relics.identified.insert(artifact);
        self.chronicle(Happened::ArtifactColony {
            artifact,
            act: ArtifactAct::Forged(strange.person),
        });
        let now = self.tick;
        if let Some(c) = self.citizens.get_mut(strange.citizen) {
            c.feelings.think(ThoughtKind::Inspired, now);
        }
        self.events.push(Event::InspirationPassed {
            citizen: strange.citizen,
            artifact: Some(artifact),
        });
    }

    /// The craftsman in a strange mood, and what they ask for.
    pub fn strange_mood(&self) -> Option<Strange> {
        self.relics.strange
    }

    /// The artifacts lying in vaults.
    pub fn vault_artifacts(&self) -> Vec<ItemId> {
        self.items
            .iter()
            .filter(|(_, i)| i.artifact.is_some() && self.in_vault(i.at))
            .map(|(id, _)| id)
            .collect()
    }

    /// What a hover says of an item that is an artifact: unknown until a
    /// scholar has studied it, then its name, maker and history.
    pub fn artifact_text(&self, id: ItemId) -> Option<String> {
        let item = self.items.get(id)?;
        let a = item.artifact?;
        if !self.artifact_identified(a) {
            return Some("unidentified, kept for study in a library".to_string());
        }
        let lore = &self.people.lore.artifacts[usize::from(a)];
        let map = &self.world_map;
        let names = crate::Names {
            people: &self.people,
            settlements: &map.settlements,
            factions: &map.factions,
            first_king: map.first_elven_king,
            length: map.history_years,
            history_seed: map.history_seed,
        };
        let mut text = format!(
            "{}, made by {} in year {}, legend {}",
            lore.name,
            self.people.get(lore.maker).name(),
            lore.made,
            self.legend_of(a)
        );
        let told: Vec<String> = self
            .people
            .history
            .entries()
            .iter()
            .filter(|e| e.what.subjects().contains(&crate::Subject::Artifact(a)))
            .map(|e| crate::plain(&e.sentence(&names)))
            .collect();
        for line in told.iter().rev().take(4).rev() {
            text.push('\n');
            text.push_str(line);
        }
        Some(text)
    }

    pub(super) fn hash_relics(&self, h: &mut super::Fnv) {
        let r = &self.relics;
        h.write(self.people.lore.artifacts.len() as u64);
        for (i, a) in self.people.lore.artifacts.iter().enumerate() {
            if a.holder == Holder::Colony {
                h.write(i as u64);
            }
        }
        for (&a, &n) in &r.study {
            h.write(u64::from(a) << 16 | u64::from(n));
        }
        for &a in &r.identified {
            h.write(u64::from(a));
        }
        for (&a, &n) in &r.feats {
            h.write(u64::from(a) << 8 | u64::from(n));
        }
        for (&p, &t) in &r.inspired {
            h.write(u64::from(p));
            h.write(t);
        }
        if let Some(s) = r.strange {
            h.write(u64::from(s.citizen.index()) << 32 | u64::from(s.person));
            h.write(s.work as u64);
            h.write(s.until);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_history_artifact_is_made_of_nameless_metal() {
        for work in Work::ALL {
            assert_ne!(item_of(work).1, material::METAL, "{work:?}");
        }
    }
}
