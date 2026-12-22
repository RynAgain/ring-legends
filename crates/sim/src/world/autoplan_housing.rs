//! What the Housing part of the auto fort does. The sim already hands free
//! bedrooms to the homeless by the colony's rules, so this part sees to
//! the rules themselves and tells the player what is left: homeless
//! citizens, districts short of beds and moves waiting. A move is only
//! ever listed as pending, whatever the level, because nobody is moved
//! out of a room by itself (REVIEW 275).

use super::World;
use super::autofort::{AutoPart, PartCfg, Proposal};
use crate::{CitizenId, Command, Housing, HousingRule, LifeStage};

/// Moves put on the pending list in one pass.
const MOVES_PER_PASS: usize = 4;

const RULES_LABEL: &str = "Housing rules: family, then near work";

fn advice(label: String) -> Proposal {
    Proposal {
        label,
        at: None,
        commands: Vec::new(),
        undo: Vec::new(),
    }
}

impl World {
    fn auto_name(&self, cid: CitizenId) -> String {
        let Some(c) = self.citizens.get(cid) else {
            return "Someone".to_string();
        };
        c.person.map_or_else(
            || format!("Citizen {}", c.arrived + 1),
            |p| self.people.get(p).name(),
        )
    }

    /// Citizens the policy should house with neither a bedroom nor a
    /// dormitory bed to sleep in. Dormitory beds are not owned, so they
    /// cover that many of those without a bedroom, as Layout counts them.
    fn homeless_count(&self) -> usize {
        let unroomed = self
            .citizens
            .iter()
            .filter(|&(id, c)| {
                !c.no_housing
                    && !self.is_manual_citizen(id)
                    && self.sleeps_in(id).is_none()
                    && self.stage_of(id) != LifeStage::Baby
            })
            .count();
        unroomed.saturating_sub(self.beds_row().dorm_beds)
    }

    /// Whether a rule change was already made or undone, so it is not
    /// proposed again.
    fn rules_offered(&self) -> bool {
        self.auto_log()
            .any(|d| d.part == AutoPart::Housing && d.label == RULES_LABEL)
    }

    /// Lists the listed moves as pending items for the player. Never
    /// applies one, at any level. Skips citizens held out of housing and
    /// rooms the player assigned by hand.
    pub(super) fn surface_housing_moves(&mut self) {
        let moves: Vec<_> = self
            .housing_moves()
            .iter()
            .filter(|m| {
                let held = self.citizens.get(m.citizen).is_none_or(|c| c.no_housing);
                let hand = |z| self.is_manual_zone(z) || self.zones.get(z).is_none_or(|z| z.locked);
                !held && !self.is_manual_citizen(m.citizen) && !hand(m.from) && !hand(m.to)
            })
            .take(MOVES_PER_PASS)
            .copied()
            .collect();
        for m in moves {
            let label = format!("Move {} to a better room", self.auto_name(m.citizen));
            self.add_pending(
                AutoPart::Housing,
                Proposal {
                    label,
                    at: None,
                    commands: vec![Command::AcceptHousingMoves {
                        citizens: vec![m.citizen],
                    }],
                    undo: Vec::new(),
                },
            );
        }
    }
}

/// Default rules when only the starting ones are set, and advice on
/// homeless citizens, waiting moves and districts short of beds. The bed
/// shortfall of the colony as a whole is left to Layout.
pub(super) fn plan_housing(world: &World, _: &PartCfg) -> Vec<Proposal> {
    let mut out = Vec::new();
    if world.housing().rules == Housing::default().rules && !world.rules_offered() {
        let old = world.housing().clone();
        out.push(Proposal {
            label: RULES_LABEL.to_string(),
            at: None,
            commands: vec![Command::SetHousing {
                housing: Housing {
                    rules: vec![
                        HousingRule::Family,
                        HousingRule::NearWork,
                        HousingRule::Seniority,
                    ],
                },
            }],
            undo: vec![Command::SetHousing { housing: old }],
        });
    }
    let homeless = world.homeless_count();
    if homeless > 0 {
        out.push(advice(format!("{homeless} citizens have no bed")));
    }
    let moves = world.housing_moves().len();
    if moves > 0 {
        out.push(advice(format!("{moves} housing moves wait for a yes")));
    }
    for d in world.district_beds() {
        if d.have < d.need {
            out.push(advice(format!(
                "{} is {} beds short",
                d.name,
                d.need - d.have
            )));
        }
    }
    out
}
