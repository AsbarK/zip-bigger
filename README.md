# zip-bigger

The file compressor from the Wrong First video **"I Built a Zip That Makes Files Bigger"**: https://www.youtube.com/watch?v=gexnKnBZP7Q

I designed the file format; the code was written from that design, in Rust, with no compression library. Every file has to come back byte for byte. It has three versions, all in `src/main.rs`:

- **v1**: references only (go back and copy). This is the one that made the photo about 3.5 times bigger.
- **v2**: v1 plus Huffman coding.
- **v3**: v2, but a copy has to be at least 6 bytes long to be worth it.

It's a learning project, not a replacement for zip. On every file in the test set it is still bigger than real zip.

## Run it

You need Rust (https://rustup.rs). The `baseline` command and the results window only work on Windows.

```
cargo run --release -- run --method v3                     # the whole test set: table + results.csv
cargo run --release -- pack   --method v3 <file> <out>      # pack one file
cargo run --release -- unpack --method v3 <packed> <out>    # unpack it again
cargo run --release -- dump   --method v3 <file> [N]        # first N bytes, original beside packed
cargo run --release -- baseline                             # real zip (PowerShell Compress-Archive) on the test set
```

`window/` is the bar chart from the video. It reads `results.csv` and `baseline.csv`: `cd window` then `cargo run --release`.

## The test set

In `testfiles/`:

| File | What it is | Source |
|---|---|---|
| `pg11.txt` | *Alice's Adventures in Wonderland* | Project Gutenberg, https://www.gutenberg.org/cache/epub/11/pg11.txt (public domain) |
| `blue-marble.jpg` | "The Blue Marble", Apollo 17, 640 × 640 | NASA, https://images-assets.nasa.gov/image/as17-148-22727/as17-148-22727~small.jpg |
| `blue-marble.bmp` | The JPG above saved as a 24-bit BMP | made from the JPG |
| `pg11.zip` | `pg11.txt` already zipped (PowerShell `Compress-Archive`, default level) | made from the text |
| `random.bin` | 100,000 random bytes (Python `random.Random(42).randbytes(100000)`) | generated |
| `one-byte.bin` | The letter `A`, 100,000 times | generated |
| `own-code.rs` | A copy of version 1's own code | this repo |

`titanic.csv` (the Titanic passenger list) is not included because its licence isn't clear. To run the full set, download it into `testfiles/` from https://raw.githubusercontent.com/datasciencedojo/datasets/master/titanic.csv (SHA-256 `4a437fde05fe5264e1701a7387ac6fb75393772ba38bb2c9c566405af5af4bd7`). `run` stops and names any file that is missing.

## Results (v3 against real zip, in bytes)

From `results.csv` and `baseline.csv`, as measured for the video:

| File | Original | v3 | Zip |
|---|---|---|---|
| pg11.txt | 174,311 | 94,978 | 61,311 |
| titanic.csv | 60,302 | 35,540 | 22,022 |
| blue-marble.bmp | 1,228,854 | 449,400 | 415,469 |
| blue-marble.jpg | 54,586 | 51,886 | 51,062 |
| pg11.zip | 61,311 | 62,308 | 61,445 |
| random.bin | 100,000 | 101,030 | 100,153 |
| one-byte.bin | 100,000 | 1,029 | 237 |
| own-code.rs | 17,378 | 9,155 | 5,487 |

All eight files came back identical.

## Licence

The code is MIT (see `LICENSE`). The test files keep their own terms: the book is public domain (Project Gutenberg), and the Blue Marble photo is NASA's.
