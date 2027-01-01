//! First person: living in the running fort as one of its citizens. The
//! player's steps reach the sim as commands, like any other order.

mod atlas;
mod bench;
mod cards;
mod hands;
mod hud;
mod mesh;
mod orders;
mod rain;
mod scene;
mod slots;
mod view;
mod walk;

#[cfg(test)]
pub(crate) mod shots;
#[cfg(test)]
mod slab_tests;
#[cfg(test)]
mod tests;

pub(crate) use view::{in_fort, plugin};
