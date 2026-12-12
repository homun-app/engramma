// SPDX-License-Identifier: Apache-2.0

//! Platform allocator maintenance for `engramma`.
//!
//! On macOS the binary uses `mimalloc` as its global allocator. After releasing
//! a large allocation (such as the idle embedding model in `engramma serve`),
//! mimalloc keeps freed pages cached in its heaps until forced to collect and
//! return them to the OS. On other platforms the system allocator is used and
//! this module is a no-op.

#[cfg(target_os = "macos")]
extern crate libmimalloc_sys as _;

// `libmimalloc-sys` 0.1.49 compiles all of mimalloc (`static.c`), so the
// `mi_collect` symbol is always linked into `libmimalloc.a`. Its Rust binding
// sits behind the `extended` feature, which pulls in the `cty` crate; we
// declare the single symbol here directly so no crate enters `Cargo.lock`.
#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn mi_collect(force: bool);
}

/// Ask the global allocator to collect and return free pages to the OS.
///
/// On macOS this calls mimalloc's `mi_collect(true)`. On other platforms it
/// does nothing.
pub(crate) fn return_free_memory() {
    #[cfg(target_os = "macos")]
    // SAFETY: `mi_collect` takes no pointers (only a boolean `force` flag),
    // operates on mimalloc's thread-local default heap and abandoned segments,
    // and is documented as safe to call from any thread at any time.
    unsafe {
        mi_collect(true);
    }
}

#[cfg(test)]
mod tests {
    use super::return_free_memory;

    #[test]
    fn return_free_memory_is_safe_repeatedly_and_across_threads() {
        return_free_memory();
        return_free_memory();

        let t1 = std::thread::spawn(|| {
            return_free_memory();
        });
        let t2 = std::thread::spawn(|| {
            return_free_memory();
        });
        t1.join().expect(/* t */ "first thread completed");
        t2.join().expect(/* t */ "second thread completed");
    }
}
