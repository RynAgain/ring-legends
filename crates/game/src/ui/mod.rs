//! The UI kit: a page is a list of blocks, one renderer draws any page.
//! Panels build pages (or old rows wrapped by `Page::from_rows`) and tests
//! read them back with `Page::flatten`, so the words and actions a test
//! sees do not depend on how a block is drawn.

pub(crate) mod fit;
pub(crate) mod float;
pub(crate) mod inspector;
pub(crate) mod links;
pub(crate) mod map;
pub(crate) mod nav;
pub(crate) mod next;
pub(crate) mod page;
pub(crate) mod render;
pub(crate) mod screen;
pub(crate) mod shell;
pub(crate) mod theme;
pub(crate) mod widgets;

pub(crate) use page::*;

#[cfg(test)]
mod coin_tests;
#[cfg(test)]
mod fit_chrome_tests;
#[cfg(test)]
mod fit_tests;
#[cfg(test)]
pub(crate) mod scroll_layout_tests;
