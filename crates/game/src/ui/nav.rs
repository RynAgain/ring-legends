//! What Esc and "<" step back from. The open things are listed top first,
//! so the first one is what a step back closes; a new feature adds a mode
//! and its place in the order, not another branch of a chain.

use crate::*;

/// One thing a step back can close, in the order it is closed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mode {
    /// A drag, a brush stroke or a box select in progress.
    Drag,
    /// Choosing who gets a placed stamp's room.
    Assign,
    /// The list the current-stamp button opens.
    StampMenu,
    /// The fill-area plan.
    Fill,
    /// A fix being previewed.
    Fix,
    Menu,
    Help,
    /// Linking a stockpile or a lever target.
    Link,
    KeysPage,
    SitePage,
    WorldPage,
    HistorySearch,
    HistoryStep,
    /// The hub, or a panel of the Menu.
    Hub,
    /// The citizens picked to act on together in Roles.
    Bulk,
    Category,
    Tool,
    /// The inspector.
    Inspector,
}

impl View {
    /// The open modes, the one a step back closes first.
    pub(crate) fn modes(&self) -> Vec<Mode> {
        let history = self.panel == Some(Panel::History);
        [
            (
                Mode::Drag,
                self.drag_start.is_some()
                    || self.painted.is_some()
                    || self.roles.box_start.is_some(),
            ),
            (
                Mode::Assign,
                self.pending.is_some() && self.panel == Some(Panel::Assign),
            ),
            (Mode::StampMenu, self.panel == Some(Panel::StampPick)),
            (Mode::Fill, self.fill.area.is_some()),
            (Mode::Fix, self.fix.is_some()),
            (Mode::Menu, self.menu),
            (Mode::Help, self.help),
            (Mode::Link, self.linking.is_some() || self.lever_link),
            (
                Mode::KeysPage,
                self.keys_page && self.panel == Some(Panel::Settings),
            ),
            (Mode::SitePage, self.site_page.is_some()),
            (Mode::WorldPage, self.world_page.is_some()),
            (Mode::HistorySearch, history && self.legends.searching()),
            (Mode::HistoryStep, history && self.legends.can_back()),
            (Mode::Hub, self.panel.is_some()),
            (Mode::Bulk, !self.roles.bulk.is_empty()),
            (Mode::Category, self.category.is_some()),
            (Mode::Tool, self.tool != Tool::Select),
            (Mode::Inspector, self.selected.is_some()),
        ]
        .into_iter()
        .filter_map(|(mode, open)| open.then_some(mode))
        .collect()
    }

    /// Closes one mode.
    fn close(&mut self, mode: Mode) {
        match mode {
            Mode::Drag => {
                self.drag_start = None;
                self.painted = None;
                self.roles.box_start = None;
            }
            Mode::Assign => {
                self.pending = None;
                self.panel = None;
            }
            Mode::StampMenu => self.panel = None,
            Mode::Fill => self.fill.clear(),
            Mode::Fix => self.fix = None,
            Mode::Menu => self.menu = false,
            Mode::Help => self.help = false,
            Mode::Link => {
                self.linking = None;
                self.lever_link = false;
            }
            Mode::KeysPage => self.keys_page = false,
            Mode::SitePage => self.site_page = None,
            Mode::WorldPage => self.world_page = None,
            Mode::HistorySearch => self.legends.clear_search(),
            Mode::HistoryStep => self.legends.step_back(),
            Mode::Hub => self.panel = None,
            Mode::Bulk => self.roles.bulk.clear(),
            Mode::Category => self.category = None,
            Mode::Tool => {
                self.tool = Tool::Select;
                self.status = None;
            }
            Mode::Inspector => self.selected = None,
        }
    }

    /// Steps back one level. False when there was nothing left to step
    /// back from, so the key can open the menu instead.
    pub(crate) fn back(&mut self) -> bool {
        let Some(mode) = self.modes().first().copied() else {
            return false;
        };
        self.close(mode);
        true
    }
}
