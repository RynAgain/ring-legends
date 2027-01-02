//! First person: living in the running fort as one of its citizens. The
//! player's steps reach the sim as commands, like any other order.

pub(crate) mod atlas;
mod bench;
#[cfg(test)]
mod blood_shots;
#[cfg(test)]
pub(crate) mod body_shots;
#[cfg(test)]
mod bone_shots;
mod cards;
mod hands;
mod hud;
mod mesh;
mod orders;
mod page;
mod plants;
mod plate;
mod rain;
mod scene;
mod slots;
mod sway;
mod view;
mod walk;
mod waves;
#[cfg(test)]
mod waves_tests;

#[cfg(test)]
mod book_shots;
#[cfg(test)]
pub(crate) mod chest_shots;
#[cfg(test)]
pub(crate) mod coin_shots;
#[cfg(test)]
mod farm_shots;
#[cfg(test)]
pub(crate) mod jewel_shots;
#[cfg(test)]
mod magma_shots;
#[cfg(test)]
pub(crate) mod mourning_shots;
#[cfg(test)]
pub(crate) mod shots;
#[cfg(test)]
mod slab_tests;
#[cfg(test)]
mod star_shots;
#[cfg(test)]
mod statue_shots;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) mod tomb_shots;

pub(crate) use view::{in_fort, plugin};
