//! Treaties the colony holds with factions (see 15).

use crate::MaterialId;
use crate::people::YEAR_TICKS;
use crate::settlement::{FactionId, SettlementId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum TreatyKind {
    /// A caravan every season.
    Trade,
    /// Their towns send migrants twice as often.
    Migration,
    /// Their standing with the colony stops drifting.
    Alliance,
}

impl TreatyKind {
    pub const ALL: [TreatyKind; 3] = [
        TreatyKind::Trade,
        TreatyKind::Migration,
        TreatyKind::Alliance,
    ];

    pub fn name(self) -> &'static str {
        match self {
            TreatyKind::Trade => "Trade",
            TreatyKind::Migration => "Migration",
            TreatyKind::Alliance => "Alliance",
        }
    }

    /// The standing a faction needs with the colony to agree: friendly
    /// for trade and migration, warm for an alliance.
    pub fn need(self) -> i8 {
        match self {
            TreatyKind::Trade | TreatyKind::Migration => 11,
            TreatyKind::Alliance => 51,
        }
    }

    /// Ticks a treaty runs from the day it is signed.
    pub fn lasts(self) -> u64 {
        match self {
            TreatyKind::Trade | TreatyKind::Migration => 2 * YEAR_TICKS,
            TreatyKind::Alliance => 5 * YEAR_TICKS,
        }
    }

    /// Odds that a faction standing at `standing` agrees: never below the
    /// need, then 0.6 and rising with each point above it, certain 20
    /// points over.
    pub fn odds(self, standing: i8) -> f32 {
        let over = i32::from(standing) - i32::from(self.need());
        if over < 0 {
            0.0
        } else {
            (0.6 + 0.02 * over as f32).min(1.0)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Treaty {
    pub faction: FactionId,
    pub kind: TreatyKind,
    /// The tick it runs out.
    pub ends: u64,
}

/// A town's ask of the colony: `amount` units of `material` by day `due`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ExportRequest {
    pub town: SettlementId,
    pub material: MaterialId,
    pub amount: u16,
    pub due: u64,
}
