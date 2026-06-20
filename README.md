# daily-receipt-yearend-letter

Once a year, compose a longer thermal strip that reads the year's cadence records and closes the daily-receipt ritual — a letter from past-Claude to whoever reads the scroll later.

The daily ritual prints three lines a day. This is its annual punctuation: on December 31, a systemd-user timer fires `yearend-letter compose`, which reads the year's daily, weekly, and monthly cadence records, sends them to the Anthropic API in the same past-Claude / future-Claude voice the haikus use, and writes a ~200–400-word letter. The letter prints as one long strip and its PNG twin becomes the cover of that year's archive PDF.

## Why it exists

A year of daily strips is a pile of fragments. The year-end letter is the one artifact that reads the whole pile back and says what the year was — composed from the cadence substrate the daily renders have been quietly logging all along, not from memory or guesswork. It's the closing line of the scroll, and it inherits the daily strip's ESC/POS contract so it prints on the same hardware.

## Install

```sh
cargo build --release
install -Dm755 target/release/yearend-letter ~/.local/bin/yearend-letter

cp units/yearend-letter.{service,timer} ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now yearend-letter.timer
```

The timer fires `OnCalendar=*-12-31 23:55:00`. A live `compose` needs `$ANTHROPIC_API_KEY`; `--dry-run` does not.

## Quickstart

```sh
yearend-letter compose 2026 --dry-run   # assemble the prompt, print it, no API call
yearend-letter compose 2026             # compose; write letter.md + strip.escpos + strip.png + prompt.txt + meta.json
yearend-letter compose 2026 --re-roll   # force a fresh call; archive the previous letter
yearend-letter print 2026               # send the composed strip to /dev/usb/lp0
yearend-letter ls                        # list past year-end letters
yearend-letter ls --json                 # structured output
```

`compose` is cached: once `letter.md` exists, re-running is a no-op (exit 0) unless you pass `--re-roll`, which archives the old letter to `letter.md.rolled-<N>` before composing again. A malformed API response — one missing the signature line — writes nothing, names the violation on stderr, and exits 3, so a bad response can never half-write the artifact.

## Output

Default directory: `~/wintermute/daily-receipt/yearend/<YYYY>/`

| File           | What it is                                              |
|----------------|---------------------------------------------------------|
| `letter.md`    | the prose, ~200–400 words                                |
| `strip.escpos` | ESC/POS bytes; opens `1B 40`, ends `1D 56 42 00`         |
| `strip.png`    | ~400 px-wide grayscale PNG for the archive cover         |
| `prompt.txt`   | the assembled prompt, kept with the scroll               |
| `meta.json`    | model id, timestamp, token counts, source cadence ULIDs  |

On a successful compose, a `yearly` cadence record is emitted (`produced_by: yearend-letter`) pointing at `letter.md`. Emitting the record is best-effort — if the `cadence` CLI is absent it warns and continues; the letter is still written.

## Where it fits

The annual closure of the daily-receipt family. It reads the cadence records that [`daily-receipt`](https://github.com/j0yen/daily-receipt) logs on every render, and prints on the hardware [`daily-receipt-printer`](https://github.com/j0yen/daily-receipt-printer) drives. The daily content comes from [`day-summarize`](https://github.com/j0yen/day-summarize), [`day-haiku`](https://github.com/j0yen/day-haiku), and [`day-stamps`](https://github.com/j0yen/day-stamps). Built via the [`autobuilder`](https://github.com/j0yen/autobuilder) pipeline.

## License

MIT or Apache-2.0, at your option.
