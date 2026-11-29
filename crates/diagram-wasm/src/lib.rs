//! Bare-ABI wrapper around [`evocaslab_atlas_diagram::bridge::render_json`] for the browser.
//!
//! The page copies a UTF-8 JSON request into the module (`alloc` + write), calls `render(ptr, len)`, and gets back a
//! packed `(ptr << 32) | len` of the JSON answer, reads it, then frees both buffers with `dealloc`. No imports, no
//! `wasm-bindgen`. The pointers are plain `u32` offsets in the module's own 32-bit memory.

#![expect(
    unsafe_code,
    reason = "a raw-memory ABI between the page and the module needs raw pointers; each block states its invariant"
)]

/// Reserve `len` bytes in the module and give the page their offset.
#[unsafe(no_mangle)]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len);
    let ptr = buf.as_mut_ptr();
    core::mem::forget(buf);
    ptr
}

/// Free a buffer that `alloc` or `render` gave out.
///
/// # Safety
///
/// `ptr` and `len` must be exactly what `alloc(len)` returned (or the pair that `render` packed), freed once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dealloc(ptr: *mut u8, len: usize) {
    // SAFETY: by the contract above, `ptr` came from a `Vec<u8>` with capacity `len`; a zero length was never
    // written, so nothing is read from it.
    drop(unsafe { Vec::from_raw_parts(ptr, 0, len) });
}

/// Run one request. Input: `len` bytes of UTF-8 JSON at `ptr`. Output: `(out_ptr << 32) | out_len`, the JSON answer
/// from `evocaslab_atlas_diagram::bridge::render_json`; free it with `dealloc(out_ptr, out_len)`.
///
/// # Safety
///
/// `ptr..ptr+len` must be a readable buffer from `alloc`, filled by the page.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn render(ptr: *const u8, len: usize) -> u64 {
    // SAFETY: by the contract above the range is one live allocation of `len` initialised bytes.
    let bytes = unsafe { core::slice::from_raw_parts(ptr, len) };
    let answer = core::str::from_utf8(bytes).map_or_else(
        |e| format!("{{\"ok\":false,\"error\":\"request is not UTF-8: {e}\"}}"),
        evocaslab_atlas_diagram::bridge::render_json,
    );
    // A boxed slice has capacity == length, which is what `dealloc(ptr, len)` rebuilds.
    let out = answer.into_bytes().into_boxed_slice();
    let out_len = out.len() as u64;
    let out_ptr = Box::into_raw(out).cast::<u8>() as usize as u64;
    (out_ptr << 32) | out_len
}
