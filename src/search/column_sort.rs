//! Sort complete result sets in place. Every key includes the row ID, so
//! workers can finish independent partitions without a merge buffer.
use std::thread;

const POLL: usize = 2048;

// A sampled pivot lets us check for a newer query while partitioning.
// Both cursors can cross many rows without swapping on ordered input.
fn partition_rows(
    rows: &mut [usize],
    compare: &(impl Fn(&usize, &usize) -> std::cmp::Ordering + Sync),
    cancelled: &(impl Fn() -> bool + Sync),
) -> Option<usize> {
    const SAMPLE: usize = 33;
    let mut sample: [usize; SAMPLE] =
        std::array::from_fn(|i| rows[(2 * i + 1) * rows.len() / (2 * SAMPLE)]);
    let pivot = *sample.select_nth_unstable_by(SAMPLE / 2, compare).1;
    let (mut lo, mut hi) = (0, rows.len());
    while lo < hi {
        while lo < hi && compare(&rows[lo], &pivot).is_lt() {
            lo += 1;
            if lo.is_multiple_of(POLL) && cancelled() {
                return None;
            }
        }
        while lo < hi && compare(&rows[hi - 1], &pivot).is_gt() {
            hi -= 1;
            if hi.is_multiple_of(POLL) && cancelled() {
                return None;
            }
        }
        if lo < hi {
            hi -= 1;
            rows.swap(lo, hi);
            lo += 1;
            if (lo.is_multiple_of(POLL) || hi.is_multiple_of(POLL)) && cancelled() {
                return None;
            }
        }
    }
    // Guard against pathological sample distributions and unbounded recursion.
    if lo.min(rows.len() - lo) < rows.len() / 16 {
        if cancelled() {
            return None;
        }
        lo = rows.len() / 2;
        rows.select_nth_unstable_by(lo, compare);
    }
    Some(lo)
}

pub(super) fn sort_rows(
    rows: &mut [usize],
    compare: &(impl Fn(&usize, &usize) -> std::cmp::Ordering + Sync),
    cancelled: &(impl Fn() -> bool + Sync),
    workers: usize,
) -> Option<()> {
    if cancelled() {
        return None;
    }
    if rows.len() <= 8192 {
        rows.sort_unstable_by(compare);
    } else {
        for (i, pair) in rows.windows(2).enumerate() {
            if i.is_multiple_of(POLL) && cancelled() {
                return None;
            }
            if compare(&pair[0], &pair[1]).is_gt() {
                break;
            }
            if i + 2 == rows.len() {
                return (!cancelled()).then_some(());
            }
        }
        let mid = partition_rows(rows, compare, cancelled)?;
        let (left, right) = rows.split_at_mut(mid);
        let parallel = if workers > 1 {
            thread::scope(|scope| {
                let task = thread::Builder::new()
                    .spawn_scoped(scope, || sort_rows(left, compare, cancelled, workers / 2))
                    .ok()?;
                let result = sort_rows(right, compare, cancelled, workers - workers / 2);
                Some(task.join().unwrap().and(result))
            })
        } else {
            None
        };
        if let Some(done) = parallel {
            done?;
        } else {
            sort_rows(left, compare, cancelled, 1)?;
            sort_rows(right, compare, cancelled, 1)?;
        }
    }
    (!cancelled()).then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn cancellation_interrupts_both_the_order_check_and_partition() {
        for reverse in [false, true] {
            let mut ids: Vec<_> = (0..150_013).collect();
            if reverse {
                ids.reverse();
            }
            let comparisons = AtomicUsize::new(0);
            let compare = |a: &usize, b: &usize| {
                comparisons.fetch_add(1, Ordering::Relaxed);
                a.cmp(b)
            };
            let stop = || comparisons.load(Ordering::Relaxed) >= 4096;
            assert!(sort_rows(&mut ids, &compare, &stop, 1).is_none());
            assert!(comparisons.load(Ordering::Relaxed) < 16_384);
        }
    }

    #[test]
    fn sorted_rows_match_a_full_sort_across_partitions() {
        for n in [8192, 8193, 32_769, 150_013] {
            let mut ids: Vec<_> = (0..n).rev().collect();
            // Force an unrepresentative sample from a nearly ordered input.
            for i in 0..33 {
                ids.swap((2 * i + 1) * n / 66, i);
            }
            for workers in [1, 2, 4] {
                let mut rows = ids.clone();
                sort_rows(&mut rows, &usize::cmp, &|| false, workers).unwrap();
                assert!(rows.into_iter().eq(0..n));
            }
        }
    }
}
