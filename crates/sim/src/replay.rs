use crate::{Command, World};

/// Commands stamped with the tick they were submitted on. Replaying them on
/// an identical starting world reproduces the same world.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Replay {
    pub commands: Vec<(u64, Command)>,
}

impl Replay {
    pub fn push(&mut self, tick: u64, command: Command) {
        debug_assert!(self.commands.last().is_none_or(|(t, _)| *t <= tick));
        self.commands.push((tick, command));
    }

    pub fn run(&self, mut world: World, until_tick: u64) -> World {
        let mut next = 0;
        while world.tick() < until_tick {
            while let Some((tick, command)) = self.commands.get(next) {
                if *tick > world.tick() {
                    break;
                }
                world.submit(command.clone());
                next += 1;
            }
            world.step();
        }
        world
    }
}
