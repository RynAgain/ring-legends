//! The UI kit: a page is a list of blocks, one renderer draws any page.
//! Panels build pages (or old rows wrapped by `Page::from_rows`) and tests
//! read them back with `Page::flatten`, so the words and actions a test
//! sees do not depend on how a block is drawn.

pub(crate) mod nav;
// The kit is ahead of its users: later streams move more panels onto it.
#[allow(dead_code)]
pub(crate) mod page;
pub(crate) mod render;
pub(crate) mod shell;
#[allow(dead_code)]
pub(crate) mod theme;
#[allow(dead_code)]
pub(crate) mod widgets;

pub(crate) use page::*;
