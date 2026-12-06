//! Work split over threads so that the answer does not depend on how it was split.
//!
//! The numbered pieces of work are cut into runs of consecutive numbers, one run to a
//! thread, and the answers come back in the order of the numbers. Each piece draws its
//! random numbers from a stream of its own, so it gives the same answer in any thread.

use std::ops::Range;

/// Do the pieces of work numbered from 0 up to `count`, and return each thread's answer
/// in the order of the numbers.
pub fn in_parallel<T: Send>(
    count: u64,
    threads: usize,
    work: impl Fn(Range<u64>) -> T + Sync,
) -> Vec<T> {
    let threads = (threads.max(1) as u64).min(count.max(1));
    let cut = |thread: u64| count * thread / threads;
    let ranges: Vec<Range<u64>> = (0..threads)
        .map(|thread| cut(thread)..cut(thread + 1))
        .collect();
    if let [only] = ranges.as_slice() {
        return vec![work(only.clone())];
    }
    std::thread::scope(|scope| {
        let work = &work;
        let running: Vec<_> = ranges
            .into_iter()
            .map(|range| scope.spawn(move || work(range)))
            .collect();
        running
            .into_iter()
            .map(|thread| thread.join().expect("a thread of the run panicked"))
            .collect()
    })
}

/// Count over the games numbered from 0 up to `games`: each game adds to a row of `width`
/// counters, and the rows of all the threads are added up. `player` makes what one thread
/// plays its games with, so that it can keep its working space from game to game.
pub fn count<G: FnMut(u64, &mut [u64])>(
    games: u64,
    threads: usize,
    width: usize,
    player: impl Fn() -> G + Sync,
) -> Vec<u64> {
    let rows = in_parallel(games, threads, |range| {
        let mut counters = vec![0u64; width];
        let mut game = player();
        for index in range {
            game(index, &mut counters);
        }
        counters
    });
    let mut total = vec![0u64; width];
    for row in rows {
        for (sum, part) in total.iter_mut().zip(row) {
            *sum += part;
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_piece_is_done_once_whatever_the_number_of_threads() {
        for threads in [1, 2, 3, 8, 64] {
            let done = in_parallel(10, threads, |range| range.collect::<Vec<u64>>()).concat();
            assert_eq!(
                done,
                (0..10).collect::<Vec<u64>>(),
                "with {threads} threads"
            );
        }
        let halves = || |index: u64, counters: &mut [u64]| counters[(index % 2) as usize] += index;
        assert_eq!(count(1000, 7, 2, halves), [249_500, 250_000]);
        assert_eq!(count(0, 4, 2, halves), [0, 0]);
    }
}
