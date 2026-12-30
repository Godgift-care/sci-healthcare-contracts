//! Spec shaking for contracts built with plain `cargo`.
//!
//! soroban-sdk 29 writes a spec entry for every type and event a contract
//! *could* use, and embeds a marker in the data section for each one it
//! *does* use. The build tool is expected to drop the unmarked entries:
//! `stellar contract build` does, and the SDK refuses to build unless
//! `SOROBAN_SDK_BUILD_SYSTEM_SUPPORTS_SPEC_SHAKING_V2` promises it will.
//! `scripts/build-wasm.sh` builds with cargo directly, so this tool keeps
//! that promise.
//!
//! What breaks without it: the unshaken spec carries types the contract
//! never touches, and `sci_voucher.wasm` grows past the 131,072-byte
//! deploy limit (161,688 bytes against 120 KB shaken).
//!
//! Usage: spec-shake <in.wasm> <out.wasm>

use std::{env, fs, process::ExitCode};

use soroban_spec::{read::parse_raw, shaking};
use stellar_xdr::{Limits, WriteXdr};

const SPEC_SECTION: &str = "contractspecv0";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    if args.len() != 3 {
        eprintln!("usage: spec-shake <in.wasm> <out.wasm>");
        return ExitCode::from(2);
    }
    match run(&args[1], &args[2]) {
        Ok(summary) => {
            println!("{summary}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("spec-shake: {}: {e}", args[1]);
            ExitCode::FAILURE
        }
    }
}

fn run(input: &str, output: &str) -> Result<String, String> {
    let wasm = fs::read(input).map_err(|e| e.to_string())?;
    let sections = split_sections(&wasm)?;

    let mut raw = Vec::new();
    for s in &sections {
        if s.custom_name(&wasm) == Some(SPEC_SECTION) {
            raw.extend_from_slice(s.custom_data(&wasm));
        }
    }
    if raw.is_empty() {
        return Err(format!("no {SPEC_SECTION} section"));
    }
    let entries = parse_raw(&raw).map_err(|e| format!("parsing the spec: {e}"))?;
    let before = entries.len();

    let markers = shaking::find_all(&wasm);
    let mut shaken = Vec::new();
    let mut after = 0;
    for entry in shaking::filter(entries, &markers) {
        shaken.extend(entry.to_xdr(Limits::none()).map_err(|e| e.to_string())?);
        after += 1;
    }

    // Rewrite the module: the first spec section gets the shaken entries,
    // any further spec sections are dropped, everything else is copied.
    let mut out = wasm[..8].to_vec();
    let mut written = false;
    for s in &sections {
        if s.custom_name(&wasm) == Some(SPEC_SECTION) {
            if written {
                continue;
            }
            written = true;
            let mut payload = Vec::new();
            write_leb(&mut payload, SPEC_SECTION.len() as u32);
            payload.extend_from_slice(SPEC_SECTION.as_bytes());
            payload.extend_from_slice(&shaken);
            out.push(0);
            write_leb(&mut out, payload.len() as u32);
            out.extend_from_slice(&payload);
        } else {
            out.extend_from_slice(&wasm[s.start..s.end]);
        }
    }
    fs::write(output, &out).map_err(|e| e.to_string())?;
    Ok(format!(
        "{input}: kept {after} of {before} spec entries, {} -> {} bytes",
        wasm.len(),
        out.len()
    ))
}

/// One top-level section: `start..end` covers the id byte, the size and
/// the payload; `payload` is where the payload begins.
struct Section {
    id: u8,
    start: usize,
    payload: usize,
    end: usize,
}

impl Section {
    fn custom_name<'a>(&self, wasm: &'a [u8]) -> Option<&'a str> {
        if self.id != 0 {
            return None;
        }
        let (len, n) = read_leb(&wasm[self.payload..self.end]).ok()?;
        let name = wasm.get(self.payload + n..self.payload + n + len as usize)?;
        std::str::from_utf8(name).ok()
    }

    fn custom_data<'a>(&self, wasm: &'a [u8]) -> &'a [u8] {
        let (len, n) = read_leb(&wasm[self.payload..self.end]).expect("checked by custom_name");
        &wasm[self.payload + n + len as usize..self.end]
    }
}

fn split_sections(wasm: &[u8]) -> Result<Vec<Section>, String> {
    if wasm.len() < 8 || &wasm[..4] != b"\0asm" {
        return Err("not a wasm module".into());
    }
    let mut sections = Vec::new();
    let mut pos = 8;
    while pos < wasm.len() {
        let id = wasm[pos];
        let (size, n) = read_leb(&wasm[pos + 1..])?;
        let payload = pos + 1 + n;
        let end = payload + size as usize;
        if end > wasm.len() {
            return Err("truncated section".into());
        }
        sections.push(Section {
            id,
            start: pos,
            payload,
            end,
        });
        pos = end;
    }
    Ok(sections)
}

fn read_leb(bytes: &[u8]) -> Result<(u32, usize), String> {
    let mut value: u32 = 0;
    for (i, b) in bytes.iter().take(5).enumerate() {
        value |= u32::from(b & 0x7f) << (7 * i);
        if b & 0x80 == 0 {
            return Ok((value, i + 1));
        }
    }
    Err("bad LEB128".into())
}

fn write_leb(out: &mut Vec<u8>, mut value: u32) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leb_round_trips() {
        for v in [0, 1, 127, 128, 300, 16_384, 131_072, u32::MAX] {
            let mut buf = Vec::new();
            write_leb(&mut buf, v);
            assert_eq!(read_leb(&buf).unwrap(), (v, buf.len()));
        }
    }

    #[test]
    fn rejects_non_wasm() {
        assert!(split_sections(b"not wasm at all").is_err());
    }
}
