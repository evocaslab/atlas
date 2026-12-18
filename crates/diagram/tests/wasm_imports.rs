//! The committed wasm asset uses only plain import entries. `wasm-opt` with all features writes compact imports
//! (import kind 126 or 127), which Chrome rejects, so the page's layout engine never starts. A merge can bring such a
//! build back with a matching fingerprint, and the Chrome test passes where Chrome is absent: this test needs neither.
#![expect(clippy::unwrap_used, reason = "test helpers")]

/// A cursor over the bytes of a module; every read is `None` past the end.
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, tail) = self.0.split_at_checked(n)?;
        self.0 = tail;
        Some(head)
    }

    fn byte(&mut self) -> Option<u8> {
        self.take(1)?.first().copied()
    }

    /// An unsigned LEB128 number.
    fn number(&mut self) -> Option<u64> {
        let mut value = 0;
        for shift in (0..64).step_by(7) {
            let byte = self.byte()?;
            value |= u64::from(byte & 0x7f) << shift;
            if byte < 0x80 {
                return Some(value);
            }
        }
        None
    }

    fn sized(&mut self) -> Option<&'a [u8]> {
        let len = usize::try_from(self.number()?).ok()?;
        self.take(len)
    }

    fn limits(&mut self) -> Option<()> {
        let flags = self.byte()?;
        self.number()?;
        if flags & 1 != 0 {
            self.number()?;
        }
        Some(())
    }
}

/// The number of imports, or why a browser without compact imports would refuse the module.
fn plain_imports(module: &[u8]) -> Result<u64, String> {
    const CUT: &str = "the module is cut short";
    let mut rest = Bytes(module);
    if rest.take(8) != Some(b"\0asm\x01\0\0\0") {
        return Err("not a wasm module".to_owned());
    }
    while !rest.0.is_empty() {
        let id = rest.byte().ok_or(CUT)?;
        let mut section = Bytes(rest.sized().ok_or(CUT)?);
        if id != 2 {
            continue;
        }
        let count = section.number().ok_or(CUT)?;
        for index in 0..count {
            section.sized().ok_or(CUT)?;
            section.sized().ok_or(CUT)?;
            let kind = section.byte().ok_or(CUT)?;
            let skipped = match kind {
                0 => section.number().map(drop),
                1 => section.byte().and_then(|_| section.limits()),
                2 => section.limits(),
                3 => section.take(2).map(drop),
                4 => section.byte().and_then(|_| section.number()).map(drop),
                other => {
                    return Err(format!(
                        "import {index} has kind {other} (126 and 127 are compact imports)"
                    ));
                }
            };
            skipped.ok_or(CUT)?;
        }
        return Ok(count);
    }
    Ok(0)
}

/// A module with one import section holding one entry `a.<field>` of `kind`, followed by `rest`.
fn module(field: &str, kind: u8, rest: &[u8]) -> Vec<u8> {
    let mut entry = vec![1, 1, b'a', u8::try_from(field.len()).unwrap()];
    entry.extend_from_slice(field.as_bytes());
    entry.push(kind);
    entry.extend_from_slice(rest);
    let mut out = b"\0asm\x01\0\0\0".to_vec();
    out.extend_from_slice(&[2, u8::try_from(entry.len()).unwrap()]);
    out.extend_from_slice(&entry);
    out
}

#[test]
fn a_plain_function_import_passes() {
    assert_eq!(plain_imports(&module("f", 0, &[0])), Ok(1));
}

#[test]
fn a_compact_import_is_refused() {
    for kind in [0x7e, 0x7f] {
        let error = plain_imports(&module("", kind, &[1])).unwrap_err();
        assert!(error.contains("compact imports"), "{error}");
    }
}

#[test]
fn the_committed_asset_has_only_plain_imports() {
    let checked = plain_imports(include_bytes!("../assets/diagram.wasm"));
    assert!(
        checked.is_ok(),
        "crates/diagram/assets/diagram.wasm: {checked:?}. Rebuild it: just wasm-build"
    );
}
