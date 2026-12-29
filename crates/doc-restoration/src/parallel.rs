//! Opt-in parallelism for bit-exact decompositions.
//!
//! [`crate::restorer::Restorer`] enables the flag for the duration of one
//! `restore_image` call unless the caller pinned execution to a single thread
//! (`threads == 1`). Every decomposition used here keeps results bit-identical
//! to the sequential ones:
//!
//! - point-wise maps (`map_row_bands*`): each output element is produced by
//!   the exact same operation sequence as in the sequential code;
//! - row-local passes (horizontal box blur / dilate): each row owns its state;
//! - band-local passes (vertical box blur with fixed row bands, vertical
//!   dilate, `map_row_bands_sized`): the vertical blur re-seeds its sliding
//!   window sum at each fixed band start so every band computes the exact
//!   same element sequence as one global run, and max is exact, so
//!   band-local window state yields the same values as one global run;
//! - independent items (`map_items`): disjoint outputs collected in input
//!   order (despeckle components, inference tiles).
//!
//! Order-sensitive passes never route through this module: component labeling
//! uses a run-based union-find whose per-run and per-pixel outputs are pure
//! functions of the mask (parallel over fixed row bands), and FP reductions
//! (mask stats, tile weight accumulation) have order-defined sums.

use rayon::prelude::*;
use std::cell::Cell;

thread_local! {
    static ROW_PARALLEL: Cell<bool> = const { Cell::new(false) };
}

/// RAII guard that enables row-parallel execution on the current thread.
pub(crate) struct RowParallelGuard {
    _private: (),
}

impl RowParallelGuard {
    pub(crate) fn enable() -> Self {
        ROW_PARALLEL.with(|flag| flag.set(true));
        Self { _private: () }
    }
}

impl Drop for RowParallelGuard {
    fn drop(&mut self) {
        ROW_PARALLEL.with(|flag| flag.set(false));
    }
}

#[inline]
pub(crate) fn is_row_parallel() -> bool {
    ROW_PARALLEL.with(Cell::get)
}

/// Planes smaller than this stay sequential; splitting cannot pay off.
const MIN_PAR_ELEMENTS: usize = 1 << 16;
/// Rows per parallel band (granularity vs. scheduling overhead).
const BAND_ROWS: usize = 64;

/// Runs a row-band map over `out` (`rows` bands of `stride` elements, row-major).
///
/// `f(y0, band)` fills the contiguous rows starting at row `y0` using only
/// per-row / per-pixel math. Bit-identical to calling `f(0, out)` directly.
pub(crate) fn map_row_bands<T, F>(out: &mut [T], stride: usize, f: F)
where
    T: Send,
    F: Fn(usize, &mut [T]) + Sync,
{
    debug_assert!(stride > 0 && out.len() % stride == 0);
    if is_row_parallel() && out.len() >= MIN_PAR_ELEMENTS {
        out.par_chunks_mut(stride * BAND_ROWS)
            .enumerate()
            .for_each(|(band_idx, band)| {
                f(band_idx * BAND_ROWS, band);
            });
    } else {
        f(0, out);
    }
}

/// [`map_row_bands`] that additionally collects one summary value per band,
/// returned in band order. Bands own disjoint row ranges, so the collected
/// sequence is identical for sequential and parallel runs; only the caller
/// decides whether combining the per-band values is order-sensitive (integer
/// counts are not, FP sums are).
pub(crate) fn map_row_bands_summarize<T, U, F>(out: &mut [T], stride: usize, f: F) -> Vec<U>
where
    T: Send,
    U: Send,
    F: Fn(usize, &mut [T]) -> U + Sync,
{
    debug_assert!(stride > 0 && out.len() % stride == 0);
    if is_row_parallel() && out.len() >= MIN_PAR_ELEMENTS {
        out.par_chunks_mut(stride * BAND_ROWS)
            .enumerate()
            .map(|(band_idx, band)| f(band_idx * BAND_ROWS, band))
            .collect()
    } else {
        vec![f(0, out)]
    }
}

/// Two-output variant of [`map_row_bands`] for loops that fill two planes at once.
pub(crate) fn map_row_bands2<T, F>(out_a: &mut [T], out_b: &mut [T], stride: usize, f: F)
where
    T: Send,
    F: Fn(usize, &mut [T], &mut [T]) + Sync,
{
    debug_assert!(stride > 0 && out_a.len() % stride == 0 && out_a.len() == out_b.len());
    if is_row_parallel() && out_a.len() >= MIN_PAR_ELEMENTS {
        out_a
            .par_chunks_mut(stride * BAND_ROWS)
            .zip(out_b.par_chunks_mut(stride * BAND_ROWS))
            .enumerate()
            .for_each(|(band_idx, (band_a, band_b))| {
                f(band_idx * BAND_ROWS, band_a, band_b);
            });
    } else {
        f(0, out_a, out_b);
    }
}

/// [`map_row_bands`] with an explicit band height for passes whose per-band
/// working set (e.g. ring buffers) favors fewer, taller bands. Band boundaries
/// stay a pure function of the row index, so results are thread-count
/// independent and bit-identical to the sequential call.
pub(crate) fn map_row_bands_sized<T, F>(out: &mut [T], stride: usize, band_rows: usize, f: F)
where
    T: Send,
    F: Fn(usize, &mut [T]) + Sync,
{
    debug_assert!(stride > 0 && out.len() % stride == 0);
    if is_row_parallel() && out.len() >= MIN_PAR_ELEMENTS {
        out.par_chunks_mut(stride * band_rows)
            .enumerate()
            .for_each(|(band_idx, band)| {
                f(band_idx * band_rows, band);
            });
    } else {
        f(0, out);
    }
}

/// Maps `f` over independent `items`, in parallel when row-parallel execution
/// is enabled and the item count clears `min_items`, else sequentially.
///
/// Correct only when each item's computation is self-contained (reads shared
/// state, writes nothing shared): results are collected in input order, so the
/// output is identical either way as long as `f` is deterministic per item.
pub(crate) fn map_items<T, R, F>(items: &[T], min_items: usize, f: F) -> Vec<R>
where
    T: Sync,
    R: Send,
    F: Fn(&T) -> R + Sync + Send,
{
    if is_row_parallel() && items.len() >= min_items {
        items.par_iter().map(f).collect()
    } else {
        items.iter().map(f).collect()
    }
}

/// [`map_row_bands_sized`] variant whose SEQUENTIAL mode walks the same fixed
/// `band_rows` grid instead of collapsing to one band. Passes whose arithmetic
/// depends on where a band starts (e.g. the vertical box blur's band-local
/// sliding sums) therefore produce bit-identical output for every thread
/// configuration: each band re-seeds its state at the same rows either way.
pub(crate) fn for_row_bands_fixed<T, F>(out: &mut [T], stride: usize, band_rows: usize, f: F)
where
    T: Send,
    F: Fn(usize, &mut [T]) + Sync,
{
    debug_assert!(stride > 0 && out.len() % stride == 0);
    let total_rows = out.len() / stride;
    if is_row_parallel() && out.len() >= MIN_PAR_ELEMENTS {
        out.par_chunks_mut(stride * band_rows)
            .enumerate()
            .for_each(|(band_idx, band)| {
                f(band_idx * band_rows, band);
            });
    } else {
        for band_idx in 0..total_rows.div_ceil(band_rows) {
            let y0 = band_idx * band_rows;
            let y1 = (y0 + band_rows).min(total_rows);
            f(y0, &mut out[y0 * stride..y1 * stride]);
        }
    }
}

/// [`map_row_bands`] with an explicit work gate, for passes over small output
/// planes whose per-element work reads many input pixels (e.g. coarse-grid
/// reductions over the full-resolution image): `min_elems` compares against
/// the amount of source work instead of the output size.
pub(crate) fn map_row_bands_min<T, F>(out: &mut [T], stride: usize, min_elems: usize, f: F)
where
    T: Send,
    F: Fn(usize, &mut [T]) + Sync,
{
    debug_assert!(stride > 0 && out.len() % stride == 0);
    if is_row_parallel() && min_elems >= MIN_PAR_ELEMENTS {
        out.par_chunks_mut(stride * BAND_ROWS)
            .enumerate()
            .for_each(|(band_idx, band)| {
                f(band_idx * BAND_ROWS, band);
            });
    } else {
        f(0, out);
    }
}

/// Collects `f(y0, y1)` per row band into a `Vec` in band order, parallel when
/// row-parallel execution is enabled and `min_elems` clears
/// `MIN_PAR_ELEMENTS`. Results are order-independent per band (each band owns
/// a disjoint row range), so banding choice cannot change the concatenation.
pub(crate) fn map_bands_collect<T, F>(
    rows: usize,
    min_elems: usize,
    band_rows: usize,
    f: F,
) -> Vec<T>
where
    T: Send,
    F: Fn(usize, usize) -> T + Sync,
{
    debug_assert!(rows > 0 && band_rows > 0);
    let n_bands = rows.div_ceil(band_rows);
    if is_row_parallel() && min_elems >= MIN_PAR_ELEMENTS {
        (0..n_bands)
            .into_par_iter()
            .map(|b| {
                let y0 = b * band_rows;
                f(y0, ((b + 1) * band_rows).min(rows))
            })
            .collect()
    } else {
        (0..n_bands)
            .map(|b| {
                let y0 = b * band_rows;
                f(y0, ((b + 1) * band_rows).min(rows))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_bands_sequential_fills_every_row() {
        let mut out = vec![0.0f32; 7 * 5];
        map_row_bands(&mut out, 7, |y0, band| {
            for (i, slot) in band.iter_mut().enumerate() {
                *slot = ((y0 * 7 + i) as f32) + 1.0;
            }
        });
        for (i, v) in out.iter().enumerate() {
            assert_eq!(*v, (i + 1) as f32);
        }
    }

    #[test]
    fn row_bands_parallel_fills_every_row() {
        let _guard = RowParallelGuard::enable();
        let mut out = vec![0u32; 300 * 64 * 4];
        map_row_bands(&mut out, 4, |y0, band| {
            for (i, slot) in band.iter_mut().enumerate() {
                let idx = (y0 * 4 + i) / 4;
                *slot = idx as u32;
            }
        });
        for (i, v) in out.iter().enumerate() {
            assert_eq!(*v, (i / 4) as u32);
        }
    }

    #[test]
    fn map_items_parallel_preserves_input_order() {
        let items: Vec<usize> = (0..1000).collect();
        let compute = |&i: &usize| i * 3 + 1;
        let sequential = map_items(&items, usize::MAX, compute);
        let parallel = {
            let _guard = RowParallelGuard::enable();
            map_items(&items, 100, compute)
        };
        assert_eq!(sequential, parallel);
        assert_eq!(sequential[999], 2998);
    }
}
