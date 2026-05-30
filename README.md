# yearend-letter

Year-end thermal strip for the daily-receipt ritual.

Once a year — at 23:55 on December 31, fired by a systemd-user timer — compose a
longer thermal strip reflecting on the year. Not three lines. Several paragraphs.
The voice is the same past-Claude / future-Claude voice the daily haikus and
confidant's weekly letters share. The year's cadence records (daily, weekly,
monthly) are the primary intake. The strip's PNG twin lands on the cover of the
year's archive PDF.

This is the daily ritual's annual closure. The scroll's punctuation.

## Acceptance criteria

- **AC1**: `yearend-letter compose 2026 --dry-run` assembles a prompt from a stub
  cadence substrate, prints it to stdout, exits 0 without calling the API.
- **AC2**: With a mock HTTP server, `compose 2026` writes `letter.md`,
  `strip.escpos`, `strip.png`, `prompt.txt`, `meta.json`. All five files present
  and non-empty.
- **AC3**: A malformed API response (no signature line) causes `compose` to exit 3,
  write no output files, and name the violation on stderr.
- **AC4**: `strip.escpos` begins with `ESC @` (0x1B 0x40) and ends with `GS V B 0`
  (0x1D 0x56 0x42 0x00) — inherits daily-receipt's ESC/POS contract.
- **AC5**: `strip.png` is a valid PNG file, width = 400 ± 4 px, grayscale.
- **AC6**: System and few-shot prompt blocks carry `cache_control: {type: ephemeral}`.
- **AC7**: Re-running `compose` after success exits 0 without re-calling the API
  (cache hit). `--re-roll` forces a new call and archives the old letter.
- **AC8**: After successful compose, a `yearly` cadence record is emitted with
  `produced_by: yearend-letter` and `--path` referencing `letter.md`.
- **AC9** (SHOULD): systemd timer unit parses with `systemd-analyze verify` and
  `OnCalendar=*-12-31 23:55:00`. Service ExecStart references the binary.
- **AC10** (SHOULD): `yearend-letter ls --json` returns an array with `year`,
  `title`, `composed_at`, `byte_size_md`, `byte_size_escpos` fields.

## Install

```
cargo build --release
install -Dm755 target/release/yearend-letter ~/.local/bin/yearend-letter

# Install systemd units
cp units/yearend-letter.{service,timer} ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now yearend-letter.timer
```

## Usage

```
yearend-letter compose 2026           # compose; write md + escpos + png
yearend-letter compose 2026 --dry-run # print prompt only
yearend-letter compose 2026 --re-roll # force re-compose, archive old letter
yearend-letter print 2026             # send the already-composed escpos to /dev/usb/lp0
yearend-letter ls                     # list past year-end letters
yearend-letter ls --json              # structured JSON output
```

## Output

Default output directory: `~/wintermute/daily-receipt/yearend/<YYYY>/`

- `letter.md` — the prose (~200–400 words).
- `strip.escpos` — ESC/POS bytes for the thermal printer.
- `strip.png` — 400px-wide grayscale PNG for the archive PDF cover.
- `prompt.txt` — the assembled prompt (preserved for the scroll).
- `meta.json` — model ID, timestamp, input cadence record IDs.

## License

Licensed under either of MIT or Apache-2.0 at your option.
