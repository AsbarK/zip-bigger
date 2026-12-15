// "I Built a Zip That Makes Files Bigger"
// The design is in spec-v1.md. This file is the compressor and its test bench.
//
//   zip-bigger run      --method v1                 whole test set: table + results.csv
//   zip-bigger dump     --method v1 <file> [N]      first N bytes, original beside packed
//   zip-bigger pack     --method v1 <file> <out>    pack one file
//   zip-bigger unpack   --method v1 <packed> <out>  unpack one file
//   zip-bigger baseline                             real zip on the test set: baseline.csv

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

// ───────────────────────── Version 1: references only ─────────────────────────
//
// The packed file is a run of items, one after another, with no header:
//   literal:  '#'  length (2 bytes)  that many bytes of the file
//   copy:     '@'  length (2 bytes)  distance (2 bytes)
// 2-byte numbers are stored low byte first.
mod v1 {
    const LITERAL: u8 = b'#';
    const COPY: u8 = b'@';

    // The largest number 2 bytes can hold. It caps a literal's length,
    // a copy's length and how far back a copy can point.
    const MAX: usize = 65_535;

    pub fn pack(data: &[u8]) -> Vec<u8> {
        let mut packed = Vec::new();
        let mut literal = Vec::new(); // bytes waiting to be written as one literal
        let mut pos = 0;

        while pos < data.len() {
            let (length, distance) = longest_match(data, pos);

            if length > 0 {
                write_literal(&mut packed, &mut literal);
                packed.push(COPY);
                packed.extend_from_slice(&(length as u16).to_le_bytes());
                packed.extend_from_slice(&(distance as u16).to_le_bytes());
                pos += length;
            } else {
                literal.push(data[pos]);
                pos += 1;
                if literal.len() == MAX {
                    write_literal(&mut packed, &mut literal);
                }
            }
        }

        write_literal(&mut packed, &mut literal);
        packed
    }

    // Try every earlier place, up to MAX bytes back, and count how many bytes
    // from there are the same as the bytes starting at `pos`.
    // Returns (length, distance) of the longest one. Length 0 means no match.
    fn longest_match(data: &[u8], pos: usize) -> (usize, usize) {
        let limit = (data.len() - pos).min(MAX);
        let oldest = pos.saturating_sub(MAX);
        let mut best_length = 0;
        let mut best_distance = 0;

        // Nearest place first. Only a strictly longer match replaces the best,
        // so between two equally long matches the nearest one stays.
        for start in (oldest..pos).rev() {
            let mut length = 0;
            // `start + length` may reach `pos` or go past it. That is allowed:
            // the unpacker will have written those bytes by the time it needs them.
            while length < limit && data[start + length] == data[pos + length] {
                length += 1;
            }
            if length > best_length {
                best_length = length;
                best_distance = pos - start;
            }
        }

        (best_length, best_distance)
    }

    fn write_literal(packed: &mut Vec<u8>, literal: &mut Vec<u8>) {
        if literal.is_empty() {
            return;
        }
        packed.push(LITERAL);
        packed.extend_from_slice(&(literal.len() as u16).to_le_bytes());
        packed.extend_from_slice(literal);
        literal.clear();
    }

    pub fn unpack(packed: &[u8]) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        let mut pos = 0;

        while pos < packed.len() {
            let marker = packed[pos];
            pos += 1;

            if marker == LITERAL {
                let length = read_number(packed, pos)?;
                pos += 2;
                let bytes = packed
                    .get(pos..pos + length)
                    .ok_or("a literal runs past the end of the packed file")?;
                out.extend_from_slice(bytes);
                pos += length;
            } else if marker == COPY {
                let length = read_number(packed, pos)?;
                let distance = read_number(packed, pos + 2)?;
                pos += 4;
                if distance == 0 || distance > out.len() {
                    return Err(format!("a copy points {distance} bytes back, which is not in the output"));
                }
                // One byte at a time, so a copy can reuse what it has just written.
                for _ in 0..length {
                    let byte = out[out.len() - distance];
                    out.push(byte);
                }
            } else {
                return Err(format!("unknown marker {marker} at byte {}", pos - 1));
            }
        }

        Ok(out)
    }

    fn read_number(packed: &[u8], pos: usize) -> Result<usize, String> {
        match packed.get(pos..pos + 2) {
            Some(two) => Ok(u16::from_le_bytes([two[0], two[1]]) as usize),
            None => Err("the packed file ends in the middle of a number".to_string()),
        }
    }
}

// ───────────────────────────────── Versions ───────────────────────────────────

// Every version keeps its own entry here. A newer one is added, never swapped in.
struct Method {
    name: &'static str,
    pack: fn(&[u8]) -> Vec<u8>,
    unpack: fn(&[u8]) -> Result<Vec<u8>, String>,
}

const METHODS: &[Method] = &[Method { name: "v1", pack: v1::pack, unpack: v1::unpack }];

// ───────────────────────────────── Test bench ─────────────────────────────────

// The fixed test set (testfiles/files.md).
const TEST_FILES: [&str; 8] = [
    "pg11.txt",
    "titanic.csv",
    "blue-marble.bmp",
    "blue-marble.jpg",
    "pg11.zip",
    "random.bin",
    "one-byte.bin",
    "own-code.rs",
];

const RED: &str = "\x1b[31m";
const NORMAL: &str = "\x1b[0m";

// The folder that holds Cargo.toml, testfiles and the CSV files.
fn project() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::write(path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

// Like `write`, but never replaces a file that is already there.
fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if path.exists() {
        return Err(format!("{} already exists, not overwriting it", path.display()));
    }
    write(path, bytes)
}

fn run(method: &Method) -> Result<(), String> {
    let testfiles = project().join("testfiles");
    for name in TEST_FILES {
        if !testfiles.join(name).is_file() {
            return Err(format!("test file missing: {name}"));
        }
    }

    let out = project().join("out").join(method.name);
    fs::create_dir_all(&out).map_err(|e| format!("cannot create {}: {e}", out.display()))?;

    let results = project().join("results.csv");
    let new_results = !results.exists();
    let mut csv = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&results)
        .map_err(|e| format!("cannot open results.csv: {e}"))?;
    if new_results {
        writeln!(csv, "date_time,version,file,original_bytes,output_bytes,output_div_original,round_trip,compress_ms,unpack_ms")
            .map_err(|e| e.to_string())?;
    }

    let zip_sizes = read_baseline();
    let date_time = now();

    println!("version {}   {}", method.name, date_time);
    println!(
        "{:<16}{:>11}{:>11}{:>8}{:>11}  {:<10}{:>12}{:>11}",
        "file", "original", "mine", "ratio", "zip", "round trip", "pack ms", "unpack ms"
    );

    let mut failures = 0;
    for name in TEST_FILES {
        let original = read(&testfiles.join(name))?;

        // Only the packing itself is timed, not reading or writing files.
        let started = Instant::now();
        let packed = (method.pack)(&original);
        let pack_ms = started.elapsed().as_secs_f64() * 1000.0;

        // Write it out, then read it back: sizes and unpacking use the file on disk.
        let packed_path = out.join(format!("{name}.{}", method.name));
        write(&packed_path, &packed)?;
        let on_disk = read(&packed_path)?;

        let started = Instant::now();
        let unpacked = (method.unpack)(&on_disk);
        let unpack_ms = started.elapsed().as_secs_f64() * 1000.0;

        let identical = matches!(&unpacked, Ok(bytes) if *bytes == original);
        let ratio = on_disk.len() as f64 / original.len() as f64;
        let zip = match zip_sizes.iter().find(|(file, _)| file == name) {
            Some((_, bytes)) => bytes.to_string(),
            None => "-".to_string(),
        };
        let (colour, plain, round_trip) = if identical {
            ("", "", "identical")
        } else {
            (RED, NORMAL, "DIFFERENT")
        };

        println!(
            "{colour}{:<16}{:>11}{:>11}{:>8.3}{:>11}  {:<10}{:>12.1}{:>11.1}{plain}",
            name,
            original.len(),
            on_disk.len(),
            ratio,
            zip,
            round_trip,
            pack_ms,
            unpack_ms
        );
        writeln!(
            csv,
            "{date_time},{},{name},{},{},{ratio:.4},{round_trip},{pack_ms:.3},{unpack_ms:.3}",
            method.name,
            original.len(),
            on_disk.len()
        )
        .map_err(|e| format!("cannot write results.csv: {e}"))?;

        if !identical {
            failures += 1;
            match unpacked {
                Ok(bytes) => {
                    let first = bytes.iter().zip(&original).position(|(a, b)| a != b);
                    let first = first.unwrap_or(bytes.len().min(original.len()));
                    let wrong = out.join(format!("{name}.unpacked-wrong"));
                    write(&wrong, &bytes)?;
                    println!("{RED}  MISMATCH: first different byte at {first}. Wrong output kept in {}{NORMAL}", wrong.display());
                }
                Err(message) => println!("{RED}  UNPACK FAILED: {message}{NORMAL}"),
            }
        }
    }

    if failures > 0 {
        return Err(format!("{failures} file(s) did not come back identical"));
    }
    println!("all {} files came back byte for byte identical", TEST_FILES.len());
    Ok(())
}

// The first `count` bytes of the original and of the packed output, side by side.
fn dump(method: &Method, file: &Path, count: usize) -> Result<(), String> {
    let original = read(file)?;
    let packed = (method.pack)(&original);
    let identical = matches!((method.unpack)(&packed), Ok(bytes) if bytes == original);

    println!("{}   version {}", file.display(), method.name);
    println!("original {} bytes, packed {} bytes", original.len(), packed.len());
    if identical {
        println!("round trip identical");
    } else {
        println!("{RED}round trip DIFFERENT{NORMAL}");
    }
    println!();
    println!("{:>6}  {:<33} | {}", "offset", "original", "packed");

    let longest = original.len().max(packed.len()).min(count);
    for start in (0..longest).step_by(8) {
        let end = (start + 8).min(count);
        println!("{start:>6}  {} | {}", row(&original, start, end), row(&packed, start, end));
    }
    Ok(())
}

// Up to 8 bytes as hex, then the same bytes as text ('.' if not printable).
fn row(bytes: &[u8], start: usize, end: usize) -> String {
    let slice = &bytes[start.min(bytes.len())..end.min(bytes.len())];
    let hex: Vec<String> = slice.iter().map(|b| format!("{b:02X}")).collect();
    let text: String = slice
        .iter()
        .map(|&b| if (0x20..0x7F).contains(&b) { b as char } else { '.' })
        .collect();
    format!("{:<23}  {:<8}", hex.join(" "), text)
}

// ──────────────────────────── Real zip: the answer key ────────────────────────

fn powershell(script: &str, input: &Path, output: &Path) -> Result<String, String> {
    let result = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("ZIP_IN", input)
        .env("ZIP_OUT", output)
        .output()
        .map_err(|e| format!("cannot start PowerShell: {e}"))?;
    if !result.status.success() {
        return Err(String::from_utf8_lossy(&result.stderr).into_owned());
    }
    Ok(String::from_utf8_lossy(&result.stdout).trim().to_string())
}

// PowerShell's Compress-Archive at its default level, once per file.
fn baseline() -> Result<(), String> {
    let out = project().join("out").join("zip");
    fs::create_dir_all(&out).map_err(|e| format!("cannot create {}: {e}", out.display()))?;

    let version = powershell(
        "$ErrorActionPreference = 'Stop'; \
         'Microsoft.PowerShell.Archive ' + (Get-Command Compress-Archive).Module.Version + \
         ' on PowerShell ' + $PSVersionTable.PSVersion",
        Path::new(""),
        Path::new(""),
    )?;

    let mut csv = String::from("tool,tool_version,setting,file,zip_bytes\n");
    for name in TEST_FILES {
        let zip = out.join(format!("{name}.zip"));
        powershell(
            "$ErrorActionPreference = 'Stop'; \
             Compress-Archive -LiteralPath $env:ZIP_IN -DestinationPath $env:ZIP_OUT -Force",
            &project().join("testfiles").join(name),
            &zip,
        )?;
        let bytes = read(&zip)?.len();
        println!("{name:<16}{bytes:>11}");
        csv.push_str(&format!("Compress-Archive,{version},default level,{name},{bytes}\n"));
    }
    write(&project().join("baseline.csv"), csv.as_bytes())
}

// (file, zip bytes) from baseline.csv. Empty if the baseline has not been run.
fn read_baseline() -> Vec<(String, u64)> {
    let text = fs::read_to_string(project().join("baseline.csv")).unwrap_or_default();
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let fields: Vec<&str> = line.split(',').collect();
            Some((fields.get(3)?.to_string(), fields.get(4)?.parse().ok()?))
        })
        .collect()
}

// ─────────────────────────────── Date and time ────────────────────────────────

// Rust's standard library cannot tell the local date, so ask Windows.
#[repr(C)]
#[derive(Default)]
struct SystemTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(time: *mut SystemTime);
}

fn now() -> String {
    let mut t = SystemTime::default();
    // Safe: Windows only writes into the struct we hand it, which has its layout.
    unsafe { GetLocalTime(&mut t) };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        t.year, t.month, t.day, t.hour, t.minute, t.second
    )
}

// ──────────────────────────────── Command line ────────────────────────────────

const USAGE: &str = "usage:
  zip-bigger run      --method v1
  zip-bigger dump     --method v1 <file> [N]
  zip-bigger pack     --method v1 <file> <out>
  zip-bigger unpack   --method v1 <packed> <out>
  zip-bigger baseline";

fn command(args: &[String]) -> Result<(), String> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["baseline"] => baseline(),
        [action, "--method", name, rest @ ..] => {
            let method = METHODS
                .iter()
                .find(|m| m.name == *name)
                .ok_or_else(|| format!("no version called {name}"))?;
            match (*action, rest) {
                ("run", []) => run(method),
                ("dump", [file]) => dump(method, Path::new(file), 64),
                ("dump", [file, count]) => {
                    let count = count.parse().map_err(|_| format!("N must be a number, got {count}"))?;
                    dump(method, Path::new(file), count)
                }
                ("pack", [input, output]) => {
                    let packed = (method.pack)(&read(Path::new(input))?);
                    write_new(Path::new(output), &packed)
                }
                ("unpack", [input, output]) => {
                    let unpacked = (method.unpack)(&read(Path::new(input))?)?;
                    write_new(Path::new(output), &unpacked)
                }
                _ => Err(USAGE.to_string()),
            }
        }
        _ => Err(USAGE.to_string()),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(message) = command(&args) {
        eprintln!("{message}");
        std::process::exit(1);
    }
}
