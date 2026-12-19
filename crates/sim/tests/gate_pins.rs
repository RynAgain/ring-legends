//! Pins the tuned numbers the design documents state, so a drive-by edit shows.

use sim::{
    CARAVAN_STAY_DAYS, DAY_TICKS, DEMAND_FAILED_STANDING, DEMAND_MET_STANDING, PETITION_DAYS,
    UNMANAGED_ORDERS,
};

#[test]
fn the_documented_numbers_hold() {
    assert_eq!(PETITION_DAYS, 5);
    assert_eq!(CARAVAN_STAY_DAYS, 3);
    assert_eq!(DEMAND_FAILED_STANDING, 4);
    assert_eq!(DEMAND_MET_STANDING, 2);
    assert_eq!(UNMANAGED_ORDERS, 5);
    assert_eq!(DAY_TICKS, 250);
}
