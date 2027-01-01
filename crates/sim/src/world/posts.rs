//! Colony posts: leader, manager, bookkeeper, broker, sheriff, liaison and
//! librarian (see `librarian.rs`). Each
//! has at most one holder, and a citizen holds at most one post. The citizens
//! elect the leader (see `election.rs`); the other posts are empty until the
//! player appoints someone; when its holder dies or
//! leaves it falls empty again and what it unlocks falls back.
//!
//! The noble post is not appointed: a noble arrives from the realm once
//! the colony is a village (see `nobles.rs`), and the post falls empty
//! the same way when the noble is gone.

use super::{CitizenId, World};
use crate::{Attribute, Event, LifeStage};

/// Orders a workshop may queue with no manager.
pub const UNMANAGED_ORDERS: u16 = 5;
/// Most the leader and liaison can add to a treaty answer together.
pub const MOST_PULL: f32 = 0.3;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Post {
    Leader,
    Manager,
    Bookkeeper,
    Broker,
    Sheriff,
    /// Speaks for the colony to the realms; helps envoys like the leader.
    Liaison,
    /// Sent by the realm; makes demands. Never appointed by hand.
    Noble,
    /// Looks after the library and its books.
    Librarian,
}

impl Post {
    pub const ALL: [Post; 8] = [
        Post::Leader,
        Post::Manager,
        Post::Bookkeeper,
        Post::Broker,
        Post::Sheriff,
        Post::Liaison,
        Post::Noble,
        Post::Librarian,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Post::Leader => "Leader",
            Post::Manager => "Manager",
            Post::Bookkeeper => "Bookkeeper",
            Post::Broker => "Broker",
            Post::Sheriff => "Sheriff",
            Post::Liaison => "Liaison",
            Post::Noble => "Noble",
            Post::Librarian => "Librarian",
        }
    }

    /// What holding the post gives the colony.
    pub fn unlocks(self) -> &'static str {
        match self {
            Post::Leader => "Speaks to envoys: a strong presence helps treaties",
            Post::Manager => "Workshops may queue more than a few orders",
            Post::Bookkeeper => "Exact stock counts",
            Post::Broker => "Caravans trade their goods",
            Post::Sheriff => "Keeps the peace; justice will use it",
            Post::Liaison => "Speaks to realms: a strong presence helps envoys too",
            Post::Noble => "Makes demands; meeting them keeps the realm's goodwill",
            Post::Librarian => "Looks after the library; readers learn more",
        }
    }

    /// Whether the player may name someone to the post.
    pub fn appointable(self) -> bool {
        !matches!(self, Post::Leader | Post::Noble)
    }

    /// Whether the post wants an Office zone of its own. Without one the
    /// holder still works but is a little unhappy (see
    /// [`super::mood::ThoughtKind::NoOffice`]).
    pub fn needs_office(self) -> bool {
        matches!(self, Post::Manager | Post::Bookkeeper)
    }

    /// A number for each post, for hashing and slots.
    pub fn code(self) -> usize {
        self as usize
    }
}

/// A stock count as shown with no bookkeeper: exact under 10, else to
/// the nearest 10.
pub fn blurred(n: u32) -> u32 {
    if n < 10 { n } else { (n + 5) / 10 * 10 }
}

impl World {
    /// Who holds the post, if anyone.
    pub fn holder(&self, post: Post) -> Option<CitizenId> {
        match post {
            Post::Librarian => self.librarian.holder,
            _ => self.posts[post.code()],
        }
    }

    pub(super) fn set_holder(&mut self, post: Post, holder: Option<CitizenId>) {
        match post {
            Post::Librarian => self.librarian.holder = holder,
            _ => self.posts[post.code()] = holder,
        }
    }

    pub(super) fn leave_post(&mut self, cid: CitizenId) {
        if let Some(post) = self.post_of(cid) {
            self.set_holder(post, None);
        }
    }

    /// The post a citizen holds, if any.
    pub fn post_of(&self, cid: CitizenId) -> Option<Post> {
        Post::ALL.into_iter().find(|&p| self.holder(p) == Some(cid))
    }

    pub fn has_post(&self, post: Post) -> bool {
        self.holder(post).is_some()
    }

    /// A count as the colony can read it: exact with a bookkeeper.
    pub fn counted(&self, n: u32) -> u32 {
        if self.has_post(Post::Bookkeeper) {
            n
        } else {
            blurred(n)
        }
    }

    /// Most orders one workshop may hold.
    pub fn orders_cap(&self) -> u16 {
        if self.has_post(Post::Manager) {
            u16::MAX
        } else {
            UNMANAGED_ORDERS
        }
    }

    /// Odds added to a treaty answer by a post holder's presence; none
    /// with the post empty.
    fn presence_pull(&self, post: Post) -> f32 {
        let Some(c) = self.holder(post).and_then(|l| self.citizens.get(l)) else {
            return 0.0;
        };
        0.01 * (c.mind.attribute(Attribute::Presence) - 10) as f32
    }

    /// Odds added to a treaty answer by the leader and the liaison
    /// together, never more than [`MOST_PULL`].
    pub fn envoy_pull(&self) -> f32 {
        (self.presence_pull(Post::Leader) + self.presence_pull(Post::Liaison)).min(MOST_PULL)
    }

    /// Whether the citizen may be appointed: a live adult.
    pub fn can_appoint(&self, cid: CitizenId) -> bool {
        self.citizens.get(cid).is_some() && self.stage_of(cid) >= LifeStage::Adult
    }

    pub(super) fn appoint(&mut self, post: Post, cid: CitizenId) {
        let held = self.post_of(cid);
        if !post.appointable() || !self.can_appoint(cid) || held.is_some_and(|p| !p.appointable()) {
            return;
        }
        self.leave_post(cid);
        self.set_holder(post, Some(cid));
    }

    pub(super) fn dismiss(&mut self, post: Post) {
        if !post.appointable() {
            return;
        }
        self.set_holder(post, None);
    }

    /// A post whose holder is gone falls empty, with one alert.
    pub(super) fn clear_lost_posts(&mut self) {
        self.clear_lost_crews();
        for post in Post::ALL {
            let Some(cid) = self.holder(post) else {
                continue;
            };
            if self.citizens.get(cid).is_none() {
                self.set_holder(post, None);
                self.events.push(Event::PostEmpty { post });
            }
        }
    }

    pub(super) fn posts_consistent(&self) -> Result<(), CitizenId> {
        let mut seen = Vec::new();
        for cid in Post::ALL.into_iter().filter_map(|p| self.holder(p)) {
            if self.citizens.get(cid).is_none() || seen.contains(&cid) {
                return Err(cid);
            }
            seen.push(cid);
        }
        Ok(())
    }
}
