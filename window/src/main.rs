// The size-bar window (spec-v1.md, section 5, items 5 and 6).
//
// It packs nothing. It reads results.csv and baseline.csv from the folder above
// and draws the latest recorded run of one version:
//
//   zip-bigger-window --method v1        (Esc closes it)

use macroquad::prelude::*;
use std::fs;
use std::path::PathBuf;

struct Row {
    file: String,
    original: u64,
    mine: u64,
    zip: Option<u64>, // None if baseline.csv has no line for this file
    ratio: String,
    round_trip: String, // "identical" or "DIFFERENT"
    pack_ms: f64,
    unpack_ms: f64,
}

struct Run {
    version: String,
    date_time: String,
    rows: Vec<Row>,
}

// ───────────────────────────────── Reading ────────────────────────────────────

fn read_csv(name: &str) -> Result<Vec<Vec<String>>, String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join(name);
    let text = fs::read_to_string(&path).map_err(|e| format!("cannot read {name}: {e}"))?;
    Ok(text
        .lines()
        .skip(1) // the header line
        .map(|line| line.split(',').map(str::to_string).collect())
        .collect())
}

fn number<T: std::str::FromStr>(text: &str) -> Result<T, String> {
    text.parse().map_err(|_| format!("not a number in a CSV file: {text}"))
}

fn latest_run(version: &str) -> Result<Run, String> {
    let results = read_csv("results.csv")?;
    let baseline = read_csv("baseline.csv").unwrap_or_default();

    // results.csv: date_time, version, file, original_bytes, output_bytes,
    //              output_div_original, round_trip, compress_ms, unpack_ms
    // Rows are only ever added at the end, so the last one belongs to the latest run.
    let of_version: Vec<&Vec<String>> = results
        .iter()
        .filter(|f| f.len() == 9 && f[1] == version)
        .collect();
    let date_time = of_version
        .last()
        .map(|f| f[0].clone())
        .ok_or(format!("results.csv has no run of version {version}"))?;

    let mut rows = Vec::new();
    for f in of_version.iter().filter(|f| f[0] == date_time) {
        // baseline.csv: tool, tool_version, setting, file, zip_bytes
        let zip = baseline
            .iter()
            .find(|z| z.len() == 5 && z[3] == f[2])
            .and_then(|z| z[4].parse().ok());
        rows.push(Row {
            file: f[2].clone(),
            original: number(&f[3])?,
            mine: number(&f[4])?,
            zip,
            ratio: f[5].clone(),
            round_trip: f[6].clone(),
            pack_ms: number(&f[7])?,
            unpack_ms: number(&f[8])?,
        });
    }

    Ok(Run { version: version.to_string(), date_time, rows })
}

// ───────────────────────────────── Drawing ────────────────────────────────────

// Everything is laid out on a 1920 x 1080 page.
const WIDTH: f32 = 1920.0;
const HEIGHT: f32 = 1080.0;

const BACKGROUND: Color = color(0x19, 0x19, 0x19);
const TEXT: Color = color(0xef, 0xef, 0xef);
const QUIET_TEXT: Color = color(0x9c, 0x9c, 0x9c);
const LINE: Color = color(0x30, 0x30, 0x30);
const ORIGINAL: Color = color(0x33, 0x8c, 0xed); // blue
const MINE: Color = color(0xe7, 0x66, 0x24); // orange
const ZIP: Color = color(0x00, 0xa8, 0x88); // aqua
const FAILED: Color = color(0xff, 0x55, 0x55); // red

const fn color(r: u8, g: u8, b: u8) -> Color {
    Color::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0)
}

// Left edge of the bars, and the longest a bar can be.
const BAR_X: f32 = 295.0;
const BAR_MAX: f32 = 480.0;

// Right edge of each table column.
const COLUMNS: [(&str, f32); 7] = [
    ("original", 940.0),
    ("mine", 1095.0),
    ("zip", 1250.0),
    ("ratio", 1370.0),
    ("round trip", 1540.0),
    ("pack ms", 1700.0),
    ("unpack ms", 1880.0),
];

fn text(font: Option<&Font>, words: &str, x: f32, y: f32, size: u16, ink: Color) {
    let params = TextParams { font, font_size: size, color: ink, ..Default::default() };
    draw_text_ex(words, x, y, params);
}

// Text that ends at `right` instead of starting at x.
fn text_right(font: Option<&Font>, words: &str, right: f32, y: f32, size: u16, ink: Color) {
    let width = measure_text(words, font, size, 1.0).width;
    text(font, words, right - width, y, size, ink);
}

// 1228854 -> "1,228,854"
fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

fn draw(run: &Run, font: Option<&Font>) {
    clear_background(BACKGROUND);

    text(font, &format!("Version {}", run.version), 40.0, 66.0, 48, TEXT);
    let note = format!(
        "run {}    zip = Compress-Archive, default level    ratio = mine / original",
        run.date_time
    );
    text(font, &note, 40.0, 106.0, 26, QUIET_TEXT);

    // Legend
    let mut x = 40.0;
    for (name, ink) in [("original", ORIGINAL), ("mine", MINE), ("zip", ZIP)] {
        draw_rectangle(x, 132.0, 22.0, 22.0, ink);
        text(font, name, x + 32.0, 151.0, 26, TEXT);
        x += 180.0;
    }
    text(font, "bar length: each file on its own scale", x + 20.0, 151.0, 26, QUIET_TEXT);

    // Table header
    text(font, "file", 40.0, 200.0, 26, QUIET_TEXT);
    for (name, right) in COLUMNS {
        text_right(font, name, right, 200.0, 26, QUIET_TEXT);
    }

    // One row per file: name, three bars, numbers.
    let top = 214.0;
    let row_height = ((HEIGHT - top - 10.0) / run.rows.len() as f32).min(108.0);
    let bar_height = (row_height - 24.0) / 3.0;

    for (i, row) in run.rows.iter().enumerate() {
        let y = top + i as f32 * row_height;
        draw_line(40.0, y, 1880.0, y, 1.0, LINE);

        let identical = row.round_trip == "identical";
        let ink = if identical { TEXT } else { FAILED };
        let middle = y + row_height / 2.0 + 9.0; // text baseline

        text(font, &row.file, 40.0, middle, 28, ink);

        // The longest of this file's three bars fills the full width.
        let longest = row.original.max(row.mine).max(row.zip.unwrap_or(0)).max(1);
        let bars = [(Some(row.original), ORIGINAL), (Some(row.mine), MINE), (row.zip, ZIP)];
        for (j, (bytes, colour)) in bars.into_iter().enumerate() {
            if let Some(bytes) = bytes {
                let length = bytes as f32 / longest as f32 * BAR_MAX;
                let bar_y = y + 9.0 + j as f32 * (bar_height + 3.0);
                // At least 3 pixels, so a tiny result is still visible.
                draw_rectangle(BAR_X, bar_y, length.max(3.0), bar_height, colour);
            }
        }

        let cells = [
            grouped(row.original),
            grouped(row.mine),
            row.zip.map(grouped).unwrap_or("-".to_string()),
            row.ratio.clone(),
            row.round_trip.clone(),
            format!("{:.1}", row.pack_ms),
            format!("{:.1}", row.unpack_ms),
        ];
        for (cell, (_, right)) in cells.iter().zip(COLUMNS) {
            text_right(font, cell, right, middle, 26, ink);
        }
    }
}

// ───────────────────────────────── Program ────────────────────────────────────

fn window() -> Conf {
    Conf {
        window_title: "zip-bigger: size bars".to_string(),
        window_width: WIDTH as i32,
        window_height: HEIGHT as i32,
        window_resizable: false,
        ..Default::default()
    }
}

#[macroquad::main(window)]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let run = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["--method", version] => latest_run(version),
        _ => Err("usage: zip-bigger-window --method v1".to_string()),
    };
    let run = match run {
        Ok(run) => run,
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(1);
        }
    };

    // Consolas comes with Windows. Without it, macroquad's built-in font is used.
    let font = fs::read("C:/Windows/Fonts/consola.ttf")
        .ok()
        .and_then(|bytes| load_ttf_font_from_bytes(&bytes).ok());

    while !is_key_pressed(KeyCode::Escape) {
        draw(&run, font.as_ref());
        next_frame().await;
    }
}
