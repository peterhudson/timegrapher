# Soak runs: several stations for hours

How many stations the app can record at once, and for how long, comes
from soak runs on real machines (#1862 acceptance 3, #1678). A run has
two halves:

- **Headless:** `core/tests/station_soak.rs` runs N synthetic stations
  through the same capture queue and drain the app uses, with no window.
  It fails a run that drops sound, glitches, falls more than 2 s behind or
  keeps less sound than it was sent. It finds the station count the core
  can carry.
- **The app:** real inputs, the window and the listening thread, with the
  soak log on. It shows what a user gets: whether every take keeps the
  sound heard, how far behind the sound comes in, and how long the window
  takes to draw while several stations listen.

## The headless half

Eight stations, each read live, for an hour, in a release build:

```sh
OTG_SOAK_STATIONS=8 OTG_SOAK_S=3600 OTG_SOAK_READ=1 OTG_SOAK_REPORT=soak-headless.jsonl cargo test --release -p timegrapher-core --test station_soak -- --nocapture
```

The header of `station_soak.rs` lists every `OTG_SOAK_*` setting. Raise
`OTG_SOAK_STATIONS` until a run fails: the last count that passed is the
headless limit on that machine.

## The app half

Start the app with `OTG_SOAK_LOG` naming a file. The app then adds one
JSON line to that file every minute while it runs, and says so in its log
("soak log: a line a minute to …"). Nothing changes in the window.

```sh
OTG_SOAK_LOG=$HOME/soak-app.jsonl cargo run --release -p timegrapher-app
```

Open a tab for each station with **+**, one microphone each, and start
listening on every station. Leave the app running for the length of the
run, the screen locked or not. The listening thread writes the lines, so
they keep coming while the window isn't drawn (its frames are then 0).

Each line holds:

| Field | What it is |
|---|---|
| `t_s` | Seconds since the app started |
| `cpu_s`, `cpu_share` | CPU seconds so far, and cores' worth over the run (Unix) |
| `rss_bytes`, `peak_rss_bytes` | Memory in use (Linux) and the most held (Unix) |
| `frames`, `frame_ms_p95`, `frame_ms_max` | The window's frames since the last line and how long they took, waiting for the app included |
| `benches` | One entry per tab, in tab order |

and for each bench:

| Field | What it is |
|---|---|
| `tab`, `station`, `input`, `listening` | The tab's name, its station (none on a take's own tab), what it listens to, and whether it does |
| `kept_s` | The sound its take holds, seconds |
| `listened_s`, `recovered` | Seconds since the log first saw it listening, and the sound its take gained over that time (1.0 = all of it) |
| `breaks`, `lost_s` | Breaks in its input since the last line (sound dropped, a jump in its timestamps, a glitch) and the sound they lost |
| `most_behind_s` | The most a block of sound came in after it was heard, since the last line: the backlog |

## What a run must show

A station count is claimed for a machine when, over the whole run:

- every bench's `recovered` stays at 1.0, give or take its breaks;
- `breaks` stays 0, or each break has a cause outside the app (a sleep the
  log shows, an input unplugged);
- `most_behind_s` stays under 2 s, as the headless run requires;
- `frame_ms_p95` stays under 50 ms (20 frames a second; a first figure,
  to be set from the first runs) while every station listens;
- `rss_bytes` levels off rather than growing with the hours.

Record each run's machine, operating system, station count, length and
those figures in #1862. The supported limits the release states come
from these numbers.
