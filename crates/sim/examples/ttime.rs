use std::collections::BTreeMap;
use std::time::Instant;
fn main() {
    for size in [65u32, 129, 257] {
        let (mut land_ms, mut full_ms) = (0.0, 0.0);
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        for seed in 0..3u64 {
            let t = Instant::now();
            let _ = sim::Atlas::generate_land(seed, size);
            land_ms += t.elapsed().as_secs_f64() * 1000.0;
            let t = Instant::now();
            let a = sim::Atlas::generate_with(seed, seed + 100, size, 250);
            full_ms += t.elapsed().as_secs_f64() * 1000.0;
            for e in a.people.history.entries() {
                let d = format!("{:?}", e.what);
                let k = d.split([' ', '{']).next().unwrap().to_string();
                *kinds.entry(k).or_default() += 1;
            }
        }
        println!("size {size}: land {:.0} ms, land+history {:.0} ms (avg of 3)", land_ms / 3.0, full_ms / 3.0);
        println!("   history only {:.0} ms; kinds (3 seeds) {:?}", (full_ms - land_ms) / 3.0, kinds);
    }
}
