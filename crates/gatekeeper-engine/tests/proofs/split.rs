use super::place;
use std::num::NonZeroU32;

const FILES: usize = 3;

#[kani::proof]
#[kani::unwind(5)]
fn every_selected_file_runs_in_exactly_one_shard() {
    let times: [u64; FILES] = kani::any();
    for of in 1..=3 {
        let Some(shards) = NonZeroU32::new(of) else {
            return;
        };
        let at = place(&times, shards);
        assert!(at.len() == FILES);
        for shard in &at {
            assert!(1 <= *shard && *shard <= of);
        }
    }
}
