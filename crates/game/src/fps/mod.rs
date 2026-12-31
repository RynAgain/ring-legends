//! First person: walking the running fort from a citizen's eyes. It only
//! reads the world; nothing here reaches the sim but pause and speed.

mod atlas;
mod cards;
mod mesh;
mod scene;
mod view;
mod walk;

#[cfg(test)]
mod shots;
#[cfg(test)]
mod tests;

pub(crate) use view::{in_fort, plugin};
