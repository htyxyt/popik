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

// Path sorting starts in snapshot order. Each contiguous group shares
// one directory record; equal paths in other blocks can have different IDs.
// Order groups by path, then sort names across all groups with equal paths.
pub(super) fn group_paths(
    table: &super::Table,
    ids: &mut Vec<usize>,
    descending: bool,
    cancelled: &(impl Fn() -> bool + Sync),
    workers: usize,
) -> Option<bool> {
    if ids.len() < 4096 {
        return Some(false);
    }
    let folder = |id| table.view(id).folder().id();
    let mut starts = Vec::new();
    let mut last = None;
    for (i, &id) in ids.iter().enumerate() {
        if i.is_multiple_of(POLL) && cancelled() {
            return None;
        }
        let current = folder(id);
        if last != Some(current) {
            // Scattered hits are cheaper to sort directly. Bound scratch space
            // even if every row has a different parent.
            if starts.len() >= ids.len() / 4 {
                return Some(false);
            }
            starts.push(i);
            last = Some(current);
        }
    }
    let by_name = |a: &usize, b: &usize| {
        table
            .view(*a)
            .lower()
            .cmp(table.view(*b).lower())
            .then(a.cmp(b))
    };
    if starts.len() == 1 {
        sort_rows(ids, &by_name, cancelled, workers)?;
        return Some(true);
    }
    let by_path = |a: &usize, b: &usize| {
        let ord = table
            .view(ids[*a])
            .parent()
            .cmp(&table.view(ids[*b]).parent());
        (if descending { ord.reverse() } else { ord }).then(a.cmp(b))
    };
    sort_rows(&mut starts, &by_path, cancelled, workers)?;
    let mut result = Vec::with_capacity(ids.len());
    let mut first = 0;
    for start in starts {
        if cancelled() {
            return None;
        }
        let id = ids[start];
        if first < result.len() && table.view(result[first]).parent() != table.view(id).parent() {
            sort_rows(&mut result[first..], &by_name, cancelled, workers)?;
            first = result.len();
        }
        let dir = folder(id);
        let mut end = start + 1;
        while end < ids.len() && folder(ids[end]) == dir {
            end += 1;
        }
        result.extend_from_slice(&ids[start..end]);
    }
    sort_rows(&mut result[first..], &by_name, cancelled, workers)?;
    *ids = result;
    Some(true)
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
