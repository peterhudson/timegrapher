# Command reference

`timegrapher --help` and `timegrapher <command> --help` are always
complete and current; check them when this file and the program disagree.

Commands: `guide`, `update`, `devices`, `doctor`, `calibres`, `watches`,
`record`, `analyze`, `shape`, `profile`, `long`, `series`, `session`, `clock`,
`train`, `report`, `stand`, `regress`, `synth`. `session` (the
multi-position report) is documented in the repository's
`docs/reference/sessions.md`, `series` in `docs/reference/series.md`. How to read what
`doctor`, `session` and `series` measure, and what to do about it, is in
[findings.md](findings.md). The program states what it measured and
gives no verdict, grade, severity, advice or fault name (schema version
2 of `analyze`, `doctor`, `record`, `series` and `session` removed
them). docs/reference/agent-interface.md's row for each command is the
authoritative list of fields; this page covers what an agent reads.

**The user guide** (from version 1.3), for what the app and the commands
show and do:

```
timegrapher guide --search WORDS   the sections with these words, best first: each one's page and closest passage
timegrapher guide PAGE             a chapter ("7", "m8") or a section ("07-profile-and-scope#the-scope"), as Markdown
timegrapher guide                  the contents: every chapter, with what it covers
```

**Calibres** (from this version; `timegrapher --help` shows whether a
build has them):

```
timegrapher calibres [NAME] [--json]       the built-in calibre table: bph, lift angle, escape wheel teeth, wheel turn periods, sources
timegrapher calibres --search QUERY        the calibres that answer QUERY, best first (a name, another name or the maker: "dd 3235", "AP 3120")
timegrapher calibres export --json         every calibre's reference page as opentimegrapher.org shows it (made, specs, summary, sources)
timegrapher analyze FILE --calibre NAME    beat rate, lift angle and wheel names from the table; --bph, --lift, --escape-teeth win
timegrapher session FOLDER --calibre NAME  the same for a session: the flag, then session.toml, then the calibre, then the defaults
```

Take the lift angle from `calibres`, never from memory; a calibre with no
published lift angle shows "-" and `analyze` uses 52°. `session` also
gives, per position, the change in beat error between states of wind.

**Tick and Tock.** When talking to people, call the two sides of the
beat the **Tick** (the even beats) and the **Tock** (the odd beats), never
"A" and "B". The program can't tell which pallet stone is which: Tick is
the side that comes late over the first few seconds, or the first beat
heard where the beat error is nearer zero than 0.1 ms. Machine fields keep their own names: `even`/`odd` in
`analyze` and `shape`, `a`/`b` in `profile`, where `a` is the Tick and `b`
the Tock.

Exit codes: **0** success, **1** error (message on stderr), **2** a
usage error: an unknown flag, a missing argument, a value its flag
can't parse or holds out of its range, or flags that don't go together,
before anything is read, **3**
`regress` found the engine moved away from tg, or `regress --holdout`
could not measure a reading or found a declared holdout take with no
session file.

Input files: WAV or FLAC, any sample rate (44.1 or 48 kHz recommended),
mono or the first channel.

## The JSON envelope

Every `--json` document is one JSON object with these top-level fields,
then the command's own fields alongside them:

```json
{
  "schema": "timegrapher.analyze/3",
  "software": { "name": "timegrapher", "version": "0.1.0", "os": "linux", "arch": "x86_64" },
  "input": {
    "files": [ { "path": "dialup.wav", "recording": { "...": "from dialup.wav.json if present" } } ],
    "settings": { "bph": null, "lift_deg": 52.0, "notch_hz": [], "highpass_hz": 1500.0, "escape_teeth": 15 }
  },
  "duration_s": 120.0
}
```

- `schema` is `timegrapher.<kind>/<version>`: `analyze`, `shape`,
  `profile`, `long`, `session`, `doctor`, `devices` (and `recording` for the sidecar `doctor --save`
  writes). Within a version fields are only added; check the kind and
  version before reading, and ignore fields you don't know.
- `input.files[].recording`: when a recording has a sidecar `FILE.json`
  (written by `doctor --save`), its device and mixer settings come along,
  so you can see how it was recorded.
- `input.settings`: the options the command ran with. `bph: null` means
  it was guessed; the guessed value is in the body.

The interface is new (being added in the same change as this skill);
field names below follow the code at the time of writing.

## devices

```
timegrapher devices [--json]
```

Lists sound inputs. JSON body: `devices`: list of
`{ id, name, manufacturer, is_default, default_config, supported, kept_id, sure }`,
where each config is `{ min_channels, max_channels, min_sample_rate, max_sample_rate,
sample_format }`. `kept_id` is the id to keep an input by: on Linux a USB
card's `hw:` input by its USB port path (`alsa:usb:1-2,DEV=0`, which `--device`
takes to listen; `clock` takes `name`), so identical microphones keep their place after a restart; `sure`
is false where it can't be told from a twin. `input.host` names the audio
system (ALSA, CoreAudio, WASAPI).

Needs a build with the default `live` feature.

## doctor

```
timegrapher doctor [--device NAME] [--card N] [--seconds S] [--file WAV]
                   [--save WAV] [--apply] [--bph N] [--json]
```

| Option | Meaning |
| --- | --- |
| `--device NAME` | Input to use: part of its name or its id from `devices` (default: system default input) |
| `--card N` | Linux: ALSA card number or name whose mixer to read (default: from the device, or the only USB card) |
| `--seconds S` | How long to listen (default 10); up to twice that where sound is lost |
| `--file WAV` | Check a recording instead of listening, read with the beat rate, escapement and other settings `analyze` reads it with. A `session.toml` that can't be read is named on stderr |
| `--save WAV` | Keep what it heard, with `WAV.json` beside it (device, format, mixer settings) |
| `--apply` | Run the proposed mixer commands (Linux) and check again. **Only after the person agrees.** |
| `--bph N` | Beat rate (default: the take's, for a sound file its folder's `session.toml` lists; else guessed). `input.settings.bph` gives the one used |

JSON body:

| Field | Meaning |
| --- | --- |
| `source` | The device and format recorded (or `{ file }`) |
| `check` | The measurements (below) |
| `mixer` | Linux: `{ card, controls: [{ name, index, capture: [cur, min, max], capture_db, switch }] }` |
| `fixes` | `[{ issue, description, command?, requires_consent }]`. `command` is an argument list (Linux `amixer`); without one, `description` is instructions for the person |
| `applied` | Whether `--apply` ran the commands |
| `after` | The check repeated after applying (live only) |

`check` fields: `sample_rate`, `duration_s`, `peak_dbfs`, `rms_dbfs`,
`dc_offset`, `clipped_samples`, `bph`, `beats_expected`, `beats_found`
(peaks found: noise where `watch_heard` is false),
`tick_level_dbfs`, `noise_level_dbfs`, `tick_to_noise_db`, `signal_x`
(read it against the table in setup-and-microphone.md), `gap_rise_db`
(background rise between ticks; several dB means automatic gain),
`watch_heard`, `rate_s_per_day` (card's clock) and
`rate_corrected_s_per_day` (corrected where the recording's USB lines
apply), `beat_error_ms` with `beat_error_source` (`unlock` or `drop`):
`analyze`'s reading of the same sound, null where it gives none (no
regular beat, under 10 s not yet judged, or a co-axial's unlock not
found: a co-axial has no beat error from the drop), `not_assessed` (why there
are no figures though a watch is heard, else null),
`suggested_gain_change_db` (negative: turn down), and `issues`:
`[{ code, title, evidence }]` with `code` one of `silent`, `too_quiet`,
`clipping`, `hot`, `agc_suspected`, `no_ticks`, `sound_lost` (`doctor/2`). What each
means and how to fix it:
[setup-and-microphone.md](setup-and-microphone.md#checking-the-signal-with-doctor).

## update

```
timegrapher update [--json]
```

Asks GitHub once whether a newer release is published. JSON body
(`timegrapher.update/1`): `current`, `latest` (`version`, `url` of the
release page, `published_at`, `notes`) and `update_available`. It sends no
account or identifier, and downloads and installs nothing; the person
updates from `latest.url`. With no release published yet it says
so and exits 0, with `latest` null and `update_available` false. Exit 1
with the reason on stderr when GitHub can't be reached or is limiting
requests. Builds without
the `update-check` feature say they have no network code.

## watches

```
timegrapher watches list [--all] [--library DIR] [--json]
timegrapher watches show NAME [--library DIR] [--json]
```

The library the desktop app keeps its watches and their takes in:
`Timegrapher Data` in the home folder, or the folder `--library` names.
It only reads, so it can run while the app is open. `list`
(`watches/1`) gives each watch with its calibre, number of takes,
newest take and size, and how many takes wait in Unsorted; archived
watches only with `--all`. `show NAME` (`watch/2`) gives one watch's
details and every take, newest first, found by its name ignoring case;
`show Unsorted` gives the takes Quick Listen made. A field the user
never set is `null`; the lift angle and beat rate are the calibre's as
they are now, where it gives them, and one of the
watch's own that is out of range is `null` too. Each take's `path` (the `Folder:` line under it in
the text) is a take folder to pass to `session`, `long`, `series` or
`watches move-take`; `audio` false means the take kept only
its analysis, so it can't be measured again; `at_end` is the readings
the app showed when the take was saved, not a new analysis. A NAME that
matches no watch exits 1. With no `--library`, `list` before the app
has made its library lists no watches; a `--library` folder with no
library in it exits 1. Through the MCP server: `list_watches` and
`show_watch`.

## record

```
timegrapher record FOLDER --position P [--seconds 120] [--device NAME]
                   [--watch TEXT] [--calibre NAME] [--bph N] [--lift DEG]
                   [--wind-h H] [--temperature-c C] [--file AUDIO]
                   [--power-reserve] [--json]
timegrapher record --watch NAME [--library DIR] --position P [...]
```

Records one position for `--seconds`, then stops; it listens only while
it runs. Each run makes a take folder in FOLDER as the desktop app saves
one (`audio-001.flac`, `clock.csv`, `session.json`, `session.toml`),
checks it, and adds every take to `FOLDER/session.toml` (written on the
first take with the watch, calibre, bph and lift) with
its position and `--wind-h`, and a comment line for no regular beat or
clipping. `--temperature-c` keeps the temperature the person gives, °C, with
the take as typed in: never guess one. `timegrapher session FOLDER` then reads them all. If the session
file changed while a take recorded (another `record` into the same folder, or
an edit) and now gives another calibre, escapement, beat rate or lift, that take is not added: it
is kept on its own, and `record` exits 1, naming the take's folder.

Without a FOLDER, `--watch NAME` names a watch in the desktop app's
library (see `watches`): the session folder is made among that watch's
takes, named by the local time it started (`2026-10-22 09.15`), and the
watch's calibre, bph and lift fill in those not given (the calibre's own as
they are now where it has them). Give that new
folder (the one `session_file` is in) as FOLDER to record the next
position into the same test. Recording into the library is refused
(exit 1, before anything is made) while the app has the library open,
and so is a FOLDER that is one of a library watch's takes. With a
FOLDER, `--watch` is the owner's own words for the watch. The MCP
server's `record_position` always takes a folder.

`--power-reserve`, in place of `--seconds`, makes the run a Power
Reserve Test: it records in the one position until the watch stops (the
last beat heard before 10 minutes with none) or 80 hours pass, and
writes the run, hour by hour, to the session folder's
`power-reserve.json` (the take's own folder when the session file
doesn't list the take; a session folder keeps one test's run, so a FOLDER
that already holds `power-reserve.json` is refused, exit 1, and a test
that finishes after another one into the same FOLDER is kept on its own,
exit 1; `ending`: `stopped`, `stopped_under_noise` (no beat for 10 minutes,
after `noise_s` seconds of louder noise that may have hidden the watch: never
say it stopped at its last beat), `by_hand` (`--stop-file`), `take_ended` (the
recording ran out), `limit`, `input_failed` (an unplugged or silent sound
input), or
`stop_not_confirmed` when the live check found a stop that the saved
sound doesn't show (a beat heard less than 10 minutes before the end, or,
in a file kept before `times`, sound lost where the stop was); the app's tests can also end `plan_ended` (their test plan ended the
step, or stopped on its own), `recording_failed` or `turn_back_failed` (the stand couldn't
turn the watch back after Set Up); `stop_not_confirmed`,
`recording_failed`, `input_failed`, `turn_back_failed` and
`stopped_under_noise` are each a run at
least that long;
`run_s` in true seconds; `silent_s`, seconds listened to after the last
beat: from 30 on, don't say that the watch still ran at the end; `wind_s`, a plan Cycle's true seconds from the
plan's full wind to its first beat heard, left out at 0 (the power reserve
is `wind_s + run_s`); `wind_h`, the hours after winding the test began at, left
out at full wind (with it, `run_s` is how long the watch was heard, not its power
reserve: don't call it one); the silences of 30 s or more that the watch didn't run on through; `times`, `sound`: every
time is in seconds of the take's own sound; `hours[]`, each
measured as `session` measures a stretch, with `temperature_c`, the mean logged by a USB sensor in the hour,
left out where under nine tenths of it was logged, and no figure corrected for it; one with `start_s` is a whole round of
the stand's positions, or with `mean_of.rounds` 0 a part round with no figure,
from `start_s` for `span_s` seconds: say its time from those, not from `hour`).
Without a FOLDER the test
is one take in the watch's `takes/`, as the app files one: the
recording itself, in a folder named by the date and time and "Power
Reserve", holding its own `session.toml` and `power-reserve.json`. The `--json` document
adds `power_reserve` with the same contents (null, and no file, where the
sound couldn't be read as a watch's: the take is kept, with no run), and `session FOLDER --json`
gives it too whenever the folder holds `power-reserve.json`. Take the values
from there: for v1.2.1's sake the file itself keeps `plan_ended`,
`turn_back_failed`, `stopped_under_noise` and `unlock_too_faint` as `true` beside the nearest value
v1.2.1 knows (`"plan_ended": true, "ending": "take_ended"`), and
`rate_guessed` as `true` with no `reason`.
Where the
run's `cycle` says the stand turned the watch through positions, `session`
gives one reading for each position over all its visits: `wind_h` is null
and `run` says the run it is over (`text`, `visits`, `middle_h`), so don't
call it a reading at full wind, and pass on `report.run_note` where there is one.
Where `report.test_note` is there, say it before the figures. Either the take's test was
stopped before it measured any position, so the figures are the sound's, not a test's, or
the take is a Complication Test's (`report.complication`) and it gives On less Off, or why
there is none. Nothing is averaged for such a take: don't average its readings yourself.

JSON body (`record/3`): `take`, `library_watch` (null when FOLDER was
given), `session_file`, `position`, `wind_h`, `temperature` (left out when not given),
`seconds` (the sound recorded), `source`, `sample_rate`, `check` (`watch_heard`,
`timing_scatter_ms`, `timing_scatter_fraction`, `bph` (null where no
regular beat is heard and no rate was set), `beats_found` (0 where no
regular beat is heard), `beats_expected` (in the seconds measured; null where no beats are counted), `rate_s_per_day`, `amplitude_deg`, `beat_error_ms`,
`beat_error_source` (`unlock` or `drop`), `clipping`, `caveats[]`: where no watch is heard, `no_watch` with its
`reason` (none for `no_beat_sound`), and `set_rate_disagrees` with the rate `heard` where the take
beats at another rate than the one set, and, a watch heard or not, `other_rate_heard`, another watch left out of the beats), and `input.settings.lift_from` says where the lift angle
came from: `given`, `take` (the session file's, for a later take),
`calibre` or `default`. When no regular beat was found or the ticks clipped, record
that position again. `--bph` or `--lift` that disagree with the
folder's session file are an error. `--file` reads a recording instead of
the microphone.

## analyze

```
timegrapher analyze FILE [--bph N] [--lift DEG] [--notch HZ,HZ,...]
                    [--highpass HZ] [--escape-teeth N]
                    [--beats CSV] [--windows CSV] [--trend CSV] [--json]
```

FILE is a WAV or FLAC file, or a take folder holding one, read as that
file with the take's session file (calibre, lift, beat rate); a take
folder of several recordings exits 1 asking for one of them, or `session`
or `long` for the whole take. `shape` and `profile` take a folder the same
way.

| Option | Default | Meaning |
| --- | --- | --- |
| `--bph` | guessed | Beat rate. Guessed from 12,000, 14,400, 17,280, 18,000, 19,800, 21,600, 25,200, 28,800, 36,000, 43,200, 72,000 |
| `--lift` | 52 | Lift angle, degrees; amplitude scales with it |
| `--notch` | none | Steady tones to remove, Hz (mains hum, whines) |
| `--highpass` | 1500 | High-pass corner, Hz |
| `--escape-teeth` | the calibre's | Escape wheel teeth, used to name periodic components. With neither, no escape wheel is named |
| `--beats` | | CSV, one row per beat: `index,time_s,quality,residual_us`. `quality` is how well the beat matches the watch's beat sound: about 1 for a typical beat, near 0 for a lost one. Only beats over 0.4 are timed from. A beat that was followed but lay off the watch's line is given just under 0.4, written `0.400`, and the rate leaves it out (core `Beat::is_good`, `Beat::is_tracked`). `residual_us` is the beat's distance from the fitted line, µs |
| `--windows` | | CSV of rate (10 s windows) and amplitude (2 s windows): `kind,start_s,end_s,rate_s_per_day,beat_error_ms,beat_error_unlock_ms,amplitude_even_deg,amplitude_odd_deg,unlock_even_ms,unlock_odd_ms,drop_even_ms,drop_odd_ms,clock_ppm` (`unlock_*` and `drop_*`: where the unlock and the drop fall on each side). Rates are on the headline's clock: `clock_ppm` is the correction's ppm, blank on the sound card's clock, as in `--trend`. A figure the headline withholds is empty: the rate off every standard rate on Auto (`off_standard_rate`); where no regular beat is found, no rows |
| `--trend` | | CSV of the readings over time, as the app's charts read them: `t_s,average_s,rate_s_per_day,amplitude_deg,amplitude_even_deg,amplitude_odd_deg,beat_error_unlock_ms,beat_error_ms,heard,clock_ppm`. Each row is the reading over the `average_s` seconds (`--trend-average`, 10 by default) up to `t_s`. `beat_error_unlock_ms` is read from the unlock, `beat_error_ms` from the drop. `heard` is whether a watch is heard in that reading (core `TrendReading::heard`); it can be `true` with the figures empty, as where too few beats are heard to fit, so `true` doesn't mean the row has a rate. A row has no figures, and `heard` is `false`, until about a whole averaging time and at least 10 s have been heard since the start or a break: that is waiting, not a watch missing. `clock_ppm` as in `--windows` |

`--beats`, `--windows` and `--trend` exit 2, before anything is read or
written, when they name the recording read, a file of its take (its
session file, record, clock log, test marks, sidecar, analysis or another
recording), or each other. A hard link to one of those files counts as
that file, except in the analysis. `shape --templates`, `profile --svg`
and `record --file FILE --live JSON` are held to the same, and so is
`doctor --file FILE --save WAV` where a file is already there, or where
the WAV was kept as FLAC.

JSON body:

| Field | Meaning |
| --- | --- |
| `duration_s`, `sample_rate` | The recording |
| `bph` | Beat rate used; null where `watch_heard` is false and no rate was set (`analyze/3`) |
| `beats_found` | Ticks found; compare with `duration_s × bph / 3600`. 0 where `watch_heard` is false (`analyze/3`): no beats of a watch were found, so `beats_found_fraction` is 0 and `beats_missing` is set |
| `watch_heard` | False when no regular beat is found; show none of the other numbers. With the `no_watch` reason `scatter` or `no_beat_sound`, the beats are no steadier than noise (an empty stand, a stopped watch): say no watch was heard. With `too_short`, the beats were regular but no run lasted 10 s: say so, and ask for a longer recording. With `skips_places`, the watch beats at another rate than the one read at: check the beat rate set; where `set_rate_disagrees` is there too, its `heard` is the rate to read at. With `rate_guessed`, no beat rate was set or settled on, and the beats are too uneven to tell from noise at the one guessed: read it again with the beat rate set, or bring the microphone closer. With `every_second_beat`, only every second beat is heard: bring the microphone closer, and check the beat rate set |
| `caveats[]` | What limits how far the readings can be trusted, each with a `code`: `no_watch` (`reason`: `scatter`, `no_beat_sound`, or `too_short`, the beats came in regular runs, but none that began after a pause, a cut or the recording's start lasted the 10 s a reading needs, or `skips_places`, the beats were regular but fall on only some places of the beat rate's grid, or a third of a beat early and late in turn, as a watch beating at another rate does, or `rate_guessed`, at a rate only guessed the scatter is 0.35% of a beat or more, or there is none, or `every_second_beat`, every second beat came regularly and the beats between weren't heard), `set_rate_disagrees` (`heard`), `other_rate_heard` (`heard`, `from_s`, `to_s`: a stretch heard at another beat rate than its take's, left out of the readings; a `session` position that is all such a stretch has none), `short_span` (`span_s`), `clipped` (`fraction`), `beats_missing` (`fraction`), `lift_unknown`, `coaxial_estimate`, `coaxial_beat_error` (`why`, when there is no beat error), `faint_sides_withheld` (`sides`, `windows`: sides whose unlock was too faint to read, left out of the amplitude and beat error), `amplitude_out_of_range` (`sides`, `windows`, `two_sided`, `windows_in_span`: no amplitude, because too few windows read both sides inside 100° × lift / 70 to 380° at the lift angle used), `unlock_too_faint` (`windows`, `two_sided`, `windows_in_span`: no amplitude, because in `windows` windows the unlock was too faint to tell from noise), `drop_not_apart` (`sides`, `windows`: sides left out of the amplitude because their drop was not distinct from the sound before it), `clock_unknown`, `breaks` (`count`), `sides_by_count` (`count`), `beat_error_as_size`; a `session` reading's measurement can also carry `masked` (`seconds`) and `clock_sources_disagree` (`usb_ppm`, `log_ppm`, `log_ppm_sd`), which `long` and `series` carry too. Empty when nothing does; what each means and what to do is in [findings.md](findings.md#what-limits-the-readings-caveats) |
| `beats_found_fraction`, `timing_scatter_fraction` | Beats found over the beats the length holds; the median timing scatter as a share of the beat (0.02 or more, or 0.0035 or more at a rate only guessed: no regular beat) |
| `confidence` | `rate`, `amplitude`, `beat_error`, each `se`: one standard error in the reading's unit. Null when no regular beat is found, and each also null until the recording holds 30 of its values: about 300 s of beats for the rate (every other 10 s window), so a recording of a minute or two has no rate ±, and about 60 s for the amplitude and beat error (2 s windows) |
| `shape` | The Tick (`even`) and the Tock (`odd`), each `windows_measured`, `share_with_sound_1`, `share_with_sound_2`, `i12_ms`, `i13_ms`, `ratio13`, `tail_ratio`; and `beat_error_first_quarter_ms`, `beat_error_last_quarter_ms`, `beat_error_quarter_windows`. Read with [tick-shape.md](tick-shape.md#rules-for-possible-faults). Null when no regular beat is found |
| `rate_s_per_day`, `overall.rate_s_per_day` | Rate over the whole file, + gains: the headline rate the text leads with (`analyze/3`). One fit over every beat; from 35 min heard, the time gained over the time heard, as `long` gives it (#3490). Corrected for the sound card's clock where the document has a `clock` block (the same figure as `clock.rate_s_per_day`); with none, **uncalibrated**: the sound card's clock error (1–4 s/d typical) is included |
| `rate_card_s_per_day` | The same rate on the sound card's clock, as tg reads it (`analyze/2` called this `rate_s_per_day`) |
| `beat_error_unlock_ms` | Signed, measured from the unlock; null when the unlock wasn't found or wasn't consistent (then the drop is chosen) |
| `beat_error_source` | `unlock`, `drop` or null: which figure is the beat error to quote (report its absolute value), with the caveat `beat_error_from_drop` (and its `why`) when the drop; null, no beat error was read. See SKILL.md item 4 |
| `overall.beat_error_ms` | Signed beat error measured from the drop (positive: even beats late): the mean of the fits of the run's short slices, so a changing rate isn't read as beat error (#4650, #4828); differs from the unlock figure when Tick and Tock take different times from unlock to drop. Across a break (in a `session` reading, also across a masked stretch) where the sign turns over, both beat errors are given as positive sizes, and the caveat `beat_error_as_size` says so: name no side from the sign then. The beat error to quote when `beat_error_source` is `drop`. `null` beside a rate where only one side of the watch is heard |
| `overall.period_s` | Beat period, from the same fit or time gained as the rate |
| `overall.jitter_us`, `jitter_us` | Scatter of single beats, microseconds: the median within 10 s windows, the same figure in both |
| `overall.beats_used` | Beats in the fit |
| `rate_p05`, `rate_p95` | 5th and 95th percentile of the rate in 10 s windows: how much the trace wanders. On the sound card's clock, like `rate_card_s_per_day`; correct them with the `clock` block's `ppm`, as `rate_s_per_day` is corrected, before setting them beside it |
| `amplitude_deg` | Median amplitude, degrees |
| `amplitude_even_deg`, `amplitude_odd_deg` | Per side (the two pallet stones) |
| `lift_deg` | Lift angle used |
| `timing_periods`, `amplitude_periods` | Up to five periodic components: `{ period_s, power, prominence, resolution_s, wheel }`. `power` is the fraction of variance explained; `resolution_s` is the search's resolution at that period (period² over the span searched); `wheel` is a wheel whose turn is within `resolution_s` or 1% of the turn, whichever is wider, the rule `long` names wheels by. A hint only on a short file: confirm with `long` |

`overall` is null when there weren't enough clean beats to fit.
Amplitudes outside 100° × lift / 70 (the lowest the unlock search
reaches at the lift used; 74° at 52°) to 380° are discarded as
implausible and come back null.

## shape

```
timegrapher shape FILE [--bph N] [--lift DEG] [--notch HZ,...] [--highpass HZ]
                  [--templates CSV] [--json]
```

`--templates` writes the averaged even and odd tick, `time_ms,even,odd`.
How to read it: [tick-shape.md](tick-shape.md).

`shape` reads the file as `analyze` does: the same beats, with the same
sides, so `even` and `odd` are `analyze`'s Tick and Tock. The text's
amplitude row is `analyze`'s amplitude of each side, read over its 2 s
amplitude windows rather than from these templates, so the
whole-recording columns give none. Under it are the caveats `analyze`
gives that amplitude, in its words (such as a co-axial's estimate).
Where `analyze` finds no regular beat, `shape` says so in `analyze`'s
words and prints no table; its JSON then has no window and every figure
null.

JSON body: `even` and `odd` (one per side), `windows` (each 2 s window's
`{ start_s, end_s, even, odd }` shapes), `template_start_ms`.

Each side: `windows` (median of each measure over the 2 s windows: the
better reading of timing), `whole` (measured on the whole-recording
average: best for faint extra events), `windows_measured`,
`windows_with_1`, `windows_with_2`, `windows_with_extra_pre`,
`windows_with_extra_post`, and `spread` `{ beats, i13_ms, i13_sd_us }`
(beat-to-beat spread of the 1-to-3 interval).

Each shape (times in ms from the unlock edge; levels relative to the
template's floor):

| Field | Meaning |
| --- | --- |
| `unlock_to_drop_ms` | What amplitude is computed from |
| `unlock_at_ms` | Unlock edge from the beat's reference point |
| `t1_ms`, `t2_ms`, `t3_ms` | Each sound halfway up its rise (null if not found) |
| `peak1_ms`, `peak2_ms`, `peak3_ms` | Each sound's peak |
| `i12_ms`, `i23_ms`, `i13_ms` | Intervals between sounds |
| `level1`, `level2`, `level3`, `ratio13`, `ratio23` | Sound levels and their ratios to the drop |
| `valley12`, `valley23` | Lowest point between two sounds against the quieter: 0 well separated, 1 no dip |
| `fill12`, `fill23` | Mean level between two sounds against their mean |
| `tail_ratio` | Mean level 3–15 ms after the drop peak against the drop |
| `noise_ratio` | Noise between beats against the silence before the unlock |
| `rises` | Rises from unlock to drop, counting the drop: 3 is textbook |
| `extra_pre`, `extra_post` | Extra sounds before 1 / after 3: `[{ t_ms, level }]` |

## profile

```
timegrapher profile FILE [--at S] [--span S] [--bph N] [--lift DEG]
                    [--notch HZ,...] [--highpass HZ] [--json] [--svg FILE]
```

The median sound of the Tick and of the Tock over a stretch of the
recording (`--at` seconds in, `--span` seconds long; defaults 0 and 10),
with the marks the engine measured on it: the unlock, the drop and its
peak, and the three sounds. **Use it when amplitude or beat error look
wrong** (implausibly high or low, the Tick and the Tock amplitudes far
apart, a beat error that doesn't match what you hear): it shows which
sound the engine took as the unlock and which as the drop. A movement in
a plastic holder, a case that rings, or a quiet first sound can put a mark
on the wrong sound, and the amplitude follows it. `--svg` draws both
envelopes with the marks, for a person to look at. Pick a quiet stretch
(`--at`) away from handling noise.

JSON body: `a` (the Tick) and `b` (the Tock), each null where no beats
are clean enough, or where no watch is heard or not yet under 10 s (the
text then says `analyze`'s line for it: no regular beat found, or
regularity not assessed), and otherwise with:

| Field | Meaning |
| --- | --- |
| `beats` | Beats averaged in the stretch |
| `t0_ms`, `step_ms` | Time of the first envelope point and the spacing; all times in ms from the beat |
| `median`, `p10`, `p90` | The envelope point by point: median, and 10th and 90th percentiles across beats (a wide band means the sound varies from beat to beat) |
| `floor` | Background level |
| `unlock_ms`, `drop_ms`, `peak_ms` | The engine's marks: amplitude comes from unlock to drop |
| `sound1_ms`, `sound2_ms`, `sound3_ms` | The three sounds (unlock, impulse, drop) |
| `amplitude_deg` | Amplitude from these marks at `--lift` |

Read it as: the unlock mark should sit at the start of the first small
sound, not on noise before it or on the second sound; the drop on the
start of the big last sound. If the Tick and the Tock marks differ by much
more than their sounds do, the engine has picked different sounds on the
two sides; report that rather than the amplitude.

## long

```
timegrapher long FILES... [--clock LOG] [--device NAME] [--card-ppm PPM]
                 [--bph N] [--lift DEG] [--notch HZ,...]
                 [--highpass HZ] [--escape-teeth N] [--wheel "NAME=SECONDS"]...
                 [--calibre NAME] [--out DIR] [--json]
```

`FILES` are read as one continuous recording in the order given; a folder
stands for its WAV and FLAC files in name order. `--clock` is the
sound-card calibration log. The recording's USB lines come before all of
these and set the rate where it has them. Without them, a log corrects
where it has 10 entries or more and measures the card to 20 ppm. Without a
log that can, `--card-ppm` corrects for a
card that many ppm fast (negative if slow); else `--device` uses the
clock error stored for that input, named by its name or its id from
`clock list`, and is an error when none is stored or when several stored
inputs share that name;
else the session file's `card_ppm_fast`, else the error stored for the
input the recording names; the log then gives the pauses only. With none of these the rates are on the sound
card's clock, uncorrected. `--wheel` names another wheel by its period
(repeatable); `--calibre` names periodic changes after that movement's
wheels. With no calibre, no wheel is named but `--escape-teeth`'s and
`--wheel`'s, and `input.settings.reference_lines` gives 1 min and 1 h
(`label`, `period_s`) as periods to mark, not wheels. The lift angle is
`--lift`, else the calibre's when `--calibre` is given, else the one in a
take folder's `session.toml` or `session.json`, else 52°. Only stretches a
watch is heard in are read, as for `series`; `input.settings.masked` lists
those left out, with any masked by hand or settling, in seconds. Output folder (default `<recording>_long/` beside it):
`report.html`, `summary.json` (the same as `--json`), `beats.csv`
(`index,time_s,true_time_s,quality`, `quality` as in `analyze --beats`), `amplitude.csv`
(`start_s,end_s,true_start_s,even_deg,odd_deg,beat_error_ms,beat_error_unlock_ms`),
`slices.csv`
(`start_s,end_s,rate_s_per_day,beat_error_ms,beat_error_unlock_ms,amplitude_deg`),
`folds.csv`
(`series,period_s,phase,mean,shape,unit`). Progress goes to stderr.

JSON body:

| Field | Meaning |
| --- | --- |
| `duration_s` | The stretch read, on true time: the clock's correction and any gaps in; not the take's length, which the text's `Recording` line gives as its sound, frames ÷ sample rate on the sound card's clock, #2351 |
| `sample_rate`, `bph`, `lift_deg` | The recording and settings; `bph` is null where no regular beat is heard and no rate was set (`long/2`) |
| `beats_found`, `clean_fraction` | Beats, and the fraction matched well; both 0 where no regular beat is heard, or while the verdict still waits (under 10 s of beats), and `beats.csv` then has no rows (`long/2`) |
| `clock` | Null, or `{ points, rejected, span_s, ppm, rate_error_s_per_day, residual_ms, tracks_drift }`. `ppm` positive: sound card fast. `rate_error_s_per_day` is what the card adds to an uncorrected rate: negative for a fast card, whose rates read slow |
| `overall` | As for `analyze` (rate corrected when `clock` is given), except that `rate_s_per_day` and `period_s` are the time gained over the time heard at every length, from the phase at each stretch's ends (#2093); `analyze` and `session` read it so from 35 min heard (#3490). `jitter_us` is the median within 10 s windows, as `analyze` gives it (#3643) |
| `rate_p05`, `rate_p95` | Spread of the rate over slices of about 1/400 of the run |
| `amplitude_deg`, `amplitude_p05`, `amplitude_p95` | Median and spread |
| `caveats[]` | `sides_by_count` (`count`), `beat_error_as_size` (the take's beat errors and the slices' are sizes, positive, not signed) and `beat_error_from_drop` (`why`; the unlock's is null) as for `analyze`, and `clock_sources_disagree` as for a `session` reading; empty when none. The printed summary's `Sides`, `Conditions` and `Beat error` lines say the same |
| `rate_periods`, `amplitude_periods` | Components found: `{ period_s, resolution_s, significance, harmonics, explained, peak_to_peak, wheel, nearest_wheel }`; a rate cycle at the period of an amplitude cycle also has `note`, that some or all of it may not be the rate: say so with its size |

Component fields: `significance` is −log10 of the false-alarm chance (2 =
1%, 65 = 1e-65); `harmonics` 1 for a smooth wave, up to 8 for a short
sharp event; `explained` the fraction of the detrended variation;
`peak_to_peak` in s/d (rate) or degrees (amplitude); `wheel` the matching
wheel's name or null; `nearest_wheel` `[name, percent_off]`, null past
10% of the nearest wheel's turn. How to read
it: [long-runs.md](long-runs.md).

## series

```
timegrapher series FILES... [--clock LOG] [--bph N] [--lift DEG]
                   [--calibre NAME] [--reading S] [--views] [--maps] [--json]
```

Is the take steady? Reads rate, amplitude and beat error in time order
(readings of `--reading` seconds, default 10) and gives each a
`headline` (what the tests detected, as facts with their statistics),
`unlock_hopping`, and the tests behind it, plus `rate_amplitude` (the
rate against the amplitude, always given) and `findings[]` (`code`,
`series`, `title`, `evidence`) (`series/3`).
`--calibre` names periodic changes after that movement's wheels (with
no calibre, only `--escape-teeth`'s and `--wheel`'s, as for `long`); a
name not in the table is an error that points to `timegrapher calibres
--search`, and one several calibres share is an error that lists them, as
for `analyze` and `record`. The lift angle and the
wind (`--wind-h`) are the flag's, else the take's own, as for `long`.
`FILES` are read as for `long`. The clock is the recording's USB
lines, else `--clock` where it can correct (10 entries or more, to 20 ppm),
else the session file's `card_ppm_fast`, else the error stored for the
input the recording names, else none (`series` has no `--card-ppm` or `--device`). The beat
error series is the unlock's; where the drop fit's sign turns over
across a break, its readings, and so its median and the tests on them,
are sizes, given as positive. `caveats[]` holds `sides_by_count`
(`count`) and `beat_error_as_size` as for `analyze`, and
`clock_sources_disagree` as for a `session` reading, and printed `Sides`
and `Conditions` lines say the same. `--views` (with `--json`) adds the
chart data the app's Steadiness pane draws; `--maps` (with `--json`)
adds `time_frequency[]`, an STFT and a synchrosqueezed wavelet map of
each series against time (about 1.6 MB on a 2 h take; the repository's
`docs/reference/series.md`).
How to read the statistics: [findings.md](findings.md#series-and-long-is-it-steady).

## train

```sh
timegrapher train [--calibre NAME] [--bph N] [--escape T/L] [--fourth T/L] [--third T/L] [--centre T/L] [--barrel T] [--period ARBOR=S,...] --json
```

Works out each wheel's turn from the tooth and leaf counts a watchmaker
counts on the bench (T/L: the wheel's teeth, the leaves of the pinion on
the same arbor), starting from a calibre's counts where `--calibre` is
given; each flag replaces that arbor's. With no beat rate, it works it
out from a known period (`--period fourth=60`) and the counts between
that wheel and the escape wheel. Nothing is saved. Use
it when someone has counted a train the calibre table lacks, or doubts
one: a wheel whose two sides disagree has a `clash`, and a blank one says
in `needs` which count would fill it. `docs/reference/agent-interface.md`'s
`train` row lists every field.

## report

```
timegrapher report [RECORDING...] [--at S] [--span S] [--no-audio]
                   [--kind bug|reading|setup|idea] [--note TEXT]
                   [--bph N] [--lift DEG] [--out DIR]
                   [--listened-back] [--cc0] [--json]
timegrapher report --replay BUNDLE [--json]
```

Writes `timegrapher-report-<utc>Z.zip` (or `...Z-2.zip` and on when the
name is taken; never over a file) for an issue. It never opens the
microphone, sends nothing anywhere, and only reads the recording: its
own files go to a scratch folder. The zip holds:
- `manifest.json` (`timegrapher.report/1`: software with git hash, OS,
  `kind`, `note`, the commands run, every file's SHA-256, the `consent`
  flags, what was `redacted` and what was `left_out`);
- `audio/excerpt.flac`: `--span` seconds (default 300) from `--at`, as a
  lossless cut, with any `doctor --save` sidecar;
- `results/analyze-excerpt.json`, plus `analyze-whole.json` or
  `long-whole.json`;
- a folder's clock log;
- `env/clock.json`;
- `logs/`.

The home folder becomes `~`, and the user and host names become `<user>`
and `<host>`. The names of the watches in `~/Timegrapher Data`, or in the
Watches folder the recording is in, become `<watch>`, and paths in the
logs lose their folders and files. Other names stay, so ask the person to
look through it. `--listened-back` and `--cc0` are the person's own consent:
never pass them for them. `--kind` defaults to `reading` with a recording
and `bug` without. `--json` prints the manifest.

`--replay` checks the bundle's hashes, reruns the excerpt's `analyze` with
this build, and marks each command `Same`, `Moved` (with each value then and
now) or `Not run`. `--json` gives `timegrapher.replay/1`. Reference: the
repository's `docs/reference/reports.md`.

## stand

A motorised stand: a USB controller board driving a rotation servo (turns
the watch about its dial axis) and a tilt servo. Full contract in
`docs/reference/agent-interface.md`, `stand`.

```
timegrapher stand list                       controllers on this computer; serial_number null = the board reports none (known by its USB port path on Linux, its port elsewhere); told_apart false = check which stand it is
timegrapher stand read                       each servo's raw count, torque, faults, role, limits and angle, then its speed, load, voltage, temperature, current and versions; moves nothing
timegrapher stand read --every 20 --for 10   the same, every 20 ms for 10 s; with --json one document per line, each with elapsed_ms
timegrapher stand jog --id 2 5               one servo 5° (negative the other way), then torque off
timegrapher stand move "3 down"              a stand set up, to a position, in words ("3 down"); or --tilt DEG --rotation DEG
timegrapher stand release                    torque off on every servo answering
timegrapher stand set-bus-id 1 2             servo on bus ID 1 now answers to 2 (one servo connected at a time)
timegrapher stand wiggle --id 2 --times 3    a few degrees and back, to see or hear which servo it is
```

Every move ends with the torque off. Ask the person before any action
that moves a stand: a watch is on it. A refused move moves nothing and
says what to do; from the gap between a servo's limits, jog it back the
way the message names. A move that starts but doesn't arrive is not a
refusal: it exits 1 with both servos' torque off where they stopped, so
`read` before the next move (#3187). A servo not yet set up moves only by small jogs
and wiggles. If the stands' settings file can't be read (`store_error`),
only `list`, `read` and `release` work. `list` names every USB serial
device, a stand or not. With several, `jog`, `set-bus-id` and
`wiggle --id` need `--controller PORT`; the others open the one a stand is
kept for, and need it only when that isn't clear. `OTG_SIM_STAND=1` adds a simulated controller (`sim:1`) for
trying commands without hardware.

## synth

```
timegrapher synth OUT.wav [--duration S] [--bph N] [--amplitude DEG] [--rate S/D]
                  [--beat-error MS] [--snr DB] [--fault-period S]
                  [--fault-length S] [--fault-rate S/D] [--fault-amplitude DEG]
timegrapher synth --scenario NAME FOLDER [--seed N]
```

Writes a synthetic recording with known values (defaults: 60 s, 28,800
bph, 270°, +5 s/d, 0.4 ms, 30 dB). `--fault-period 60` adds a fault that
repeats like a bad tooth: for `--fault-length` seconds (default 8) of each
period, the rate changes by `--fault-rate` (default −30 s/d) and the
amplitude by `--fault-amplitude` (default −15°). Use it to show someone
what a fault looks like, or to check the program works before blaming
the watch.

`--scenario NAME FOLDER` writes instead a two-hour take folder with one
known variation hidden in it, or none for `control`: twelve 10-minute
FLAC files, `session.json`, and a README saying what is hidden and what
the analysis should find. The app, `series` and `long` open it like a
recording. `--scenario list` names them; `--seed` (default 1) changes
the noise and the beat-to-beat variation drawn (their sizes stay the
same), and the same command always writes the same sound. Reference:
the repository's `docs/developer/synthetic-takes.md`.
