# Driving the timegrapher from an AI agent

Most people who use this tool will have an AI agent to help them: to get
the microphone working, run tests and explain what the numbers mean. The
command-line tool is that agent's interface. This page is the contract.
The [watchmaker skill](../../skills/watchmaker/SKILL.md) builds on it.

## Rules

- Every command has `--help`, and `timegrapher --help` lists them all.
- Every command that reports something takes `--json` and then prints
  exactly one JSON document on stdout. Progress and warnings go to stderr.
- Fields are only added. Every field path of `analyze`, `shape`,
  `profile`, `long`, `series`, `session`, `calibres`, `calibres export`, `guide`, `watches`, `excerpt` and `stand` is
  kept in `crates/timegrapher-cli/tests/json_shapes/` with its type, and a field
  renamed, removed or changed in type fails the tests (a null matches any type).
- Exit codes: `0` success, `1` error (message on stderr), `2` a usage
  error: an unknown flag, a missing argument, a value its flag can't
  parse or holds out of its range, or flags that don't go together,
  before anything is read, `3` from
  `regress` when the engine moved away from tg ([regress](../developer/regress.md)),
  and from `regress --holdout` when a reading can't be measured or a
  declared holdout take has no session file.
  `record` exits 0 for every take it adds to its test. If the session file
  changed while the take recorded (another `record` into the same folder, or an
  edit) and now gives another calibre, escapement, beat rate or lift, the take is kept on its own,
  and `record` exits 1, naming the take's folder (#2407). `doctor`
  exits `0` whatever it detects.
- Nothing listens unless asked: `doctor` and `record` open the microphone
  only while they run, for the time they say (`doctor` for up to twice that
  where sound is lost, [below](#doctor)).
- Nothing changes the computer's settings unless the person asked for it:
  `doctor` lists mixer changes and only makes them with `--apply`.
  An agent must ask the person before passing `--apply`.

## The JSON envelope

Every document starts with the same three fields:

```json
{
  "schema": "timegrapher.analyze/3",
  "software": { "name": "timegrapher", "version": "0.1.0", "git_hash": "8ec7b89", "git_dirty": false,
                "build_date": "2026-10-10", "os": "linux", "arch": "x86_64" },
  "input": {
    "files": [ { "path": "take.wav", "recording": { "source": { ... }, "mixer": { ... } } } ],
    "settings": { "bph": null, "lift_deg": 52.0, "notch_hz": [], "highpass_hz": 1500.0 }
  },
  ...the command's own fields...
}
```

`schema` is `timegrapher.<kind>/<version>`. Within a version, fields are only
added, never renamed or removed; a change that would break a reader bumps the
version. `analyze`, `doctor`, `record`, `series`, `session` and
`regress-holdout` are at version 2: it removed their grades, verdicts,
named faults and advice (the software reports what it measured and
detected; the [watchmaker skill](../../skills/watchmaker/SKILL.md) interprets
it), and `record/2` keeps every take. `analyze` is at version 3: its
`rate_s_per_day` is the headline rate, the one the text leads with (#2105),
and where no watch is heard it counts no beats of a watch (#2378); see its
row below. `record/3`, `long/2`, `series/5`, `session/7`, `profile/2` and `shape/2` follow the
same rule (#2738): where no watch is heard, `bph` (`profile`'s
and `shape`'s `input.settings.bph`) is the rate set, or null with none set (for `profile` and `shape`,
also where none is heard yet under 10 s), and the beats of a watch count 0 (`long`'s `beats_found`, a session
reading's `measurement.beats`, the `record` check's `beats_found`, whose
`beats_expected` is then null). Other kinds are at
version 1. `input.files[].recording` appears when the recording has a
provenance sidecar (`take.wav.json`, written by `doctor --save`), carrying
the device, its configuration and the mixer settings at the time.

The additive `input.settings.usb_whine` field (`"v2"`, #3015) appears in the
`analyze`, `shape`, `profile`, `session`, `long` and `series` documents (and in
`analysis.json`'s header `settings`) only for a take whose session file
keeps `usb_whine = "v2"`: its beats were read through a filter that takes
out the steady whine some USB stands add at 1 to 8 kHz, each tone over a
band 0.1 Hz wide, after the first 10 s block that shows the whine and the
first second after each break the take lists (a pause is one; a new hourly
file in unbroken sound is not). Clipping and the USB-line clock are read on the
sound as it came. Absent means the sound was read as it came.

The additive `bph_set` field records the rate supplied through an option, a calibre
or a session file; `null` means automatic detection. It appears on `analyze`,
on each `session` reading (also inside an analyzed take), on `record.check`, and
on a live reading. `bph` and `timing_scatter_fraction` retain their numerical
meaning, except that from `analyze/3` an `analyze` document where
`watch_heard` is false and `bph_set` is null gives both as `null` (a rate
guessed from noise is no rate heard, #2378). When no regular beat was found and `bph_set` is null or absent, text
gives the timing scatter in ms without a percentage of a guessed beat (#857).
Beside `bph_set`, `bph_set_from` says where the set rate came
from (#2224): `standard` (given with `--bph` or MCP's `bph` as one of the
standard rates, 12000, 14400, 17280, 18000, 19800, 21600, 25200, 28800,
36000, 43200 and 72000, core `beats::STANDARD_BPH`), `typed` (given as any other whole rate in range),
`calibre` (the calibre's table row) or `session` (the take's session file).
It is given on `analyze`, each `session` reading and `record.check`, not yet
on a live reading, and is left out when `bph_set` is null. A rate a `record` takes from a
library watch counts as given.

`software` tells builds apart: `git_hash` is the short commit hash
(`"unknown"` in a build from a source tarball, without git), `git_dirty`
whether the work tree had uncommitted changes (`null` when unknown), and
`build_date` the UTC date of the build; `timegrapher --version` prints the
same, e.g. `timegrapher 0.1.0 (8ec7b89, built 2026-10-10)`. These are not
readings: anything that compares two documents should leave `software` out.

| Kind | Command | The command's own fields |
|---|---|---|
| `analyze` | `analyze FILE --json` | Schema `timegrapher.analyze/3` (version 3 made `rate_s_per_day` the headline rate and moved the card's to `rate_card_s_per_day`, #2105, and counts no beats of a watch where `watch_heard` is false, #2378; under 10 s, while the verdict waits, `beats_found` is 0 and `bph` is the rate set, else the rate listening locked at, else null, as a session reading of the same sound gives it, #2949). `duration_s`, `sample_rate`, `bph`, `beats_found`, `beats_found_fraction` (`beats_found` over the beats the recording's length holds at `bph`), `watch_heard` (false when a regular beat was looked for and not found: with 10 s of sound or more, the timing scatter `jitter_us` is 2% of the beat period or more, as on an empty stand; with less than 10 s, the scatter is not assessed and `watch_heard` is false only when neither the Tick's nor the Tock's averaged sound shows an unlock or a drop, looked at over the first 60 s of the recording; and with 10 s or more on Auto, at a rate only guessed, where the scatter is 0.35% or more, or there is none, #3894; otherwise it is true), `overall` (`rate_s_per_day`, the headline rate as the top level's: one fit over every beat, or from 35 min heard the time gained over the time heard, as `long` gives it (#3490); `beat_error_ms`, `period_s`, `jitter_us`), `rate_p05`, `rate_p95` (the 5th and 95th percentile of the 10 s windows' rates, on the card's clock as `rate_card_s_per_day` is; the text corrects them as it corrects the rate; each window's rate is read from its two halves, so a timing cycle that divides 5 s does not move them all), `jitter_us` (the timing scatter, median over the 10 s windows, µs), `timing_scatter_fraction` (`jitter_us` as a share of the beat period, 0 to 1; `watch_heard` is false when it is 0.02 or more, or 0.0035 or more at a rate Auto only guessed), `amplitude_deg` (+ even/odd), `amplitude_se_deg` (+ even/odd: the standard error from the spread between 2 s windows; precision, not accuracy, which rests on the lift angle), `lift_deg`, `timing_periods`, `amplitude_periods`, `clipping` (`samples`, `beats`, `beat_fraction`, `peak_dbfs`), `usb_clock` (`ppm` the sound card runs fast, `lines`, `spread_ppm`: read from the USB 1 kHz lines in the recording, `null` when it has none; with `withheld` `usb_lines_implausible` when `ppm` is more than 100 either way, past most sound cards' crystals: the lines may be timed by a hub's or Thunderbolt device's own USB controller, or the card may really be that far off, and `analyze` has no clock log to tell which by: kept, and used for nothing), `rate_s_per_day` (the headline rate, the whole-recording rate the text leads with: corrected for the sound card's clock with `clock` when the document has one, so the same figure as `clock.rate_s_per_day`, else on the card's clock; the same figure as `overall.rate_s_per_day`), `rate_card_s_per_day` (that rate on the card's clock, as tg reads it and the regression check compares it; before version 3 this was `rate_s_per_day`), `rate_corrected_s_per_day` (the card's rate corrected with `usb_clock`, `null` when it is withheld), `doubts` (`clipped`, `beats_missing`, `lift_unknown`, `clock_unknown`: conditions detected, as flags; each one set is also in `caveats`), `confidence` (`rate`, `amplitude`, `beat_error`, each `se`, the standard error in the reading's unit; `null` when no regular beat is found, and each also `null` until the recording holds 30 of its values: the rate's are every other 10 s window, so its `se` needs about 300 s of beats and a recording of a minute or two has none; the amplitude's and beat error's are 2 s windows, about 60 s), `shape` (`even` and `odd`, the Tick and the Tock, each `windows_measured`, `share_with_sound_1`, `share_with_sound_2`, `i12_ms`, `i13_ms`, `ratio13`, `tail_ratio`; and `beat_error_first_quarter_ms`, `beat_error_last_quarter_ms`, `beat_error_quarter_windows`: the unlock beat error early and late in the recording; see [fault-signatures.md](fault-signatures.md); `null` when no regular beat is found). A `clock` block (`ppm`, `from`, `rate_s_per_day`) appears when the sound card's clock is read from the USB lines, or else a correction is stored or given, as `session` picks it for a take with no clock log. When `watch_heard` is false every reading is `null` (`overall`, the amplitudes, `beat_error_unlock_ms`, `rate_p05`/`rate_p95`, `rate_s_per_day`, `rate_card_s_per_day`, `rate_corrected_s_per_day`, `confidence`, `shape`) and `timing_periods` and `amplitude_periods` are empty, and no beats of a watch were found (#2378): `beats_found` and `beats_found_fraction` are 0, so `doubts.beats_missing` is true with its caveat `beats_missing` (`fraction` 0); `bph_heard` and `set_rate_disagrees` are left out, since no rate is heard in noise, except with the `no_watch` reason `skips_places`, a watch beating at another rate, where they name the rate it beats at as below and the text says "Heard at `heard` bph, not at the beat rate set" where it would say no regular beat was found (core `measure::no_watch_said`; so does the live reading's); with no rate set (`bph_set` null) `bph` and `timing_scatter_fraction` are `null`, and with one set `bph` is that rate and `timing_scatter_fraction` divides by it; `jitter_us` stays, the evidence. Under 10 s of sound not yet judged, `watch_heard` stays true (#2479) and no beats of a watch are counted: `beats_found` and `beats_found_fraction` are 0, with no `beats_missing` doubt or caveat, and `bph` is as above (#2949). `bph_heard` appears, with the caveat `set_rate_disagrees` naming the same rate, when a set beat rate (`--bph` or `--calibre`) disagrees with the watch (core `set_rate::disagrees_with`, #2326), only where a watch is heard or its beats skip places (`no_watch` reason `skips_places`, core `set_rate::judged`): where the rate read at the set rate over its first 10 s of beats (core `beats::GUESS_SPAN_S`) is more than 1000 s/d off (core `beats::STANDARD_REACH_S_PER_DAY`) and the beats are known to fall on every place of the set rate's (core `skipped_places::holds_every_beat`), and the guess below, where one is kept, is one of the standard rates beside `bph_measured` (a fit at the set rate over an alias is not), `bph_heard` is `bph_measured` to a whole bph; else, where the rate the recording sounds like, guessed where the watch starts after any lead of noise left out (`lead_left_out`) and read without the set rate, is neither standard rate beside the set rate (the largest at or below it and the smallest at or above it, the set rate itself when it is standard), `bph_heard` is that guess, as for a watch beating at another rate (#2918). A guess of half the set rate, made while one side of the watch was silent, is dropped once both sides are heard (core `set_rate::from_one_side`, #4424). So a typed 17570 the watch beats at gives none, a watch at 17,571 set to 18000 gives 17571 (not the guess 17280), a 21,600 watch set to 28800 gives the guess 21600, a 14,400 watch set to 18000 gives the guess 14400 (its fit at 18000 reads 18288), and a 28,800 bph watch set to 28800 and running −2174 s/d gives 28075. The s/d read at the set rate is still given. `bph_measured` is the beat rate heard (#2223): 3,600 s over the beat period the whole-recording rate is read from, on the clock that rate is shown on (corrected with `clock` when the document has one, else the card's), unrounded and never snapped to a standard rate, so a balance at 17,570 read against 18,000 gives 17570; `bph_measured_se` is its standard error, `bph × confidence.rate.se / 86400` (`bph` the rate it is read against), null when the rate has none. Both are left out when no regular beat is found. `beat_error_unlock_ms` is the signed beat error measured from the unlock (the median over the 2 s amplitude windows), the figure checked against tg's beat error in regress; `overall.beat_error_ms` is the drop's. A recording read for a co-axial escapement (beta, #2313; a take is, by its session file's `escapement` or its calibre's row: see [sessions.md](sessions.md)) says `escapement` `co-axial` at the top level and in `input.settings`, and gives no drop beat error: `overall.beat_error_ms` is `null`, and `beat_error_source` is `unlock` or `null`; both are left out for a Swiss lever. Sign, for both: positive means Tick comes late, so the half-beat from Tock to Tick is longer than the one from Tick to Tock, by twice the value. Each run starts positive: Tick is the beat that comes late over the run's first stretch heard as a watch (its timing scatter under 2% of a beat, as `watch_heard` judges) whose beat error at the drop is 0.1 ms or more (16 steady beats of each side, about 4 s at 28,800 bph after the steadiness check's warm-up, and about 12.5 s of sound at 14,400 bph), the same in `analyze` and in a live reading of the same take; nearer no beat error than that, Tick is the run's first beat. So the sign is negative only where the beat error turned over later in the run. The sides are named by the drop's timing, so `beat_error_unlock_ms` can read the other sign where the unlock and the drop differ (6 of the corpus's 183 readings). Show the size. Over a stretch with holes, each side of a hole is measured on its own and the beat errors combine as their beat-weighted mean (`overall.beat_error_ms`) or the median over all their 2 s windows (`beat_error_unlock_ms`); where the sign turns over across a hole (as the drop's fit finds it: only a stretch whose beats span 10 s or more is fitted, and the unlock follows the same decision), they combine as sizes and are given as positive, so the turn does not cancel the size the watch has either side, and the caveat `beat_error_as_size` says so. A `session` measurement's two beat errors combine the same way, and so do `long`'s; where they do, `series`' beat error readings are each given as a size, and both carry the same caveat. Where the beats jump, at a break, the sides keep their names across it by their sound (where they are not told apart by their sound, by the beat error's sign, kept the same either side of the break when it is 0.1 ms or more on both sides and its size changes by under half; otherwise by the beat count across it, and the caveat `sides_by_count` says so), the break counts in `breaks`, and the rate is fitted on each side of it apart. A break is either a pause (listening stopped and started again, as a take's `session.json` or clock log records it) or a jump with no pause recorded within 5 s of it: Tick and Tock both stepping more than 4 ms off their expected times together, as where the watch stumbles or part of the sound was lost unrecorded; such a jump is a break of unknown length, `gap_s` 0. `caveats[]`: conditions detected, each with a `code`: `no_watch` (no regular beat found; readings withheld; `reason`: `scatter`, the timing scatter is 2% of a beat or more over 10 s of sound or more, or `no_beat_sound`, under 10 s of sound neither side's averaged sound shows an unlock or a drop, or `rate_guessed`, on Auto, where listening never locked on at the rate, the timing scatter is 0.35% of a beat or more, or there is none (#3894), or `too_short`, the beats came in regular runs, but none that began after a pause, a cut or the recording's start lasted the 10 s a reading needs, or `every_second_beat`, every second beat came regularly for 10 s or more, and the beats between weren't heard: one side of the watch is too quiet, or it beats at another rate than the one read at, as half of it (#4355), or `skips_places`, the beats were regular, but they fall on only some places of the beat rate's grid, repeating every 2 to 5 swings, on both Tick and Tock, or, repeating every 2 to 7, on half one side's places or more where that is more places than a sound once a second could empty (the whole seconds a cycle lasts, where it lasts a whole number of them within 1000 s/d, so at 14,400 bph a clock's tick, which falls at half one side's places of a cycle of 2, is not taken for skipping, #2904), as a watch beating at another rate does when read at this one: a 21,600 bph watch read at 28,800 has a beat at every fourth place; a place counts as skipped where its good beats weigh under 0.35 of the fullest place's (count times median quality) and are fewer by 2.5 standard deviations or more, so a sound once a second beside the watch, which falls at one place of one side, is not taken for it; asked of all the beats together, and of each 30 s of the take, where more than half of the pieces that hold beats is enough; or the beats come a third of a beat early and late in turn, as those of a watch at 3/2 of the rate read at do (a 28,800 bph watch read at 19,800), or only one side is held, more than 1000 s/d from the rate read at, where 3/2 of the rate they fit is a standard one (core `measure::skipped_places`, #2656, #4335, #4345); on a `session` reading of one of a take's several entries, `other_rate_heard` then names the rate listening hears, where the entry's sound read at it hears a watch, #3518), `set_rate_disagrees` (`heard`; also on a `session` reading read at a rate set, whose take's beats keep no guess of the rate, so only where the rate read at the set rate over the first 10 s of beats is more than 1000 s/d off, naming the beat rate heard over that reading, #2338; and where a take of one entry hears no watch at the rate set, naming the rate heard in its first 60 s, #3472, but never where the reason is `every_second_beat`: one side alone sounds like a watch at half the rate, #4472), `other_rate_heard` (`heard`, `from_s`, `to_s`: from `from_s` to `to_s` seconds into the recording, beats were heard at `heard`, another beat rate than the take is read at. Either another watch's part of 10 s or more of the recording (core `other_rate::find`, #3450), which the reading leaves out as a mask is, giving the figures of the rest: also on `analyze` and a live reading of an opened take, once for each such part; `long` and `series` leave the part out without naming it, and a reading wholly inside one gives no figures; read the recording with `--bph` `heard` for that watch's own. Or a whole reading: a stretch of a take, most often a guided test's position, was heard at `heard`, another beat rate than the take is read at: on Auto, any reading of a lock whose own fit at the take's rate is within 1000 s/d of `heard` (never with a rate set, where a reading against it is the reading), or, on a `session` reading of one of a take's several entries, read at the take's rate they hold no regular beat and listening on Auto locks on to `heard` in its sound most often (never where the reason is `every_second_beat`, #4472); the text says "Heard at `heard` bph, not at the test's beat rate" where it would say no regular beat was found; `watch_heard` is false and no reading is given, as with `no_watch`, and only the caveats on the take as a whole stay; a test reads one watch at one rate, #2448), `off_standard_rate` (on Auto, no beat rate set: the lock Auto read, judged once on its first 10 s of beats on the card's clock (core `beats::GUESS_SPAN_S`), beats more than 1000 s/d from every standard rate (core `beats::STANDARD_REACH_S_PER_DAY`), so no rate in s/d is given in any reading of that lock, however its own rate later moves; a lock within reach of a standard rate other than the one guessed takes that one as `bph` instead, with no caveat; a clock correction re-reads the figures but never the verdict: `rate_s_per_day`, `rate_corrected_s_per_day`, `rate_p05`, `rate_p95`, `overall.rate_s_per_day`, `clock.rate_s_per_day` and `confidence.rate.se` are null, while `overall` stays as the fit at `bph` and the amplitude and beat error stay; `bph_measured` and `bph_measured_se`, the beat rate heard and its standard error, the same as the top level's; `below` and `above`, the nearest standard rates either side of it, each `bph` and `rate_s_per_day`, the rate the watch reads against that rate, `(bph_measured / bph − 1) × 86400`, read from this reading's own rate, so a reading later in the lock can have a side back within 1000 s/d (the verdict is the lock's); one is left out below 12000 or above 72000. `bph_measured_se` is null when the rate has no ±. Never with a rate set; on a `session` reading and a `record` check of a take on Auto, and in the live `reading`, the same), `short_span` (`span_s`, the beats span under 10 s), `clipped` (`fraction`, more than 1% of beats clipped), `beats_missing` (`fraction` found, under 95%), `lift_unknown` (the lift angle is assumed: the default, or a session file's lift with `lift_known = false`), `faint_sides_withheld` (`sides`, `windows`: window sides whose unlock sound was under 0.28 of that side's usual level nearby, too faint to tell from noise; they give no amplitude and no beat error; also on a `session` reading and a live one), `amplitude_out_of_range` (`sides`, `windows`, `two_sided`, `windows_in_span`: given only with no amplitude, where `sides` sides in `windows` windows were outside the range at the lift angle used (from 100° × lift / 70, what the unlock search reaches, 74° at 52°, to 380°): read there, or with no unlock of their own in a stretch whose averaged sound puts the swing under that reach (#2822), and `two_sided` of the `windows_in_span` windows read both sides inside it, none or under the 10% share a figure needs, as on a co-axial read at a Swiss lever's lift; for either escapement; also on a `session` reading and a live one), `unlock_too_faint` (`windows`, `two_sided`, `windows_in_span`: given only with no amplitude and never with `amplitude_out_of_range` or `faint_sides_withheld`, where at least as many sides had no unlock to read as read out of range: in `windows` of the `windows_in_span` windows the unlock sound was too faint to tell from noise, and `two_sided` windows read both sides, none or under the 10% share; the lift angle is not to blame, the sound is (#2822)), `drop_not_apart` (`sides`, `windows`: most of one side's 2 s windows had a drop that could not be told apart from the sound before it, so those sides give no amplitude at any lift; their unlocks still count for the beat error; it limits the amplitude only, for either escapement; also on a `session` reading and a live one), `coaxial_estimate` (read for a co-axial escapement: the amplitude is an estimate, beta, from the Swiss lever's formula, not checked against a reference; given only with an amplitude; also on a `session` reading and a live one), `coaxial_beat_error` (read for a co-axial escapement: the beat error is the unlock's alone, never the drop's; given with every co-axial reading whose readings are given, and with `why`, `unlock_not_found` or `sides_disagree` (in older saved files also `unlock_inconsistent`), when there is none, which the text gives as "none (unlock not found)"; also on a `session` reading, a live one and in `long`'s `caveats[]`), `clock_unknown` (the sound card's clock is not corrected), `clock_sources_disagree` (`usb_ppm`, `log_ppm`, `log_ppm_sd`, and `against`: on a `session` reading and in `long`'s and `series`' `caveats[]` when the recording's USB lines correct the rates and its clock log, which would correct them on its own with 10 or more entries and a standard error of 20 ppm or less, measures the card more than 5 ppm and more than twice its standard error differently, with `against` left out; and, with `against` `correction`, on those and on `analyze` when a recording with no clock log has USB lines and a stored or given correction more than 5 ppm apart, `log_ppm` being the correction and `log_ppm_sd` 0; the rates stay corrected by the USB lines), `usb_lines_not_used` (`ppm`: on `analyze` and on a `session` reading, the recording's USB lines read the card more than 100 ppm off either way and correct nothing; `clock_disagrees`, only when true: the take's clock log, at least 3 minutes long and sure to 2.5 ppm, measures the card more than 5 ppm from them. Where such a log is within 5 ppm, the lines correct the rate and there is no caveat, #3920), `breaks` (`count`: breaks in the stretch, pauses and jumps alike; breaks with under 5 s of the watch heard between them count once, as after one silence the beats can step more than once before they are found again), `breaks_unlisted` (`why`: `unreadable`, the take's `session.json` cannot be read or is not JSON; `entries_skipped`, some of the breaks it lists give no place or gap; `not_the_take`, the files read are not the whole take it describes: so the breaks, or those entries, come from the clock log, which can miss a pause that lost under 0.5 s; never on `analyze`, which reads no take, but on a `session` reading and in `long`'s and `series`' `caveats[]`), `pauses_unseen` (`count`: pauses the take's `session.json` lists with a gap of 0.5 s or more, in the stretch, that its clock log shows no gap at; a shorter gap is too small for the log to show as a step, so it is not counted here, and the log's own fit carries it on true time; the log is the better witness, so each is still a break but adds no time; with no clock log, or one with no entry before or none after the pause (a log that ended early or started late), the listed gap is added and this is not given; on a `session` reading and in `long`'s and `series`' `caveats[]`), `sides_by_count` (`count`: of those, the ones where Tick and Tock were not told apart by their sound or by the beat error's sign, so the sides after each are named by the beat count across it), `masked` (`seconds`: stretches masked and left out of the readings, as a session file's `masked` lists them: by hand on the app's Paper Strip, or by the app while a motorised stand turned the watch, was held by the E-STOP, or wasn't known to be in position; which isn't recorded), `beat_error_as_size` (the beat error's sign differs either side of a cut, so `overall.beat_error_ms` and `beat_error_unlock_ms` are sizes, positive, not signed), `lead_left_out` (`seconds` of noise before the watch was heard, left out; not where the readings start where another watch came before it, whose part `other_rate_heard` gives; given where a second or more with nothing heard lies between another watch and this one, or where the first 10 s windows' timing scatter is 0.8% of a beat or more until one under it, from which the windows' median stays under it for at least 20 s, and that one scatters at most 4 times as much as the windows from it on (taken as at least 0.02% of a beat), and so does the next window clear of it, with no jump of the beats from the first's start to the second's end and every 5 s window between them there, so a noise window that dips under 0.8% stays in the lead; a watch whose first windows scatter more than 4 times its later ones has that rough start left out the same way; also on a `session` reading, from its settled start, then measured from the entry's start), `lock_template_kept` (the chunk of sound the watch is first heard in, read with the beat template its own 47 s give, reads both sides in a share of its 2 s amplitude windows lower by more than 2 standard errors than with the template its first 4 s give, as live locks on, so the take is read with that one, #1503; also on a `session` reading, and kept by Analysis Only). Apart from `lead_left_out` and `lock_template_kept`, none of them changes a reading or its ±. Empty when none is detected. Version 2 removed `confidence.*.grade`, `faults[]` and every grading rule. `analyze` and `session` share one beat pipeline (the chunked stream that `long`, `series` and `regress` read too), so the same file gives the same beats and readings in both. The top level reads the whole file, with no settling, less a lead of noise before the watch (`lead_left_out`); when the session file in the file's folder lists it, `take` says what `session` reads of it: `session_file`, `readings[]` (one for each entry naming the file, or for each position of a take the stand turned through positions, as `session` reads it; an entry naming the take's own folder, `.`, naming it when it is the folder's only sound file; each as `session`'s `readings[]` gives it, read with `--bph`, `--lift` and `--calibre` as `session`'s own and no cycles, so its figures are `session`'s to the bit) and `left_out[]` (as `session` gives it); when the session file cannot be read, or `session` would refuse an entry naming the file, `take` is `session_file` and `error` (the reason as text) instead, and the file's own reading stands. No `take` when no session file lists the file. |
| `calibres` | `calibres [NAME \| --search QUERY] --json` | `calibres[]` (the shipped table): `calibre`, `maker`, `family` (other names that match), `former_names` (names the row had in earlier versions of the table, which still match; left out when there are none), `common`, `bph`, `lift_angle_deg`, `escape_teeth`, `seconds`, `wheels[]` (`name`, `period_s` for one full turn, `teeth`, `pinion`, `basis`), `sources`, `confidence`, `notes`, `balance` (`kind`: `screws`, `nuts` or `turning_weights`, `count` and `sources[]`, as cited sources state them; never where they sit; left out where no source meets the bar, #2704); `custom[]` (calibres the user added: `name`, `maker`, `aliases`, `bph`, `lift_angle_deg`, `escape_teeth`, `escapement` (`kind`: `co-axial`, `pin lever` or `detent`, and `source`; left out for a Swiss lever), `wheels[]`, `notes`); with NAME, `slots[]` (`name`, `period_s`, `origin`: `shipped`, `user`, `counts` (worked out from tooth and leaf counts where nobody gave the period; `basis` then says how), `beat_rate` (a custom calibre's balance, worked out from its beat rate; `basis` says so) or `unknown`, `shipped_period_s` when the user's replaces the table's, `basis`) and `train` (as `train`'s document gives it, below); `listed` (`common` with neither NAME nor `--search`, which lists the common calibres and the user's; else `matching`), `table_size` (calibres in the shipped table); `input.settings.user_calibres` is the file read; a figure no source gives is `null` or left out (below) |
| `guide` | `guide [PAGE \| --search WORDS] --json` | The [user guide](../user-guide/README.md) of this version, held in the program. With PAGE, `text`: the page's Markdown. PAGE is a chapter's number or file name (`7`, `m8`, `07-profile-and-scope`), with `#` and a heading's link target for one section; left out, the contents. With `--search`, `sections[]`, at most eight, best first: `page` (the PAGE that reads it), `heading` (the chapter's title and the headings down to it) and `text` (its closest passage). Sections with the words together as typed come first; none with any of them is an empty list. An unknown page or section exits 1. |
| `calibres-export` | `calibres export --json` | Every calibre in the shipped table as its reference page on opentimegrapher.org shows it (#401, #1861); the user's own calibres are never included. `headings` (the page's fixed words: `index`, `summary`, `summary_hover`, `pictures`, `picture_caption`, `documents`, `open`, `issues`, `related`, `wheels`, `teeth`, `leaves`, `period` (the Wheels table's column heads), `blank` and `blank_hover` (the mark in a cell not known yet), `wheels_key` (under the table: what the columns and the mark mean), `wheels_ask` (under the table when no wheel has a count), `beat_rate`, `lift_angle`, `escape_teeth`, `sources`, `notes`); `makers[]` (`maker`, `slug`, `path`, `common`, `calibres`: how many rows); `calibres[]` in table order: `name` (the row's name, as `calibres NAME` takes it), `maker`, `title` (the name with its maker in front, once), `maker_slug`, `slug`, `path` (`/calibres/<maker>/<calibre>/`), `former_paths` (the addresses its former names had, for redirects), `common`, `also_known_as`, `escapement` (`text`, `hover`, `source`), `figures` (beat rate, lift angle and escape wheel in one line, saying which aren't given), `beat_rate`, `lift_angle` and `escape_teeth` (each alone, for the index's columns: "28800 bph", "52°", "20"; left out when unknown), `made`, `specs` (`text` and `parts[]`), `functions` (each line `text`, its source in `hover`, and `source`: its number in `sources`), `wheels[]` (barrel to balance, then the other wheels; a row for each arbor of the going train, barrel, centre, third, fourth and escape wheel, even where the table has nothing for it, so every page has a place for its counts (#2301): `name`, `teeth` on the wheel and `leaves` of the pinion on the same arbor as the table stores them (the escape wheel's teeth from `escape_teeth` where its wheel has none), `period`, and `blank`, the cells of `teeth`, `leaves` and `period` that apply but are not known yet; every wheel but the balance has teeth and every one but the barrel and the balance a pinion, so those cells are filled or in `blank`; a cell neither filled nor in `blank` does not apply), `summary[]` and `issues[]` (`text`, `source`: a number in `sources`), `pictures[]` (`kind`, `url`, `alt`), `documents[]` (`kind`, `file`, `url`), `related[]` (`label` such as "Based on", its inverse "Base calibre for", or "Same base as" read back from the row that states it, `calibres[]` of `name` and `path`, the first five, `more` with `text` "+n more" and the rest, `source` for a relation stated on this row), `basis` (the row's `confidence` as a whole sentence, one per value), `sources[]` (`number` from 1, one per address; `name`, `url`, `quotes`: what is quoted from it), `notes`. Every string is core's (`calibre_page`, `calibre_specs`); a template lays them out and writes no label or figure. The app's Calibres pane uses the same core words for the title, Also known as, the escapement sentence, the Made, Specs and functions lines, the summary, the documents (`document_titles` as the links, `document_format` under it) and the Sources heading (`sources_heading`, not exported) and each source, and the pictures, fetched as a calibre is shown (`calibres::asset_url`, whose copyright from `asset_copyright`); it does not show the related lines yet. A field with nothing in it is left out |
| `train` | `train [--calibre NAME] [--bph N] [--escape T/L] [--fourth T/L] [--third T/L] [--centre T/L] [--barrel T] [--period ARBOR=S,...] --json` | Schema `timegrapher.train/1`. A going train worked out from its tooth and leaf counts (core `train::solve`), starting from the calibre's counts and periods (the table's with the user's over them) where `--calibre` is given; each flag replaces that arbor's. `bph` (given, or the calibre's), `bph_from_counts` (with no beat rate: the escape wheel's teeth × 7200 over its turn, where the counts carry a period to it), `arbors[]`, escape wheel outward (`name`, `teeth`, `leaves` of the pinion on the same arbor, `typed_s` the period given or the table's, `counted_s` the period the counts give, carried from the nearest start in meshes (the beat rate at the escape wheel, or another arbor's given period; the one further in on a tie; never the arbor's own), so a wrong count reads otherwise only on the wheels either side of it; `null` on an arbor with no period given whose nearest starts inward and outward give periods that read otherwise, to the thousandth, or whose one start is a given period its own `counted_s` reads otherwise, which then has `clash` (`inward` and `outward`, `null` for a side with no start, each `via`, the neighbouring arbor or `beat rate`, `from` and `period_s`), `from` (`kind` `beat_rate` or `period`, with `arbor` the given period it starts from), `step` (the last step: `kind` `escape` with `bph` and `teeth`, or `mesh` with `arbor`, its `period_s`, the mesh's `teeth` and `leaves`, and `outward`), `needs` (with no period, given or counted: `arbor` and `count`, `teeth`, `leaves` or `period`, the count that would carry a period there)), `meshes[]` (`wheel`, `pinion`, `teeth`, `leaves`, `period_s`: the wheel's turn over its teeth, one tooth every so often). The escape wheel turns in `teeth × 7200 / bph` s; each arbor out turns in the next one in's period × its wheel's teeth ÷ that arbor's pinion leaves. Nothing is saved. |
| `shape` | `shape FILE --json` | version 2; per pallet stone (even/odd beats): unlock, impulse and drop timing and level, read on `analyze`'s beats, so `even` and `odd` are its Tick and Tock; `watch_heard` as `analyze` gives it; where `analyze` finds no regular beat, no window (`windows` empty, each side's `windows_measured` 0) and every figure `null`, and the text says why in `analyze`'s words with no table; see [fault-signatures.md](fault-signatures.md) |
| `profile` | `profile FILE --at S --span S --json` | `a` (the tick: even beats) and `b` (the tock: odd beats): `beats`, `t0_ms`, `step_ms`, `median`, `p10`, `p90` (envelope point by point), `floor`, `unlock_ms`, `drop_ms`, `peak_ms`, `amplitude_deg`, `sound1_ms`, `sound2_ms`, `sound3_ms`; times in ms from the beat; both null where no watch is heard, or none yet under 10 s, as `analyze` counts no beats of a watch there (#2944). `--svg FILE` also draws them |
| `long` | `long FILES --json` | schema `timegrapher.long/2` (version 2: where no regular beat is heard, `bph` is the rate set or null, `beats_found` and `clean_fraction` are 0 and `beats.csv` has no rows, as `analyze/3` counts them, #2738; while the verdict still waits, under 10 s of beats, `beats_found` and `clean_fraction` are 0 too, `beats.csv` has no rows, `overall`, the rate, amplitude and beat error are null with the caveat `short_span`, and `bph` is the rate set, else the rate listening locked at, else null, #2333). `duration_s` (the stretch read, on true time: the clock's correction and any gaps in; not the take's length, which the text's `Recording` line gives as its sound, frames ÷ sample rate on the sound card's clock, #2351, with how much of it was left out, from 10 s up), `sample_rate`, `bph`, `lift_deg`, `beats_found`, `clean_fraction` (the share of the beats expected in the time read, a stretch left out not counted, found with a clean match, 0 to 1), `clock`, `overall` (`rate_s_per_day`, the time gained over the time heard, from the phase at each stretch's ends (#2093); `beat_error_ms`, `period_s`, `jitter_us`, `beats_used`), judged as the take's whole reading is, as `session` reads it (core `longrun::read_take`): off every standard rate on Auto (#2404), `overall.rate_s_per_day`, `rate_p05` and `rate_p95` are null, each slice's rate in `slices.csv` is empty and `rate_periods` is empty, while `overall` keeps its beat error, jitter and `period_s` (from the time gained, read at `bph`), and `caveats[]` carries that reading's `off_standard_rate`; where that reading finds no regular beat (#2355), `overall`, `beat_error_unlock_ms`, the amplitudes and every spread are null, `rate_periods` and `amplitude_periods` are empty, each slice reads nothing, `amplitude.csv` holds its header alone, no caveat that hangs on a figure is given, and `caveats[]` carries `no_watch` with its `reason`; `escapement` (`co-axial` for a take read for one, by its session file or its calibre, as `analyze` says it, and then `overall.beat_error_ms` is `null`, each slice's `beat_error_ms` in `slices.csv` and each window's in `amplitude.csv` is empty, the text gives no drop figure, and an amplitude carries `coaxial_estimate`; left out for a Swiss lever), `beat_error_unlock_ms`, `rate_p05`, `rate_p95`, `amplitude_deg`, `amplitude_p05`, `amplitude_p95` (the unlock beat error and the three amplitudes `null` where fewer than 10% of the 2 s windows gave one, #3817; each slice's in `slices.csv` is judged the same way on its own windows, #4511), `rate_periods[]` and `amplitude_periods[]` (`period_s`, `resolution_s`, `significance`, `beyond_simulated` (true when the search was held to the simulated null and its false alarm is under 0.0003, the smallest it was checked to: `significance` is then the fitted tail's extrapolation, and the text says the line is beyond the simulated range), `harmonics`, `explained`, `peak_to_peak` (s/d for the rate, degrees for the amplitude), `timing_peak_to_peak_ms` (the rate's only), `size` and `size_unit` (the size to show: `peak_to_peak`, except a rate cycle shorter than 30 s, stated as its timing swing in ms), `wheel`, `nearest_wheel` (`null` past 10% of the nearest wheel's turn), `note` (the rate's only: core's sentence that some or all of the cycle may not be the rate, where the amplitude has a cycle of the same period, within one resolution; left out elsewhere, #4425)), `caveats[]`; together, rate and amplitude over the run, clock calibration, periodic components named after wheels (`--calibre`; with no calibre none, or only `--escape-teeth`'s escape wheel; `input.settings.named_wheels`; `input.settings.named_meshes`, the calibre's meshes to mark beside them (`name`, the pinion; `wheel`; `period_s`; `about`, its hover text), empty without its tooth and leaf counts, see [long-runs.md](long-runs.md); `input.settings.wheel_marks`, the lines a period chart marks for those wheels and meshes as core picks them (`period_s`; `turn`: `wheel`, `twice` for half a turn, or `mesh`; `name`; `short`; `hover`), one line where two periods are within 3%; `input.settings.mesh_marks`, the meshes alone in the same shape, none left out for a wheel, for a chart with its wheels hidden; and `input.settings.reference_lines`, 1 min and 1 h as `label` and `period_s`, when no wheel is named) with false-alarm probability; also written to `summary.json` beside `report.html`; see [long-runs.md](long-runs.md) Without a clock log, or with one that can't correct (under 10 entries, or a standard error over 20 ppm), the clock is corrected as `analyze` corrects it: the recording's USB lines, else a given or stored error. tg and a session's `reference` rates are on the sound card's clock. `breaks` (`audio_s`, `gap_s`; present only for a take that was paused or resumed or whose beats jump, as for `analyze`; a jump with no pause recorded near it has `gap_s` 0, and so has each end of a stretch left out, listed in `input.settings.masked`): times run on with each gap in, rate and beat error are fitted on each side of a break apart (the beat error combined as for `analyze`, and where it combines as sizes the slices' beat errors are sizes too), and no window or slice spans one. `clock.breaks` lists the pauses the clock log shows. `caveats[]`: `sides_by_count` (`count`), `breaks_unlisted` (`why`), `pauses_unseen` (`count`) and `beat_error_as_size` (the take's beat errors, its slices' and `series`' beat error readings are sizes, positive, not signed), `positions` (`count`) and `sound_gone` as for `series`, and `beat_error_from_drop` (`why`: the run's unlock beat error is `null` and why, so its beat error is `overall.beat_error_ms`) as for `analyze`; empty when none. |
| `series` | `series FILES --json` | schema `timegrapher.series/5` (version 5: where no regular beat is heard, `bph` is the rate set or null, #2738; version 2 removed `verdict`, the findings' `severity` and `advice`, and `moves_with`; version 3 removed the isochronism's quadratic: `curve_centre_deg`, `curve`, `curve_explained` and `turn_deg`; version 4 leaves the wind not given unless `--wind-h` or the take's session file gives it: `config.wind_h` and every `from_wind_h`, `to_wind_h` and walk `wind_h` are then null, and the isochronism bins and wind-down stretches gain `from_h` and `to_h`, hours from the take's start); `clock` (`ppm`, `rate_error_s_per_day`, `from`, `tracks_drift`) describes the fit actually applied, or is `null` when uncorrected. Positive ppm means the card runs fast; for a drifting log, ppm summarizes the fit. No calibration uncertainty is claimed. An explicit `--clock` log takes precedence (its rate set by the recordings' USB lines when they have them) where it can correct, otherwise the recordings' USB lines, then the first recording's stored device correction (including zero); `series` has no `--card-ppm` or `--device` options. Per series (`rate`, `amplitude`, `beat_error`): `headline` (what the tests detected, stated as facts with their statistics; after the rate's cycle, that some or all of it may not be the rate where the amplitude swings at the same period, #4425), `summary` (the headline's lead in a few words, one line, no series name: e.g. "repeats every 46 s, 4.00 s/d peak to peak", "no cycle, level change or trend"), `screen_headline` and `screen_summary` (the same two as a screen shows them: each figure with a true minus, U+2212, the words as they are), `screen_stats` (the statistics behind the headline on one line, as the app's Steadiness Info shows them), `unlock_hopping`, and the tests behind it (`autocorrelation`, `allan`, `cusum`, `changes`, `trend`, `period` (with `other_periods_s`), `two_state`, `cycle`), all three on readings of the rate's length; `isochronism` (rate by 2° amplitude bins, `s_per_day_per_deg` and `s_per_day_per_deg_se` (the slope over every reading, corrected for the amplitude readings' noise; null below a `reliability` of 0.5), `reliability`, `headline`); `wind_down` (first half hour against 24 h after full wind or the last half hour, by `--wind-h`, else the `wind_h` every entry of the take's session file gives, where the take is read whole or in one stretch and from its first file, with the hours before that stretch added; with neither the wind is not given, never taken as full wind, and the end is the last half hour: `rate_change_s_per_day`, `amplitude_change_deg`, `beat_error_change_ms`); `rate_amplitude` (`r`, `p_value`, `effective_readings`, `s_per_day_per_deg` and `s_per_day_per_deg_se` (corrected as the isochronism's; null below a `reliability` of 0.5), `reliability`, `take_r`, `take_s_per_day_per_deg`, `headline`; given with no threshold, and null only where the rate series has no readings, as off every standard rate on Auto or with no regular beat); `distributions` (the app's histograms over the take and each `--stretch-min` stretch: `series`, `values` (`readings` or `2 s`), `edges`, `counts`, `below`, `above`, `median`, `p10`, `p90`, `peaks`, `normal_line`, `quantiles`, `summary`); `findings` (`code`, `series`, `title`, `evidence`: one per series where structure was detected); `spectra` (per series: `series`, `unit`, `step_s`, `period_s[]` longest first, `amplitude[]`: the size of the sine at each period, at most 600 points on a log period axis; `method`: `hann_fft` (every sample present) or `lomb_scargle` (samples missing), each size the sine and a constant fitted together to the samples present with Hann weights, nothing filled in, a period whose cycle the samples cover too thinly `null`, which on a complete grid is the Hann-windowed FFT's size; `support` gives finite/total FFT input-grid samples before padding, not acoustic coverage, and `description`, the sentence the app and the MCP view show for it; the rate's also `reading_swing` (`reading_s`, `period_s[]`, `swing_s_per_day[]`: the swing each line makes in the rate readings, as the app's FFT draws it)); with `--views`, the chart data as well (each series' `views`: `readings`, `search`, `fold`; `period_span`; `spectrum_span`, the periods the FFT plots share, `swing` and `timing`; the whole take's distributions' `points`, `[value, z]`); with `--maps`, `time_frequency` (an STFT and a synchrosqueezed wavelet transform map of each series: `series`, `method`, `unit`, `step_s`, `window_s`, `hop_s`, `period_s[]`, `t_s[]`, `values[][]`, null where nothing was read; `scale`, the colour scale the app draws it in: `linear` and `log`, each `lo` and `hi`, the sizes the darkest and the brightest colour stand for, the brightest also for every size above it, or null when nothing was read) and `coherence` (the wavelet coherence of the rate with the amplitude and of Tick's amplitude with Tock's: `x`, `y`, `step_s`, `period_s[]`, `t_s[]`, `coherence[][]`, `phase_deg[][]`, `noise_95[]`, `noise_pairs`) and `lomb_scargle` (each series' readings' periodogram, gaps and all: `series`, `unit`, `readings`, `span_s`, `period_s[]`, `power[]`, `window[]`, `peaks[]` with `period_s`, `power`, `false_alarm`, `window_power`, `on_window_line`, `wheel`) and `wheel_turns` (each named wheel's turn averaged over the take and per 20° of amplitude: `profile[]`, `se[]`, `turns`) and `kurtograms` (each series' spectral kurtosis by period and window length: `series`, `step_s`, `window_s[]`, `windows[]`, `noise_sd[]`, `period_s[]`, `values[][]`, null where a window holds under three turns; about 0 for noise, -1 for a steady line, above 0 for one that comes in bursts); `wheel_lines` (each named wheel's line size in the beat timing, amplitude and beat error, by 10° of amplitude: `bins[]` with `from_deg`, `windows`, `size`, `se`, and for the rate `size_s_per_day`, `se_s_per_day`; every window with `--maps`) is in the plain JSON too; see [series.md](series.md); `input.settings` names the wheels and meshes as `long` does (`named_wheels`, `named_meshes`, `wheel_marks`, `mesh_marks`, `reference_lines`) tg reference rates remain on the sound card's clock; session `reference` values are supplied by the caller, on the clock their `clock` names (`own` or `sound_card`), or on one not recorded when it is left out. `breaks` (`audio_s`, `gap_s`; present only for a take that was paused or resumed or whose beats jump, as for `analyze`; a jump with no pause recorded near it has `gap_s` 0, and so has each end of a stretch left out, listed in `input.settings.masked`): times run on with each gap in, rate and beat error are fitted on each side of a break apart, and no window or slice spans one; where the beat error's sign turns over across a break (as for `analyze`), the beat error series is read as sizes, given as positive. `caveats[]`: `sides_by_count` (`count`), `breaks_unlisted` (`why`), `pauses_unseen` (`count`) and `beat_error_as_size` (the `beat_error` series' readings, and so its `median` and the tests on it, are sizes, positive, not signed), `positions` (`count`: the take's session file names that many positions, so the isochronism and the rate against the amplitude span them, and both their headlines say so) and `sound_gone` (an hour's file is gone from the take's middle, so its positions after that aren't known and are left out, #4254) as for `analyze`; empty when none. Where `long`'s report gives no rate (off every standard rate on Auto, or no regular beat: #2404, #2355), the rate series has no readings, so none of its tests, its distribution, `rate_amplitude`, the isochronism, the walk or the wind-down is given, its `--views` readings and `--maps` grids read none, the rate's spectrum gives no `reading_swing`, and a wheel's rate line in `wheel_lines` keeps its size in ms with `size_s_per_day` and `se_s_per_day` left out; with no regular beat, the amplitude and beat error series have none either; `caveats[]` carries `long`'s caveat. |
| `clock` | `clock list\|measure\|from-log\|set\|forget --json` | each input's stored clock error (below) |
| `watches` | `watches list [--all] [--library DIR] --json` | the app's library of watches, read only: `library`, `bytes`, `watches[]` (`id`, `name`, `calibre`, `bph`, `lift_deg`, `archived`, `takes` (how many), `bytes`, `newest_started_utc` (a take with no `started_utc` counts by its `named_start`, read in this computer's time zone)), `unsorted` (how many takes Quick Listen made are not yet filed under a watch), `unreadable[]`, `caveats[]` (none yet) (see [`watches`](#watches)) |
| `watch` | `watches show NAME [--library DIR] --json` | schema `timegrapher.watch/2` (version 2 removed `at_end.rate_corrected_s_per_day`, which corrected a corrected rate again, #4458); one watch, or `Unsorted`: `library`, `id`, `name`, `unsorted`, `folder`, `calibre`, `bph`, `lift_deg`, `notes`, `archived`, `fields[]` (`label`, `kind`, `value`), `full_wind` (when it was last fully wound, UTC, as the app's Listen card Wind field or a test's Start gave it, and back to what it was before that Start once the test's take is thrown away; null where not given, and once a Power Reserve Test found the watch stopped), `photos` (how many), `bytes`, `takes[]` newest first (`path`, `name`, `started_utc`, `named_start` (only for a take with no `started_utc` whose folder's name gives its start: `2026-10-22T09:10`, in the recording computer's time, no zone; left out otherwise), `duration_s`, `positions[]`, `audio`, `incomplete`, `bytes`, `reading` (null for a take a stand turned through positions, whose `positions[]` are those it measured, in the order first visited: `session` gives each one's reading; for a Complication Test's take, whole or stopped early, whose readings `session` gives, in the order off, on, off; and for a test stopped before any position was measured), `at_end`, `wind_h` (hours from full wind to its start; null where the wind was not given, never taken as full wind), `temperature` (the temperature it was made at: `source`, `logged` for one a sensor measured as the take was recorded or `typed` for one a person typed in, with `low_c` and `high_c`, °C, equal for one figure, and `readings`, how many of its readings have one and how many there are, where some have none; null where none was given), `notes` (the person's own note on the take, the top-level `notes` of its `session.toml`, as typed; null where it has none), `photos[]` (the file names of the photos on it, in `photos/` of its `path`)), `unreadable[]`, `caveats[]` (none yet) |
| `watches-change` | `watches new\|edit\|add-take\|move-take\|note\|keep-analysis-only\|delete-take\|add-photos\|delete-photo … --json` | what a change did: `action`, `watch` (`id`, `name`, `folder`), `take`, `photos[]`, `left`, `settings_changed`, `caveats[]` (see [Changing the watches](#changing-the-watches)) |
| `devices` | `devices --json` | `devices[]`: `id`, `name`, `manufacturer`, `is_default`, `default_config`, `supported[]` (`min_channels`, `max_channels`, `min_sample_rate`, `max_sample_rate`, `sample_format`), `kept_id` (the id to keep it by: on Linux a USB card's `hw:` input by its USB port path, `alsa:usb:1-2,DEV=0`, which `--device` also takes to listen (a clock correction is set by `name`, not by a port path or a new `id`); else `id`), `sure` (false where `kept_id` is a Linux card's number, or the name of a USB card, and another input offered has its name or is a USB card whose name differs by its number alone (`Device` and `Device_1`), or two inputs share the id; among the inputs listed now) |
| `usb_agc` | `devices --agc --json` (`--agc-off`, `--agc-on` to set it) | macOS: each USB microphone's automatic gain switch, read over USB. `microphones[]`: `name`, `vendor_id`, `product_id`, `control` (`interface`, `unit`, `channel`, `volume`), `before` (the switch as read), `after` (read back after `--agc-off` or `--agc-on`, else null), `volume_db` (capture volume: current, lowest, highest), `error` (only when a request failed). On Windows the switch is the system's own control for each input that has one (the Sound control panel's "AGC"), and each entry carries only `name`, `before`, `after` and `error`. The microphone turns the switch on again when it is plugged in. On Linux the command fails and names the mixer instead. |
| `doctor` | `doctor --json` | Schema `timegrapher.doctor/2`. `source`, `check`, `mixer`, `fixes[]`, `applied`, `after` (below). Version 2 removed `verdict`, `check.signal_band`, `issues[].severity`, `issues[].advice` and the `noisy` issue. |
| `record` | `record FOLDER --position P --json` | (`record/3`; version 3: where no regular beat is heard, or none yet while the verdict waits under 10 s, `check.beats_found` is 0; `check.bph` is the rate set, else the rate listening locked at while the verdict waits, else null (core `measure::rate_given`), and `check.beats_expected` counts the seconds measured, another watch's left out, and is null wherever no beats are counted, whatever the rate set, #2738) `input.settings` (`bph`, `lift_deg`, `lift_known`, `lift_from`: where the lift angle came from, `given` for this take, `take` from the session file, `calibre` from the table, or `default`; `calibre`, `device`, `seconds`), `take` (the take's folder), `library_watch` (the library watch the session folder was made under, without a FOLDER; else null), `session_file` (the session file the take was added to), `position`, `wind_h` (null when not given), `temperature` (as `watches show` gives a take's; left out when not given), `seconds` (the seconds of sound recorded, which `input.settings.seconds`, the time asked for, can exceed), `stopped_early` (true when `--stop-file` ended the recording), `source`, `sample_rate`, `check` (`from_s`, `to_s`: the stretch read, after the settling time; `watch_heard`, `timing_scatter_ms` and `timing_scatter_fraction` (the median timing scatter over the whole take, in ms and as a share of the beat; 2% or more is no regular beat), `bph`, `beats_found`, `beats_expected`, `rate_s_per_day`, `bph_measured` and `bph_measured_se` (the beat rate heard from that rate, as for `analyze`; off every standard rate, the caveat `off_standard_rate`'s; left out with no rate), `amplitude_deg`, `beat_error_ms` (signed: from the unlock, else from the drop where the unlock is not found, as `session`'s reading gives it), `beat_error_source` (`unlock` or `drop`; null with no beat error, and not in documents from before it was added), `clipping`; `watch_heard` and `clipping` cover the whole take; the readings are those `session` gives for a take by itself (beside others, `session` leaves out one holding under 10 s after its Settle), null when no regular beat is found or the stretch after settling is too short; `caveats[]`: why there are none, each as `session`'s reading codes it: `no_watch` with its `reason`, and `set_rate_disagrees` with the rate `heard`, where the take beats at another rate than the one set; neither where a watch is heard, nor where the reason is `no_beat_sound` (#3472) or `every_second_beat` (#4472); and, a watch heard or not, `other_rate_heard` (`heard`, `from_s`, `to_s`), another watch heard in the take and left out of the beats; `input_failed`, why the input failed where that ended the take early, else left out (#4755)); `record/1` also had `verdict` (`ok`, `no_watch_heard`, `clipping`) and left a take with no watch heard or clipping out of the session; see [`record`](#record) |
| `session` | `session PATHS --json` | `watch`, `owner`, `notes`, `calibre`, `bph` and `lift_deg` (the session file's, as used), `input.settings.calibre` (the table calibre used, from `--calibre` or the session file's `calibre` line) and `calibre_notes` (where explicit values disagree with it), per-position `readings` (a reading's `measurement.rate_s_per_day` is made as `analyze`'s is, from 35 min heard the time gained over the time heard; its `position` is a position's code, or for typed angles of My List their written form, such as `Wrist Out (tilt 30°, rotation 90°)`, #3062; in recordings listed by hand, or a test of the six, `report.states`, with its `x`, `d_*` and `beat_error_max`, is over the six positions alone, DU, DD, CU, CD, CL and CR, so readings at the 45° stops and typed readings are left out of it, which `report.six_note` says in core's words where it applies, as do the text, `report.html`, the MCP summary and its view, #3153, #2998, and typed readings are left out of `position_lines` too; in a test of other positions, its positions, typed ones too, are in all of these, and `test_positions` lists them; typed readings are always rows of their own in the text and CSV reports), `left_out[]` (each entry with nothing to read, which has no reading: `file`, `position` (Witschi's code, as a reading's), `start_s` and `why`, the reason as text, such as a given `settle_s` that leaves its stretch nothing, or, in a take of two or more stretches, one holding under 10 s after its Settle, less masked time: `5 s measured after settling, 10 s needed` (#3006); empty when none is left out), `report`, which holds Witschi's characteristic values in `states[]`, one for each state of wind, fullest first and the readings with no wind given last as a state of their own (`wind_h`: hours since full wind, null where not given; `positions` (each position's figures over its readings, each with its standard error beside it: `rate_se_s_per_day`, `amplitude_se_deg`, `beat_error_se_ms`, the ± the app's tables write, the standard error of the mean of the readings each figure averages; null where core gives none, as under 30 values, #1576; a beat error's only where it is read from the unlock), `x`, `xh`, `xv`: the mean rate over all, the horizontal and the vertical positions; `amplitude_mean`, `di` (6H minus CH, s/d), `beat_error_source`, `beat_error_sources`, `caveats`, and `d_rate`, `d_amplitude`: the largest difference between any two positions; `dv_rate`, `dh_rate`: the same among the vertical or the horizontal positions; `dvh_rate`, `dvh_amplitude`: the vertical mean minus the horizontal mean; `beat_error_mean`: the mean unsigned beat error over the positions read from `beat_error_source`, ms, null when fewer than two positions are read from it; `d_beat_error`: the largest difference between the positions' unsigned beat errors, ms; `beat_error_max`: the largest unsigned beat error itself, `beat_error_ms` and its `position`, from the same chosen source and over at least two of its positions as `beat_error_mean`, null otherwise; `beat_error_max_se_ms`: its standard error, that of its named position's figure (that position's `beat_error_se_ms`), null where there is no largest or that figure has none), and beside `states[]` `im` and `im_all` (the largest isochronism over the positions leaving out 12H, as NIHS 93-10, and over all of them, signed, s/d) and `ie` (the change of the mean rate X from the fullest to the least wound state whose wind was given, over the positions measured in both, s/d), `isochronism` per position across the states of wind that were given (`from_wind_h`, `to_wind_h`, `rate_change` s/d, `amplitude_change` deg, `beat_error_change` ms; each null where the two readings don't compare, and `im`, `im_all` and `ie` with the rates they are over, #4878, see [sessions.md](sessions.md#between-states-of-wind)) and `findings` (`code`, `recording`, `title`, `evidence`: conditions found in the sound, such as `no_regular_beat`, `clipping` or `cycle_wheel`, with no severity or advice), `test_positions` (the positions the take's test was of, read or not, where they are not the six: `states[]` are then over these, and `xh`, `xv`, `dv_rate`, `dh_rate`, `dvh_rate`, `dvh_amplitude`, `di`, `im`, `im_all` and `ie` are null where the test wasn't of every position they are over, see [sessions.md](sessions.md#a-test-of-other-positions); left out for a test of the six and for recordings listed by hand, whose `states[]` are over the six, #3727), and `position_lines` (one for each of `states[]`, in its order: `wind_h`, `name` (the state's heading: `Full wind`, `24 h after winding`, `Wind not given`) and `rate`, `amplitude`, `beat_error`, each the position line the app, `report.html` and the MCP view draw: `series`, `title`, `unit` (`s/d`, `°`, `ms`), `lanes[]` (horizontal positions then vertical, each in the table's order: `position`, `group` (`horizontal` or `vertical`), `name`, `value`, `text` (the figure with its unit, `+10.2 s/d`), `full_wind` (on a later state whose wind was given, the full-wind test's figure at that position, when the fullest state is the full-wind test, 0 h, and the two figures compare, by the rule that gives `isochronism[]` its changes, #4890; else null), `full_wind_text`, `hover`, the words a hover shows, and `figures`, the hover without the name, as the charts beside the first give it, `pm` (the figure's standard error, the ± its bar is drawn by; null where core gives none), `bar` (`[lo, hi]`, the ends of that bar as every surface draws it: `value` ± `pm`, a beat error's stopped at 0; null with no `pm`), `figure_pm` (the figure without its unit and with its ± after it, as the app's table writes the cell, `+10.2 ± 0.4`, the ± rounded up; the figure alone where there is no ±)), `averages[]` (`of`: `all`, `vertical` or `horizontal`; `name`, `value`, `text`, `hover`: the state's own `x`, `xv`, `xh` and their amplitude and beat error counterparts), `key` (`["This test", "Full wind test"]` when lanes carry full-wind figures, else null), `extent` (`[lo, hi]` of every figure drawn and of each lane's `bar`) and `axis` (`[lo, hi, step]`, the value axis every surface draws)), all five inside `report`; each reading's `cycles[]` (`series`, `period_s`, `size`, `size_unit`, `significance`, `beyond_simulated` (as for `long`), `explained` (the share of the series' variance; for a rate cycle, found in the beat timing, it is no measure of the line and no text gives it), `wheel`, `nearest_wheel` (the nearest listed wheel and its offset in percent of its turn, `null` past 10% of it, `longterm::NEAREST_WHEEL_REACH`), `fraction_of`, and `harmonic_of`: `period_s` and `n` of a longer cycle found in the same series whose period is this one's times `n`, as `long`'s search marks it, else `null`, and on a rate cycle `note`, as `long` gives it, which ends the cycle's finding too (#4425); a cycle so marked is a harmonic of that one, and `findings` report it with that cycle, not on its own, unless it is a wheel's own line (`wheel` set) or explains more of the variation than that cycle does: then it is reported in its own right, with the mark as a note that says whether that cycle is weaker or stronger); each measurement's `amplitude_states` and `rate_states` give the two-state finder's figures: `two_levels` (all the tests hold), `blocks`, `block_s`, `low`, `high`, `low_share`, `separation` (Ashman's D), `delta_bic` (BIC of one level minus two), `switches`, `dwell_low_s`, `dwell_high_s`, `switch_every_s`, `spread`, `period_s`, `regularity`, and for amplitude `tick_change`, `tock_change`, `beat_error_unlock_ms`, `beat_error_drop_ms`, `tick_unlock_ms`, `tock_unlock_ms` (each a low and high pair), `tick_split_alone`, `tock_split_alone`, `tick_edge_split_alone`, `tock_edge_split_alone`, `one_sided` (one side carries the split alone) and `unlock_jump` (the unlock beat error jumps between the levels while the drop's does not); see [sessions.md](sessions.md#two-states). Schema `timegrapher.session/7` (version 7: an isochronism row's `rate_change` is null where the two rates don't compare, #4878; version 6: a Complication Test's take has no averages, below, #3945; version 5: a reading's `measurement.beats` and `clean_fraction` are 0 where no watch is heard, #2738; version 4: `bph`, at the top and on each reading, is the rate set or heard, null on Auto where no watch is heard, or where the verdict still waits under 10 s and the rate was only guessed, #2566; version 3: readings with no `wind_h` are a state of their own, `wind_h` null, no longer pooled with full wind; version 2): no tolerance, limits, verdicts, quality factor N, finding severity or advice, or two-state verdict or confidence, and no `--tolerance` flag; a session file's `tolerance` and `[limits]` are read and ignored. Also written to `summary.json`; see [sessions.md](sessions.md) Each reading's measurement has `breaks` too, with the same meaning, when its stretch holds one, and `masked_s` (the seconds masked out of the measured stretch by the session file's `masked`; present only when some are) with the caveat `masked`. Each reading's `measurement` also carries `confidence` (`rate`, `amplitude`, `beat_error`, each `se`, the standard error in the reading's unit, as `analyze` gives it; `null` when no regular beat is found) and `caveats[]` (as for `analyze`; `lift_unknown` when no `--lift`, session-file `lift` or known calibre gave the lift angle). Each reading gives `bph_measured` and `bph_measured_se`, the beat rate heard from its measurement's rate and that rate's ±, as for `analyze`, on the clock that rate is on; off every standard rate, where the rate is null, the caveat `off_standard_rate`'s; left out when the measurement has no rate. Each reading's `reference` is the session file's (`rate_s_per_day`, `amplitude_deg`, `beat_error_ms`, `source`, and `clock`, `own` or `sound_card`, when given). A take kept as its analysis alone (`audio = false` in its session file, an `analysis/` folder and no sound; see [sessions.md](sessions.md#a-take-kept-as-its-analysis-alone)) is read from its kept beats, and `input.settings.analysis_only` gives `note` (no sound was kept) and `measured_by` (the software that measured it, whose beat shape each reading's `shape` is); it is `null` for a take with its sound. Each reading's `shape` also gives `from_s` and `measured_s`: the stretch of the recording, in seconds from its start, that the beat shape was measured on. On a take the stand turned through positions (a `cycle` in its `power-reserve.json`, its session file as the app writes it: one entry reading the whole take, or an entry before it for the position the stand turned the watch from, which is in `left_out` with "before the run began", #3440) there is one reading for each position, over all its visits together, and each has `run`: `from_wind_h` (hours after full wind at the run's start, null where not given), `length_h` (true hours, first beat to last), `visits` (visits read), `middle_h` (the middle of its measured time, true hours from the first beat, or null) and `text` ("over a 24 h run from full wind"). Its `wind_h` is null: it is over the run, not at one state of wind, so never call it full wind. Its `cycles` is empty, its measurement's `masked_s` counts the time between its visits too, `states[]` and `poise[]` give the same words as `run`, and `report.run_note`, given only where two or more positions were read, says that differences between them can include some of the watch running down; all of these are left out for any other take; a reading's `temperature` is its take's, as `watches show` gives it, and `report.temperature` says it in core's words over the readings, "Temperature: 22.4 to 22.9 °C." or "Temperature: 22.5 °C, typed in.", both left out where none was given, #739. See [sessions.md](sessions.md#a-take-the-stand-turned-through-positions). `report.test_note` (left out when none): what to say before the figures, in core's words: that the take is of a test stopped before any position was measured, so its figures are of its sound, not of a test ([sessions.md](sessions.md#a-test-that-measured-nothing)), or a Complication Test's results. `report.complication` (left out for any take but a Complication Test's, [sessions.md](sessions.md#a-complication-tests-take)): `test` (`whole`, or `part` for one stopped early) and `on_less_off`, null for a test in part or with a stretch left out, else `amplitude_deg`, `rate_s_per_day` and `beat_error_ms`, each the On stretch less the two Offs joined at its middle (core `complication::change`): `value`, `se` (its standard error, null where a stretch has none) and `text` (`21 ± 1° lower with the complication on`), or null where a stretch lacks the figure, and `beat_error_source` (`unlock` or `drop`, the one that all three stretches' beat errors are from in `beat_error_ms`; null where that is null). Such a take has no averages: `states`, `position_lines` and `isochronism` are empty, and `im`, `im_all` and `ie` null, whatever its other entries. Each of the test's readings has `complication`, `off` or `on`, left out of any other reading. `poise[]` (left out when empty): the Dynamic Poise fit of each state of wind whose upright readings number five or more (the 45° stops 1H30, 4H30, 7H30 and 10H30 with 3H, 6H, 9H and 12H; core `poise::by_state`, the fit the app's Dynamic Poise pane shows), fullest first and wind not given last, each `wind_h` (null where not given) and `fit` (`positions`, `wave` (`mean`, `size`, `peak_deg`, each `value` and `se`: the measured rate wave, s/d and degrees from 12H), `wave_clear` (whether its fastest hour is named), `heavy_spot` (the inferred poise error, or `null` with `withheld` saying why), `withheld` (`null` when the heavy spot is stated; else an object: `why`, one of `null_band`, `no_amplitude`, `no_fit`, `no_se`, `within_noise`; with `null_band`, `angle_deg` and `amplitude_deg` of the stop named, which among those in reach of 219.5° is the one whose amplitude is in the band, nearest 219.5°, or with none, the one whose ± reaches furthest into it, and `reached_by_se`, that amplitude's ±, when only its ± reaches the band, left out otherwise), `caveats`, `amplitude_wave`, `amplitude_min_deg`, `amplitude_max_deg`, `text`, `short_text`, `heavy_text`, the words the app shows) and `picture` (what the app's and the MCP view's Plot and Dial draw, core `poise_picture`: `points[]` (`angle_deg`, `code`, `rate_s_per_day`, `rate_se`, `text`), `wave` (the fitted wave as `[deg, rate]` pairs), `fastest` (`at` degrees, `rate_s_per_day`, `name`, once the wave is clear) or null, `slowest_deg`, `mean` (`at`, `rate_s_per_day`, `name`: the average as a line on the picture) or null where the stops don't go evenly round the dial, `average` (the table's Average row, as text; null with no wave), `axis` (`[lo, hi, step]`, s/d), `key`, `heavy` (the facts box's row), `hours` (`[deg, code]` round the face), `title`, `hour_axis`, `dial_key`, `top_deg` (the hour the Dial turns to the top: the upright stop last read, passing over a reading measured under 10 s (core `poise_picture::read_for_rest`, as the app's table reads a position), degrees from 12H, as the watch sits in the stand with its dial facing you, core `poise_picture::rest_top_deg`; null, 12H at the top, when none is read, #1993)). `poise_compare` (left out when there is none): the two-amplitude comparison (core `poise_compare::compare_states`, #2672), given where the session holds at least two states of wind with upright readings and at least one of them has the five or more a Dynamic Poise fit needs, so a Positions Test's four upright positions at two states give none. It sets the state with the highest mean upright amplitude against the one with the lowest (of states at equal amplitude, the fuller-wound is `full`: fewer hours since full wind, then a Full Wind mark, wind not given, and let down last, and of two alike the first listed; core `poise_compare::is_fuller`, which the app's Compare With uses too), or names a state that lacks a fit: `full` and `low` (`wind_h`, `positions`, `amplitude_deg`: the mean upright amplitude, or null; `marked`, the Wind the app's take mark gives, `full_wind` or `let_down`, naming the test where `wind_h` is null; left out when there is none, and a session never sets it), `outcome` (`outcome` one of `agree`, `disagree`, `cant_tell`; with `agree`, `size` and `peak_deg` (each `value` and `se`: the one heavy spot fitted over both tests, s/d at a small swing and degrees from 12H), `named` (whether its place is stated) and `other_under_s_per_day` (the bound on any part that does not follow the balance's amplitude); with `disagree`, `amplitude_wave`, `slope` and `amplitude_se`; with `cant_tell`, `why`, one of `no_fit` (`wind_h` and, as on a side, `marked`, `lacks`: `positions`, `amplitude`, `rate_se` or `fit`), `null_band` (`wind_h`, `marked` as for `no_fit`, `angle_deg`, `amplitude_deg`, and `reached_by_se` when only its ± reaches the band), `alike` (`sigma_v`, `wave_s_per_day`) or `scatter` (`chi2`, `dof`)), `delta_chi2` (the joint fit's χ² less the separate fit's) and `lift_scale` (the lift scale the joint fit took), these two null where the comparison stopped before its fits; `agree_chi2` (the bar `delta_chi2` is held to, 6.18), always given; and `text`, the answer in core's words. No isochronism is taken off, as for `poise[]`. `poise_trial` (left out when there is none): the trial correction (core `poise_correction::correct`, #2672), given where the take read is a Dynamic Poise take of a watch in a Watches folder and an older Dynamic Poise take of that watch keeps a trial (`poise-trial.json`; the trial and the tests are found by core `poise_balance::trial_tests`, as the app's Balance view finds them): `before` (the folder name of the take the trial was recorded after), `after` (the first Dynamic Poise take after the trial, by its folder name, null where it is the take read) and `later` (null, the take read, where it comes after `after`; left out otherwise), and `correction`, core's answer: `before`, `after`, `later` (each a side as in `poise_compare`, `later` null where none), `trial` (`place_deg`, named as a heavy spot is, and `balance`: `balance`, one of `rim`, `screws`, `nuts`, `turning_weights`, with `places_deg` and `adds` for the last three), `outcome` (`outcome` one of `share`, `done`, `not_seen`, `no_share`; with `share`, `point`, `low` and `high` (the share of the trial still needed and its range, trials), `offset_deg`, `place_deg`, `within_deg`, `back_view_deg`, `went_past`, `step`, `screws` (`first_deg`, `first`, `second_deg`, `second`, `first_level`, `second_level`) or null, `level` (`very_small` to `very_large`) or null, and `moved_off_deg` or null; with `no_share`, `why`, one of `no_fit` (`test`, `lacks`), `null_band` (`test`, `angle_deg`, `amplitude_deg`, `reached_by_se` when only its ± reaches the band), `scatter` (`chi2`, `dof`) or `wind_states`), `lift_scale` and `trial_chi2` (null where it stopped before its fits), `seen_chi2` (6.18), `caveats[]` (`kind`: `test`, with `test` and a fit's `caveat`; no two-amplitude comparison is passed, as in the app, so never `part_not_balance`), `text` and `short_text`, core's words. Where the newest trial, the Watches folder or a test it rests on can't be read, or a test it rests on (the take read included) holds upright positions at more than one state of wind (core `poise_balance::winds_mixed`), `poise_trial` is `error` alone, the reason in core's words: no older trial stands in for it. The kept tests are read as `session` reads the take, with the same options. `text_reports[]` (empty for a Complication Test's take): the plain-text reports written beside `report.html`, each `file` (`positions-report.txt` or `poise-report.txt`) and `text`, the whole report as core `text_report` writes it and the app's Save as Text… saves it; see [sessions.md](sessions.md). `csv_reports[]` (empty for a Complication Test's take; added in #2851, the schema unchanged): the same tables as CSV, each written beside its text report, `file` (`positions-report.csv`, `poise-report.csv` or, for a Power Reserve run and its hours, `power-reserve-report.csv`) and `text`, the whole table as core `csv_report` writes it and the app's Save as CSV… saves it: the watch and how it was read, then a row for each position with `Rate (s/d)`, `Rate Standard Error (s/d)`, `From Average (s/d)`, `Amplitude (°)`, `Amplitude Standard Error (°)`, `Beat Error (ms)` and `Beat Error Standard Error (ms)` (each standard error the table's ±: one standard error, at its figure's place, rounded up; empty where none), the summary rows and notes, and for two states the full-wind comparison. The file opens with a UTF-8 byte-order mark that `text` leaves out. |
| `report` | `report [RECORDING] --json` | the bundle's manifest: `created_utc`, `kind`, `note`, `os_version`, `recording`, `commands[]` (`args`, `cwd`, `output`, `replayable`), `files[]` (`path`, `bytes`, `sha256`), `consent`, `redacted`, `left_out`; the zip's path goes to stdout without `--json`; see [reports.md](reports.md) |
| `replay` | `report --replay BUNDLE --json` | `bundle` (when and by which build it was made), `damaged[]`, `commands[]` (`args`, `output`, `ran`, `error`, `moved[]` of `path`, `then`, `now`) |

Tick and tock: the tick is the side whose beats come late over the first few seconds, so each take starts with a positive beat error; nearer zero than 0.1 ms, it is the first beat heard. The engine cannot tell which pallet stone is which. Fields named `even`/`odd` or `a`/`b` mean tick/tock in that order, and people-facing text says Tick and Tock.

Rates are seconds per day, positive gaining. `analyze`, `session`, `long` and
`series` correct a recording's rate for the sound card's clock where its USB
lines, a clock log or a given or stored correction allows, and then say so
(`clock`, or a session measurement's `calibrated`): don't correct it again.
Else it is on the card's clock, which can be tens of ppm off (1 ppm is
0.0864 s/d).

### Reading window coverage

Session measurements carry `coverage.rate`, `coverage.amplitude` and
`coverage.beat_error`, each with `windows_used` and `windows_in_span`.
The denominator counts nominal windows within kept time, excluding windows
that reach into a mask, a break the take lists (a pause, a new position) or
another watch's part. Missing measurements inside kept sound count
against coverage. So does a window cut by a jump in the beats that nothing
lists: it was there to read, and wasn't (#4525). And so does a rate window with more than 1 s between two
good beats, whose rate is not used. Rate uses its 10 s windows; amplitude and beat error use
their amplitude-window grid. Beat-error counts follow the selected source.

Below 60% a measurement carries a `reading_windows` caveat naming the figure
and both counts. Below 10% the figure is null, the caveat kept: the rate
(`rate_s_per_day`, its spread, median and ±), the amplitude and the unlock
beat error alike. A rate is left out so only where the span holds 10 windows
or more, about 55 s: in a shorter one, one jump can leave no window clear of a
rate fitted on a good stretch. Nor is it left out where one side of the watch
is silent: few windows have good beats all through them, but the side heard
gives the rate. `analyze` and `long` leave them out by the same counts, and
carry the caveat for a rate left out so. The existing three-value minimum for a standard error is
unchanged. `unlock_coverage` remains for compatibility; the regression
harness uses core's amplitude coverage instead of its own 60% threshold.

### Beat-error provenance

Direct readings carry `beat_error_source`: `"unlock"` when the unlock was
found, `"drop"` when the reading falls back to the drop, and `null` when
neither is read. It accompanies the analyze summary, session `measurement`,
Watches `reading`, Power Reserve `hours[]`, and live `reading`. It describes the selected
beat error; the separate raw unlock and drop fields retain their meanings.
The choice and all measured figures are unchanged.

A reading heard on one side of the watch alone gives its rate, but no beat
error and no amplitude, as those need both sides (#4407). Both are heard
where the side with fewer good beats has at least two thirds of the
other's. Where the beats a rate is fitted on fail that, the beat error from the drop is null beside the rate: `overall.beat_error_ms` in `analyze` and
`long`, and `beat_error_ms` in a `session` measurement and a live reading.
A 2 s window is judged over the 10 s about it, as much as was heard, and
gives no beat error and no amplitude where they fail it: a take with a side
silent for part of it keeps the unlock's beat error and the amplitude of
the rest. All this is asked at the beat rate the reading is read at: on
Auto, a watch with one side silent all through can be read at half its beat
rate, where its one side counts as both, and a beat error is then given.

A drop-derived reading carries `{"code":"beat_error_from_drop"}` in
`caveats[]`, with `"why":"sides_disagree"` added when too few 2 s windows (under a tenth) give an
unlock beat error and most windows that found both sides' unlocks were withheld because
Tick's and Tock's unlock-to-drop times disagree, one side's unlock read on
the wrong sound (#1788);
with no `why`, the unlock was not found. Files saved by v1.3.0 and earlier
can also hold `"why":"unlock_inconsistent"` (the unlock's 2 s windows
disagreed on its sign, #1439); it is still read, and no longer given
(#4785). A window whose two sides disagree
(the longer more than 1.4 times the shorter on a Swiss lever; on a
co-axial, more than 1.4 times off the watch's own Tick-to-Tock ratio over
30 or more windows)
gives no unlock beat error and no amplitude, Tick's or Tock's: it counts as
not used in `reading_windows`. Library readings and Power Reserve hours now carry the core
measurement's caveats as well as its source. Older saved versions of those
two types can lack these additive fields; they read as a null source and an
empty caveat list, without guessing provenance for an old value. Withheld
readings have no source or drop-derived caveat.

Position and state aggregates select one source as described below. Live and
saved charts keep unlock and drop series separate. Older live trend documents
without source metadata keep their values in a separate unknown-source series.

## Calibres

The lift angle sets the amplitude, so take it from the calibre, never
from memory. `timegrapher calibres` lists the built-in table (the
crate's `data/train-wheels.json`, whose README says where each figure
comes from); `calibres NAME` shows one, matched on its name, its name
without the maker, one of its `family` names, or one of its
`former_names` with or without the maker, ignoring case, spaces and
punctuation. An unknown name exits 1. So does a name several calibres
share that is none's full name, with every one it names on stderr
("'861' names more than one calibre: Lanco 861 and Omega 861. Give the
full name of one.", core `calibre_store::Catalog::typed`, #4262). Every
`--calibre` goes by the same rule; a name the user gave a calibre of
their own is always theirs. `calibres --search QUERY` lists
the calibres that answer a looser query, best first: every word must
match a name, another name, or the maker under any of its names
(`data/makers.json`: "DD" for Dandong, "AP" for Audemars Piguet), so
"dd 3235", "DD3235" and "AP 3120" all work.

`calibres export --json` writes the shipped table as opentimegrapher.org's
calibre pages show it (`timegrapher.calibres-export/1`, above): one page
per row at `/calibres/<maker>/<calibre>/`, every line already worded by
core. The site's build runs it from a released version, so the site and
that version of the app say the same thing.

Wheel periods and calibres the user adds in the app are kept in
`calibres.json` in the settings folder (the one `TIMEGRAPHER_CONFIG_DIR`
overrides) and read over the table: `calibres NAME` lists every wheel
with its period and whether it comes from the table, the user, or is
still unknown. They stay on the computer and nothing is sent on its own.
The core builds a pre-filled GitHub issue address from them
(`calibre_store::Catalog::contribution_url`) for the person to open and
send themselves.

`analyze --calibre NAME` sets the beat rate, the lift angle and the
escape wheel teeth from the selected catalogue entry (52° and 15 teeth where it gives
none) and names `timing_periods` and `amplitude_periods` after that
calibre's wheels. `--bph`, `--lift` and
`--escape-teeth` still win over it. Without a calibre, `analyze` guesses
the beat rate from the first 10 s of sound. When a watch is heard after a
lead of noise and the sound where it starts is another rate, it reads the
recording again at that rate; when no watch is heard, it guesses again as
`session` reads a file, afresh at each 47 s chunk's sound until a watch is
heard, and reads the recording at that rate. Either way it keeps the second
reading only when it hears a watch and the first does not, or both do and
it kept a larger share of the beats its span holds (by more than 2
standard errors), or, within that, it is at twice the first's rate or
its rate fit's residuals (robust SD) are smaller, so a long lead of stand
noise before a slow watch does not set the rate (#1423). It
uses 52° and a 15-tooth escape wheel for its search, and
names no periodic component after a wheel unless `--escape-teeth` gives
the escape wheel. The calibre and
the settings used are in `input.settings` (`calibre`, `bph`, `lift_deg`,
`escape_teeth`). A watch whose rate differs from its calibre's (a
modified movement) needs `--bph`.

A sound file inside a take, one its folder's `session.toml` lists, is read
with the take's settings by `analyze`, `profile`, `shape`, `long` and
`series`, as the app opens it: a flag, then the session file's beat rate and
lift angle, then its calibre's, then the default (`take::stream_settings`,
the file found by `take_path::take_of`). A take recorded on Auto (its
`session.json` writes `bph` null, and no watch it was moved into set a
rate) is read on Auto: the session file's and the calibre's beat rate give
way, and only a flag sets one (`set_rate::read_as_recorded`; see
[sessions.md](sessions.md)). A session file that can't be read
leaves `analyze`, `profile` and `shape` on the file's own settings.

Direct `analyze`, `long` and `series` read the same custom names, aliases and
wheel overrides as `calibres` from `calibres.json`. A custom entry takes
precedence over a matching shipped name, following the existing catalogue.
Each command uses one resolved snapshot. `long` and `series` use the selected
train for naming periodic components. On a file outside a take their
`--calibre` sets the lift angle where `--lift` doesn't, but not the beat
rate, which `--bph` sets or the sound gives; inside a take the order above
holds. Explicit `analyze` flags still win, including an explicit 52°
lift and escape-teeth override. Without `--calibre`, an unreadable user
catalogue does not affect the command's defaults; with it, catalogue errors
are reported before reading audio.

`record` and `session` also accept the same custom names/aliases and wheel
overrides. A session resolves its catalogue once for all positions; flags
win over persisted manifest values/context, then catalogue values fill missing
settings. An explicit unknown calibre is an error, and so is one several
calibres share; an unknown manifest
calibre remains a descriptive label and supplies no assumed catalogue data,
and one several share is read as the first in the table, with a note on
stderr naming the others. `record --watch NAME` without a folder reads
the calibre in the library watch's own file the same way.
Regression benchmarks deliberately use only the shipped catalogue, so the
machine's custom entries or malformed user store cannot alter the benchmark.

## `clock`

```sh
timegrapher clock list
timegrapher clock measure [--device NAME] [--minutes 20] [--save]
timegrapher clock from-log LOG RECORDING --device NAME [--save]
timegrapher clock set NAME PPM
timegrapher clock forget NAME
```

Keeps each input's clock error in `clocks.json` (schema
`timegrapher.clocks/2`) in the settings folder: `$TIMEGRAPHER_CONFIG_DIR`,
else `~/.config/timegrapher` on Linux, `~/Library/Application
Support/timegrapher` on macOS, `%APPDATA%\timegrapher` on Windows. Each
entry is `device`, `id` (the input's endpoint id as `devices` lists it,
when it was measured on one; left out for an entry kept by name alone),
`port` (Linux: the USB port it was measured in, `alsa:usb:…`, #4164),
`ppm` (positive: the card runs fast, so uncorrected
rates read slow by `ppm` × 0.0864 s/d), `ppm_sd`, `span_s`, `measured_utc` and
`source` (`measure`, `log` or `set`). `measure` listens (nothing need be on
the microphone) and fits the audio that arrives against the system clock,
which must be kept by NTP; 20 minutes gives about ±0.3 ppm. On Windows give
it `--minutes 70` or more (#4769). `from-log`
takes the error from a recording's clock log, fitted with the breaks the
`session.json` beside the recording lists for the whole take, as `long`
fits it, so sound the take lost is not read as a clock error (#3405). It
refuses a recording whose `session.json` can't be read, lists a break with
no place (or a gap that isn't a number), or doesn't list that recording; a
break with no gap given is fitted as one of unknown length. Neither stores
anything without `--save`.

An input is told apart by its endpoint id (#2406): two inputs of one name
(two of the same USB adapter) each keep their own entry, and an entry kept
for one endpoint is never used for another. An entry kept by name alone
(`set`, `from-log`, or measured before #2406) is used for an input of
that name, except by the app while another listed input shares the name. A recording whose
`session.json` names no `device_id` (made before #2406) takes the one entry
of its name, and none when entries are kept for several inputs of that
name. On Linux a card's id is its name, which other makes can have and two
cards alike can swap, so an entry kept for one is used only for an input of
its name (#4172), and by its USB port: the entry whose `port` is the input's
is its own, whatever its card is called now. With another input of that name
listed no other is used. With none listed, the one entry of that name is used,
as a microphone moved to another port, and none when there are several. An
entry with no `port` (from before #4164, or a store v1.2 has written since) is
not used while two of its name are listed, until each is measured again. Where
that leaves entries with the same name and `id`, all of them are left out as
the store is read, since nothing tells them apart, and `list` says so on
stderr. Two
alike put into each other's ports can't be told apart: each has the other's.
A take's `session.json` names the port as `device_port`, so it is read with
the entry measured there. A take whose `session.json` has `"device_twin": true` (another input
offered then had its name) is read as the app read it live: an entry kept
by name alone is not used for it, and on Linux, where it has no `device_port`,
none is (#4501). `forget` takes the name, or the id where two entries share a name, or the
`port` where they share the id too, or the name as `list` prints it, as
`--device` does; a shared id means the
one entry of it with no `port`, if there is just one. Where several entries
fit, it names them and forgets none.
`set` and `from-log --save` take the input's name or id too: they replace
the entry already kept for that input (keeping its id), refuse a name
several stored inputs share, and keep a new name by name alone, saying on
stderr that only an input of that name uses it. A USB port
(`alsa:usb:…`, a `kept_id`) is refused as a new name, since no correction
is looked up by it. An error past 100 ppm either way is kept, with a note
that a sound card is rarely that far off.
On Linux, two cards of one name get their ids in the order they were
plugged in, so two entries can have one id.

A store written before #657 (`timegrapher.clocks/1`, `ppm` positive when
the card was slow) is read with each `ppm`'s sign changed, and saved back
as `/2`. Store loading and saving require schema `timegrapher.clocks/2` and validate
all entries: `ppm` must be finite with `1 - ppm * 1e-6 > 0`, `ppm_sd` must
be finite and nonnegative when present, and `span_s` must be finite and
nonnegative. Missing/null `ppm_sd` means unavailable; zero ppm, zero standard
error and a manual entry's zero span remain valid. These are mathematical
domains, not calibration quality limits. An invalid store produces a path
and field error rather than an empty store, and cannot be overwritten by
`set`, `forget` or a saved measurement. Invalid values supplied programmatically
are rejected before creating directories or writing a store. This is boundary
validation, not automatic validation of every constructed `DeviceClock`.

`measure --save` and `from-log --save` validate the store before device/audio
work, then reload it before merging the result so intervening changes are
retained. A store that becomes invalid meanwhile prevents saving. Without
`--save` these commands do not need the store. An explicit `--card-ppm`, including
zero, still bypasses stored correction lookup. A fresh desktop microphone
session loads the store before querying/opening devices or replacing its
current context; load errors stop the start and are shown. A resumed session
retains its already-selected correction even if the store has changed. Keeping
a measured correction changes the app's selected correction only after a
successful save. Forgetting it in the app's Settings (Quartz Correction)
removes the entry from the store and, when it is the input of the
microphone session in hand (listening or stopped), clears the app's
selected correction too. No correction is selected when a valid store has
no matching input. Fix an invalid store explicitly; these operations do
not repair it.

`analyze` adds the corrected rate beside the card's: with `--card-ppm N` (ppm fast),
`--device NAME` (the stored input's name or its id from `clock list`; a
name several stored inputs share is refused, naming each), or a
stored entry for the input the recording names, its
document gains `clock` (`ppm`, `from`, `rate_error_s_per_day`,
`rate_s_per_day`), and its headline `rate_s_per_day` and
`overall.rate_s_per_day` are that corrected rate (`analyze/3`, #2105).
`rate_card_s_per_day`, `rate_p05`, `rate_p95` and `overall.period_s` stay
on the card's clock, as tg reads it, so comparisons with tg and the
regression baseline are unchanged. `long` applies the correction to its
whole report (see [long-runs.md](long-runs.md)).

A clock log (`--clock`, or a recording's `clock` in its session file)
under 10 entries or measured to a standard error over 20 ppm corrects
nothing. It then only places its breaks, and the rates go on the
correction given or stored for the input, as with no log, or stay on the
card's clock when there is none. A log's entries in the first 3 s of sound
and its last one only show breaks: they don't count towards the 10 or measure
the card (#4851). `session` gives that correction in
`clock_ppm` and names both in `clock_source`; `series` in `clock.ppm` and
`clock.from`; `long` in `clock.ppm` and
`input.settings.clock_correction`. Whichever was used, the fit's `withheld` gives `ppm`, `ppm_sd`, `points`, `span_s`
and `reason` (`few_entries` or `unsure`). When the recording has USB
lines they set the rate even with a clock log, which then only places its
breaks; `withheld.reason` is then `usb_lines`. On Windows the sound comes at
the computer's pace, and a microphone's clock shows only as a 10 ms block
more now and then. Until two have come with no break between them the log can
only bound the clock, and a correction given or stored that it can't rule out
sets the rate; `withheld.reason` is then `known_correction` (#4769).
`measure --save` and
`from-log --save` refuse a measurement under 10 entries or with a standard
error over 20 ppm, saying what was measured, and one that only bounds the
clock; without `--save` it is still reported.

## `record`

```sh
timegrapher record FOLDER --position DU [--seconds 120] [--device NAME]
                   [--watch TEXT] [--calibre NAME] [--bph N] [--lift DEG]
                   [--wind-h H] [--temperature-c C] [--file AUDIO] [--live PATH]
                   [--stop-file PATH] [--json]
```
```sh
timegrapher record --watch NAME [--library DIR] --position DU [...]
```

Records one position of a test, for `--seconds` (default 120), and stops.
It listens only while it runs, says on stderr what it is recording and
for how long, and prints `done: the watch can be moved` when the watch may
be turned. An agent runs it once per position, after telling the person
which way to turn the watch, and never on its own initiative.

Each run makes one take folder in FOLDER holding the same files as a
recording the desktop app saves (`audio-001.wav`, `clock.csv`,
`session.json`, and a `session.toml` the app opens it with; a take paused
and resumed in the app also has a `breaks` list in `session.json`,
described in [app.md](app.md)). `record` names the folder after the start
time, the watch (when given) and the position, as in
`2026-10-08T21-30-00_Yacht-Master_DU`. The app names its saved copy after
the start time, then the watch's name and the calibre when they are set,
with no position (`2026-10-08T21-30-00_Yacht-Master_Dandong_3235`). An app
copy saved after a finished Positions Test also holds
`positions-test.json` (format `timegrapher.positions-test/1`): run just
after winding, that test's results for the same test 24 hours later; run
24 hours after, its results with `wind_h` and the full-wind results it
was set against (`against`). Either half's file holds `listened: true`
when its figures are the ones heard while listening, not read again from
the saved take: the read failed, never finished, or never ran; see [app.md](app.md). A guided test's app copy also holds `test-marks.json`
(format `timegrapher.test-marks/1`), the test's marks for the strip;
`session` and `record` neither read nor write it. `record` never writes
`positions-test.json`. Its keys, among them the watch, calibre, beat rate, lift angle and
the test's settling and measuring times, are in [app.md](app.md). The take
is analysed at once. Whether a regular beat is found
(`watch_heard`, with the timing scatter behind it) and clipping are
measured over the whole take, so a short take still gets them.
The readings come from the stretch `session` will read: the check skips
the take's `settle_s` from the session file (20 s but at most half the
take when the file gives none, as one `record` writes does; one given is
kept up to the take's end) and reads the rest
on the sound card's clock, as `session` does, so the check and the report agree on a take
`record` creates (they can differ where `session` reads it otherwise, as
[sessions.md](sessions.md) lists); they are
null when no regular beat is found or that stretch is too short to hear
the watch on its own. Every take is added to `FOLDER/session.toml`
(written on the first take with the watch, calibre, bph and lift, then
appended to, comments and all) with its position,
`wind_h` when given, and start time, and a comment line above the entry
for each fact worth seeing there ("No regular beat found (timing scatter
X ms, Y% of a beat)", "N% of beats clipped"); the exit code is 0. If the session file changed while the take
recorded and now gives another calibre, escapement, beat rate or lift, the take is not added: it is
kept on its own, and `record` exits 1 with an error naming the take's folder
(#2407); a Power Reserve Test's `power-reserve.json` is then written in that
folder, beside its own `session.toml`, not in FOLDER (#2596). A session
folder keeps one Power Reserve Test's run: `--power-reserve` into a FOLDER
that already holds `power-reserve.json` is refused (exit 1, before anything
is made), and a test that finishes after another test into the same FOLDER
wrote its run is not added either: it is kept on its own, with its run in
its own folder, and `record` exits 1 naming that folder (#2654). Whether
to record a position again is the agent's call from those facts.
`timegrapher session FOLDER` then reads every take in the session.

`--calibre` fills bph and lift from the calibre table when they are not
given. A session file already in FOLDER sets them for every take; a
`--bph`, `--lift` or `--calibre` that disagrees with it is an error, so one session is
measured one way. So is a co-axial `--calibre` where the file names no
known calibre and no `escapement`: its takes are read as a Swiss lever's (#4611).
So is a beat rate or lift given, by its flag or by `--calibre`, that the file
leaves out, unless the calibre the file names gives the same: `session` would
read the take without it. The error says the lines to add to the file (#4614).
`--wind-h` is the hours since full wind (0 for the
fully wound half of a test, 24 for the run-down half); without it the
take carries no `wind_h`, and the report says the state of wind was not
given. `--temperature-c` is the temperature a person read, °C, from -40 to
125: it is kept to a tenth in the take's `session.json` as typed in, and no
figure is changed by it. `--file` reads a
recording instead of the microphone, at once rather than in real time,
to try the command.

Without a FOLDER, `--watch NAME` names a watch in the app's library
(found as `watches show` finds it: by its name, ignoring case and spaces
at either end; the library is `--library DIR`, default `Timegrapher Data`
in the home folder). The session folder is made among that watch's
takes, named by the date and time it started in this computer's time
(`2026-10-22 09.15`, with ` 2` and so on added when that name is taken;
unlike the app's one-position takes, no position is added, since more
positions can go into the folder later), and the watch's calibre, beat
rate and lift angle fill in those not given, the calibre's own beat rate
and lift angle as they are now where it has them, as in the app; the
session file's `watch` is the watch's name. The `--json`
document's `library_watch` names the watch (null when FOLDER was given),
and `session_file` is in the new folder: give that folder as FOLDER to
record the next position into the same test. The session folder is then
one take in the library, with the positions of every take in it; it has
no `session.json` of its own, so `watches` lists it with no start time,
length or `at_end`. Recording into the library holds its lock for the
whole take, so it is refused (exit 1, before anything is made) while the
app has the library open, as a second copy of the app would be; the
same holds for a FOLDER that is one of a library watch's takes.

`--power-reserve` makes the run a Power Reserve Test, in place of
`--seconds`: it records in the one position until the watch stops (the
last beat heard before 10 minutes with none, as the app's Power Reserve
pane finds it) or 80 hours pass, then reads the take's sound on the take's
clock log at the rate given; on Auto, its hours at the rate all its good
beats fit best, and its run and stop at the one the watch was heard at last
(core `power_reserve::TestRate`), checks a stop against
the take read as `session` reads it (core `power_reserve::of_test`,
`confirmed`), and writes the run to the session folder's `power-reserve.json` (in the
take's own folder instead when the session file doesn't list the take; see [app.md](app.md), Power Reserve: the
start, position, `ending` (`stopped`, `stopped_under_noise` for a stop found
after noise that may have hidden the watch, `noise_s` seconds of it, so "at
least" as long as heard (#4750), `by_hand` for one a person stopped,
here with `--stop-file`, `take_ended` for a recording whose sound ran out,
such as a `--file`, `plan_ended` for an app test its test plan
ended, `limit`, `stop_not_confirmed` for a stop the
live check found that the saved reading doesn't show (its last beat less
than 10 minutes before the end, core `power_reserve::confirmed`), or
`input_failed` (the microphone gone or silent for 10 min), or
`recording_failed` or `turn_back_failed` (an app test whose
stand couldn't turn the watch back after Set Up), each of the last four "at least" as
long as heard), the first and last beats heard, `silent_s` (seconds
listened to after the last beat; left out where not known: from 30 on, the
text says "with no beat heard for the last …" and not that the watch still
ran),
`run_s` in true seconds, `wind_s` (a plan Cycle's true seconds from the
plan's full wind to its first beat heard, left out at 0; the power reserve
is `wind_s + run_s`, core `Results::reserve_s`), `wind_h` (the hours after
winding the test began at, as the session file gives them, left out at full wind,
where not given and beside a `wind_s`: such a run is no power reserve, and the text
says "Ran 1 min 59 s in DU, from 24 h after winding"), the silences of 30 s or
more inside the run that the watch didn't run on through, and
`hours[]`, each hour measured as `session` measures a stretch, with
`read_s`, its seconds of whole 10 s readings, and `rate_se`,
`amplitude_se` and `beat_error_se`, each figure's ±: the standard error in
its own unit, as a stretch's `confidence` gives it, left out where the hour
has none and in results saved before them, and `temperature_c`, below), and `times`, `sound`: every
time is in seconds of the take's own sound ([app.md](app.md) says how a file
without it is read). Without a FOLDER the test
is one take in the watch's `takes/`, as the app files one (core
`library::power_reserve_take_dir`): the recording itself, in a folder named
by the date and time and "Power Reserve", holding its own `session.toml`
(`file = "."`, the `session_file`) and `power-reserve.json`, so the app
opens it on its run. Where no hour of it can be read as a watch's (noise
alone, a watch at another beat rate than the one given, but for half of it,
or under 10 s of one), there is no run: the report says "No power reserve run: the sound
couldn't be read as a watch's", no `power-reserve.json`
is written, and the take is kept and listed as any other. The `--json` document
adds `power_reserve` with the same contents, null where there is no run. Take the values from there: for
v1.2.1's sake the file itself keeps `plan_ended`, `turn_back_failed`,
`stopped_under_noise` and the
caveats `unlock_too_faint`, `rate_guessed` and `every_second_beat` in another way
([app.md](app.md) says how). `session FOLDER --json` gives
it too, as `power_reserve`, whenever the folder holds `power-reserve.json`
(the app's Power Reserve takes do), and leaves the key out otherwise.
Its `read_at` is the `lift_deg`, `escapement` and `masked` stretches
(`[[from_s, to_s], …]`, left out for none) its `hours[]` were read at:
the take's own, whatever `--lift` or `--calibre` gives. Where the file's were
read at another, as after a move to another watch or a mask saved since, they
are read again from the take, never written into it; where they can't be,
`hours` is empty and `read_at` left out.
Hours the file keeps with the `clock_unknown` caveat are read again too, where
the take has a clock its rates are corrected by, so they are on the clock its
readings are on; where it has none, or with a sound file gone, they stay as the
file has them.
Hours read at another lift angle, escapement or masks can't be read again with a
sound file gone from the take's start or middle: `hours` is empty, `read_at` still says what the file's were read at, and
the text says so.
`temperature_c` of an hour is the mean, in °C to a tenth, of the temperature a USB
sensor logged in it ([sessions.md](sessions.md), A take's temperature). It is there
only where nine tenths of the hour's `span_s` was logged, and left out otherwise;
time the take was paused counts as not logged, and a mask takes nothing from it. It
is always logged, never typed in: a typed figure is the take's own `temperature`,
with `source` `typed`. No figure is corrected for it. `record` logs none.
A run turned through several positions (its `cycle`) has `hours_read`
`whole_rounds`: each of its `hours[]` is the mean of its positions over
whole rounds, null in one with none ([app.md](app.md), Power Reserve). Each has
`mean_of` (`positions`, `rounds`: the whole rounds it rests on); with `rounds` 0
`read_s` says nothing. Where one pass of the positions takes an hour or more, each
of `hours[]` is one whole round, or the part round between or after them
(`rounds` 0): it starts at `start_s`, true seconds from the first beat, and lasts
`span_s`; `hour` is only the whole hour it starts in. Without `start_s` a row
starts at `hour`. A run kept before `hours_read`, or by the hour with such long
rounds, has its
hours read again from the take, never written into it; where they can't be,
`hours` is empty and `hours_read` is left out, and the text says so.

`--stop-file PATH` ends the recording early once PATH exists, as the
app's Stop does: another program creates the file (any content) to stop
it. It is looked for about four times a second. The take is kept, checked
and added to the session file as any other; with `--power-reserve` the
run ends `by_hand` and `power-reserve.json` is written with its hours, as
the app's Stop Test leaves it. The `--json` document's `stopped_early` is
true. A PATH already there when `record` starts is refused (exit 2, a
usage error, before anything is made), so a stop file left from an earlier run never ends a
new one at once; `record` never removes it.

A microphone that has sent sound and then sends none for 5 s, with no
error, is opened again, then every 10 s while it stays silent, and stderr says
so (#4541). One that is unplugged, or that Windows takes away as Remote
Desktop connects, is opened again at once in the same way (#4788). The same
take goes on, the time lost left out as a break, however short. Only the same
input is opened again. Once 10 min pass with no sound, or the input fails for
another reason, the take ends where its sound did: it is kept, checked and added to the
session file as any other (exit 0), with why in `check.input_failed`, on
stderr and in the note above its entry (#4755); a Power Reserve Test's
`ending` is `input_failed`. An input that never sent any sound, or sends it
faster than real time, ends `record` with an error (exit 1) and no take in the
session file. A stop file made while the input is being opened is seen once
that is done, which can take a while when the sound system doesn't answer.

`--live PATH` keeps the take's latest readings in PATH while it records,
for a live view (the MCP server's Live view reads it). The file is
replaced whole about once a second of audio, through `PATH` with a `.tmp`
extension and a rename, so a reader never sees half of it. The last one
says `done: true`. With `--file`, the recording is played back in real
time, as it would have been heard. The take, the session file, the exit
code and the `--json` document on stdout are the same with or without it.
The file holds one `timegrapher.live/1` document:

| Field | What |
|---|---|
| `position`, `seconds` | The take's position and length |
| `recorded_s` | Seconds recorded so far |
| `done` | The recording has ended (the take is still being checked) |
| `average_s` | The averaging time of `reading`, 10 s as in the app |
| `beats_heard` | Beats heard so far |
| `reading` | The live reading as the app shows it: `rate_s_per_day`, `bph_measured` and `bph_measured_se` (the beat rate heard from that rate and `rate_error_s_per_day`, as for `analyze`; off every standard rate, the caveat `off_standard_rate`'s; left out with no rate), `amplitude_deg` (`amplitude_error_deg`), `beat_error_unlock_ms` (the headline) and `beat_error_ms` (from the drop), `bph`, `beats_used`, `span_s`, `jitter_us`, `timing_scatter_fraction` (as for `analyze`), `snr`, `clipped_beats`, `clipped_fraction`, `watch_heard`, `finding_beat` (a regular run is being found, after silence, noise or the take's start: no figures yet), `fit_waiting` (a watch is heard, but over an average of 10 s or more the beats its rate is fitted on span under 4 s, as just after a dropout, so its figures are null until they span 4 s, #2731: where those beats run on to within 4 s of the reading's end, the watch is arriving and `finding_beat` is true; where they stop earlier in the window, as when a watch stops or is lifted off the stand, no regular beat is heard over it: `watch_heard` is false, with the `no_watch` reason `stops_early`, live readings only, #3375), `rate_error_s_per_day` (the scatter of 10 s windows over the run so far scaled to `average_s`, `null` until the take holds 30 of its every-other 10 s windows, about 300 s of beats; a shorter run borrows their scatter, #1470), `beat_error_unlock_error_ms` (the standard error of the 2 s windows) and `beat_error_source` (unlock, drop or null) and `caveats[]` (as `analyze` gives them, over the averaging time, including `lock_template_kept`: the beat template built from the first 47 s read both sides in a share of the 2 s amplitude windows lower by more than 2 standard errors than the one a short window gave, as live locks on, so that one was kept; a saved take's reading chooses the same way, #1503); readings are null until enough beats are heard, and whenever `watch_heard` is false (no regular beat found, as `analyze` nulls them; judged over the 10 s windows looking back at least 15 s from the reading's end, so a 2, 4 or 8 s average is judged as a 10 s one ending there; under 10 s of sound since the start or the latest break, regularity is not assessed) |
| `strip` | The paper strip: `span_s` (30), `period_s`, `generation`, and `beats` as `[time_s, lead_ms, side]` for the last 30 s. `lead_ms` is how early the beat came against a clock at the nominal rate, anchored on the first 16 beats as the app anchors its strip. `side` is 0 for the Tick and 1 for the Tock. `generation` goes up by one in each document written after the beats already given were numbered again: the sides named the other way round (mostly in the first 10 s, or after a jump), the beat template built again from the first 47 s taking over (#1327), or a new run of beats, on which the anchor is set again. Where every beat is numbered again, the anchor moves with them and each beat's `lead_ms` stays; where only the beats after a jump are, theirs move by a beat period. Beats in the newest 4 s may be timed again as their sound is heard whole; an older beat's `side` changes only when `generation` does. A reader draws the whole strip from each document |
| `trend` | The readings, read about once a second, as columns `t_s`, `rate`, `amplitude`, `beat_error`, and aligned `beat_error_source` (`"unlock"`, `"drop"`, or null). Beat error is signed: from the unlock, else from the drop where the unlock is not found. It keeps the whole take in at most 300 points, one step apart where a reading was heard: the first reading in each step of the take, the step starting at 1 s and doubling each time 300 points would be passed; the newest reading is always the last point |

The file stays bounded: at most 300 trend points, and 30 s of beats
(300 at 36,000 bph).

A take read for a co-axial escapement (beta: by its session file's
`escapement`, else its calibre's row, as `session` reads it) is read as
one while it records, in its `check` and in a Power Reserve Test's hours
(#2345): the live `reading` gives no drop beat error (`beat_error_ms`
null, `beat_error_source` `unlock` or null), carries `coaxial_beat_error`
as `analyze`'s does, and its `trend`'s beat error and the check's
`beat_error_ms` are the unlock's alone, null where the unlock is not
found.

## `doctor`

```sh
timegrapher doctor [--device NAME] [--card N] [--seconds 10] [--file WAV]
                   [--save WAV] [--apply] [--bph N] [--json]
```

Records a few seconds from the default input (or `--device`, matched against
the id or name from `devices`; a name two inputs share is refused with their
ids, here, in `record` and in `clock measure`, #4175), or reads `--file`, and reports in `check`.
A file is read with the beat rate, escapement and other settings `analyze`
reads it with: a sound file its folder's `session.toml` lists, with that
take's; `--bph` comes first. `input.settings.bph` is the beat rate used, null
where it was guessed. A `session.toml` that can't be read is named on stderr,
and the sound is read without it.

| Field | Meaning |
|---|---|
| `sample_rate`, `duration_s` | the sound read |
| `peak_dbfs`, `rms_dbfs` | level relative to full scale |
| `dc_offset` | mean of the samples relative to full scale |
| `clipped_samples` | samples at full scale; where none is, those at a level below it that the sound is cut at, up and down alike, or in flat tops (clipping before the level is set) |
| `bph`, `beats_expected`, `beats_found` | the beat rate used and the peaks the check found; where `watch_heard` is false no beats of a watch were found, so `beats_found` is 0, `bph` is the rate set or null with none set; `beats_expected` is null wherever no beats are counted, including while the verdict waits (`record/3`) |
| `tick_level_dbfs`, `noise_level_dbfs`, `tick_to_noise_db` | ticks against the background between them (high-passed at 1.5 kHz); where `watch_heard` is false the tick level is the noise's peaks |
| `signal_x` | median beat peak over the median envelope, the desktop app's "signal N×"; the median leaves out runs of exact zeros 1 s or longer (digital silence), and the beats in them; null where no beat is found outside those runs, or where the median of the rest is zero (all digital silence, or a muted input); white noise reads about 1.6×, a real empty stand up to about 3.5×, so an empty stand is told by `watch_heard`, not this figure (see [validation.md](../research/validation.md#signal-above-noise-signal_x-what-the-added-noise-tests-showed)) |
| `gap_rise_db` | background late in the gap over early in it, dB |
| `watch_heard` | whether a watch is heard, as `analyze` decides it; false where no regular beat is found, as on an empty stand |
| `rate_s_per_day`, `rate_corrected_s_per_day` | `analyze`'s rate on the sound card's clock, and corrected for it where the recording's USB lines apply (else null); both null where `analyze` gives no rate |
| `beat_error_ms`, `beat_error_source` | `analyze`'s headline beat error, unsigned, and where it is from (`unlock`, else `drop`); null where `analyze` gives none: no regular beat found, under 10 s of sound not yet judged, or a co-axial's unlock not found (a co-axial has none from the drop) |
| `not_assessed` | why `analyze` gives no figures though it hears a watch ("Beat regularity not assessed: 5.0 s of sound, 10 s needed"); null otherwise |
| `suggested_gain_change_db` | the change `--apply` makes: it sets the peak to about −10 dBFS (a −6 dB step when clipped) |
| `issues[]` | the conditions detected, each `code`, `title` (the condition with its figure) and `evidence` (the measurements) |

Issue codes, each a condition detected: `silent` (peak under −80 dBFS),
`too_quiet` (peak under −30 dBFS), `clipping` (three or more clipped
samples), `hot` (peak above −6 dBFS, not clipped), `agc_suspected` (the
background rises more than 3 dB between ticks), `no_ticks` (no regular
beat found, as `analyze` finds it, titled in its words; or `signal_x`
under 3×, a set-up condition that leaves the readings to `analyze`),
`sound_lost` (the computer fell behind reading the input, and some sound may be
lost; live only). After the first loss `doctor` listens for `--seconds` again, so
one loss still leaves a whole stretch to check. With more, it checks the longest
stretch between them, and `duration_s` is its length. The
text output shows the signal figure rounded down to 0.1×, so it reads
under 3.0× exactly when `no_ticks` names it faint.

On Linux, `mixer` holds the sound card's ALSA controls (read with
`amixer -c CARD scontents`; the card comes from `--card`, the device id, or
the only USB sound card), and each entry in `fixes` has the exact `amixer`
command. Automatic gain is turned off first and alone, because levels
measured while it acts mean little. On macOS and Windows the fixes say
which setting to change. Every fix has `requires_consent: true`.

With `--apply` the commands run and, when listening live, the check runs
again and appears as `after`. `doctor` exits 0 whatever it detects.

Example (illustrative): the C-Media USB timegrapher microphone arrives with automatic gain
on and the level at 16/16, and clips every tick:

```
$ timegrapher doctor
Level        peak 0.0 dBFS, RMS -10.7 dBFS, 10731 clipped samples
...
Detected     Clipping: 10731 samples (10731 samples clipped, peak 0.0 dBFS)
Mixer        card 2: 'Mic' 16/16 (+23.8 dB), 'Auto Gain Control' on
Changes --apply makes:
  - Turns off 'Auto Gain Control' on card 2, so the gain stays fixed.
      amixer -c 2 sset 'Auto Gain Control' off
Nothing was changed; --apply makes these changes.
```

## `update`

```sh
timegrapher update [--json]
```

Asks GitHub once whether a newer release is published (schema
`timegrapher.update/1`; `input.source` is the API address). The body is
`current` (this program's version), `latest` (`version` without the "v",
`url` of the release page, `published_at`, `notes` in Markdown) and
`update_available`. While no release has been published, `latest` is
null and `update_available` false, and it exits 0. It sends no account or
identifier, downloads and installs nothing, and never offers drafts or
pre-releases. When GitHub cannot be reached or is limiting requests, it
exits 1 with the reason on stderr. A person updates by downloading the new release
from `latest.url` ([install.md](install.md)). Builds without the default
`update-check` feature have no network code and say so.

## `watches`

```sh
timegrapher watches list [--all] [--library DIR] [--json]
timegrapher watches show NAME [--library DIR] [--json]
```

Lists the library the app keeps its watches and their takes in: schema
`timegrapher.watches/1` for `list`, `timegrapher.watch/2` for `show`. The
library is `Timegrapher Data` in the home folder, or the folder
`--library` names (a library chosen elsewhere in the app's Settings has
to be named this way); `library` is its absolute folder, and every
folder in the document is absolute too. It only reads: it takes no lock
and writes nothing, not even the library's cache, so it can run while the
app has the library open. `list` reads no sound, so a large library doesn't
hold it up. `list` gives every watch; `show` finds a
watch by its name, ignoring case and spaces at either end, and `show
Unsorted` gives the
takes Quick Listen made (`unsorted` true, `name` `"Unsorted"`,
`archived` false, `fields` empty, `photos` 0, and `calibre`, `bph`,
`lift_deg` and `notes` null). A watch's `bph` and `lift_deg` are those a
take of it would start with: its calibre's as they are now, where it gives
them, else the watch's own where in range, else `null` (core `Watch::take_bph`, `Watch::take_lift`). Where a
watch names a calibre and the user's calibres can't be read, `show` and
`list --json` exit 1 naming that file.
Deprecated: watches are kept or deleted, no longer archived. `archived`
stays in both documents, true only for a watch an older version of the
app marked and that has not been saved since (saving clears it), and
`list` no longer leaves such a watch out; `--all` is still accepted and
changes nothing.
A field the user never set is `null`. Each take's `path` is a standard
take folder to pass to `session`, `long` or `series` as it is; `audio` is
false for a take kept as its analysis alone, which can't be measured
again from its sound; `reading` is the take's own reading, its last
position as `session` reads it with no flags, but with no amplitude nor
beat error where no run of 10 s of beats between masks and breaks gives a
rate, as the app's cards then show none (`position`, `rate_s_per_day`
on the take's clock where `calibrated` is true, `amplitude_deg`,
`beat_error_ms` signed, from the unlock, else from the drop where
the unlock is not found, `watch_heard`), `null` for an
incomplete take, a Complication Test's, whose off and on readings are
never averaged (`session` gives each stretch's and On less Off, #3652, #3945), or one that can't be read (said on stderr). It is worked
out from the take's sound once, through the stream engine as `session`
reads it (about a minute for a 9 h take; the take's name is said on stderr
first), and kept in the user's settings folder (`readings.json`), so the
library is still not written; a take that changes is read again, and so
is one whose clock correction stored for its input, calibre as the user's
calibres define it, sound or clock log named outside its folder, or
program version changes. The reading is of the take's last position with
anything to read, as `session` leaves a position out when its settling
time covers it. Where the take lists that position as more than one entry
(a take in ten-minute files), every entry in it is read together as one
reading, as the app reads the whole take in that position (#2121). The text
output shows its figures. `at_end`, to be retired once the app shows
`reading`, is the readings the app showed when the
take was saved (`rate_s_per_day`, `amplitude_deg`, `beat_error_ms`
signed, from the unlock, else from the drop), not a new analysis, and `null` for a take saved
without them. Its rate is as the app showed it: it may be on the sound
card's own clock or already corrected, and the take doesn't say which, so
don't correct it; `reading` is the rate on the take's best clock. A take is `incomplete` when a file its session file lists
is not there, or a folder it lists holds no sound. A watch or take whose
folder can't be read is not listed: `unreadable[]` gives its file and what is
wrong with it, a `watch.toml` or `session.toml` that is missing among them
(said on stderr too, in the text form); a folder with nothing in it is passed
over (#4432). A NAME that matches no
watch, or a folder with no library in it, exits 1 with one line on
stderr naming it, except that `list` with no `--library`, before the app
has made its library in the home folder, gives no watches and exits 0
(as the app's Watches view says "No watches yet"). The text form of `list` gives each watch's calibre,
number of takes, the UTC start of its newest take (one with no
`started_utc` counts by its `named_start`, read in this computer's time
zone, here and in the order of `takes[]`) and its size; `show`
gives the watch's details and each take on a line, with its note, where
it has one, on a `Note:` line, its photos' file names on a `Photos:` line
and its `path` on a `Folder:` line under it. Each watch's `id` (in
both documents; `null` for `show Unsorted`) is the random id in its
`watch.toml`: it stays when the watch is renamed, so a program that keeps
its own record of a watch can find it again by it. A watch's folder
copied by hand has the same `id` in its file; the copy is listed with one
of its own, made from its folder's name and written into its file when
the copy is next changed. While two watches have one name, a command given
that name is refused, naming both folders, until one has another name.

### Changing the watches

```sh
timegrapher watches new NAME [--calibre C] [--bph N] [--lift DEG] [--notes TEXT] [--field LABEL=VALUE]...
timegrapher watches edit NAME [--rename NEW] [--calibre C] [--bph N] [--lift DEG] [--notes TEXT] [--field LABEL=VALUE]... [--remove-field LABEL]...
timegrapher watches add-take WATCH FOLDER [--move]
timegrapher watches move-take TAKE --to WATCH
timegrapher watches note TAKE [TEXT]
timegrapher watches keep-analysis-only TAKE
timegrapher watches delete-take TAKE --yes
timegrapher watches add-photos WATCH FILE...
timegrapher watches delete-photo PHOTO --yes
```

(each with `[--library DIR] [--json]`). The changes the app's Watches
view makes, each by the same function of core's `library` the app calls,
so a watch or take changed here reads in the app as one changed there.
`new` adds a watch (the first makes the library, in a folder that is
missing or empty); `edit` changes only what it is given, and the folder
keeps its name. `--calibre` takes a name from the calibre table or the
user's own calibres (`calibres --search` finds it; `""` on `edit` sets
none), and the lift angle and beat rate it gives become the watch's, as
in the app's form: `--bph` or `--lift` for a figure the calibre gives is
refused. `--field` sets a field the watch has (its label ignoring case),
or adds it as text. Every watch has the same fields, listed in the app's
Settings › General (#4833): a label not among them yet, or taken out of
them, joins them. `add-take` copies a take folder (a `session.toml` or
`session.json` with its sound, or `analysis/` for one kept as its
analysis) into a watch's `takes/`, or moves it with `--move`; it is put
together beside its place and moved in whole, so a copy cut short is
never a take, and a folder already in the library is refused, as is one
still being recorded ("… is being recorded now; stop its recording
first", core `library::plan_add`, the check the app's add makes too).
A take never saved, such as one a crash left with its `session.json`
alone, gets a `session.toml` there from what it was recorded with, with the
watch's name and settings written into it as `move-take` writes them
(#4398). One whose `session.toml` names no calibre, gives no lift angle or
only an assumed one (`lift_known = false`), and gives no `bph` other than
the watch's, has them written too where that watch has a calibre (#4647); a
folder of takes, only where each take in it is such a one. Any other keeps
its own. One kept as its analysis alone gets the watch's name, not its
settings.
`move-take` moves a take of the library (its `path` from `show`) to
another watch, filing one from Unsorted, and writes into its
`session.toml` the watch's name and the calibre, lift angle and beat
rate the watch sets, as the app's move does (core
`library::file_take_under`); a take recorded on Auto moved into a watch
that sets a beat rate is read at that rate from then on, and a take kept
as its analysis alone keeps what it was measured with. What the watch it
leaves had set in it goes: where the new watch leaves one of those unset,
the take is read with what its `session.json` says it was recorded with
(#4268). A value in the take that isn't the one that watch sets now stays:
one picked for the take there, or one the watch had before it was edited.
A take `record --watch` filed is a folder of takes, and each one's
`session.toml` is written too (#4309). A take begun with no watch, and
with no `wind_h`, gets its hours since the watch's full wind, where that
came before the take, and lets go of them when it is moved out of that
watch; its `session.json` keeps them as `wind_h_from_watch` meanwhile. A
`wind_h` given by hand stays, though it is what the watch gives too
(#4509). A take in Unsorted whose `session.toml` names a watch of the
library leaves that watch (#4344). `note` writes
TEXT as the take's note (its `path` from `show`), the top-level `notes`
of its `session.toml`, the rest of the file kept, as the app's Note…
does (core `take_note::set_take_notes`); with no TEXT, or one of only
spaces, the note is removed. A note changes nothing the take is read
from. `keep-analysis-only` reads the
take's sound once more, keeps its analysis, checks it reads back and opens, and only
then deletes the sound, as Keep Analysis Only does (it takes as long as
reading the take twice; one that changed meanwhile keeps its sound; a take whose `session.toml` lists its sound files
by name, or holds a lift, beat rate, escape teeth or card correction out of
range, is refused and left as it was). `delete-take` and `delete-photo` can't be undone and
need `--yes`.

Every change takes the library's lock, as the app does, so it is refused
while a copy of the app has the library open, saying so: two programs
never write the same watch at once. `add-take` alone works while the app
is open, since it only adds a new folder; the app lists the take when its
window next comes to the front, or at its next start.

`--json` gives schema `timegrapher.watches-change/1`: `action` (the
subcommand), `watch` (`id`, `name`, `folder` after the change; `null`
for a take in Unsorted), `take` (the take's folder after the change; for
`delete-take` the one deleted; else `null`), `photos` (those added or
deleted; `add-photos` adds every file given or, where one can't be
copied, none), `left` (`null`, or what was left behind where the change was
made but part of the original couldn't be deleted, or a take never saved
couldn't be given its session file, or the original of a take moved from
another disk wasn't the same as its copy, or changed while it was copied
(a note or a mask in it edited), and so was kept, or, for `move-take`, that the take
moved but its session file couldn't be given the watch's settings; also on stderr), `settings_changed` (for `move-take`, whether
what the take is read with changed, so a reading of it should be made
again; `null` for the other changes and where the settings couldn't be
written) and `caveats` (empty). A refused change exits 1 with one line on stderr and
changes nothing; a `--bph` or `--lift` out of its range, or a `--field`
not given as LABEL=VALUE, is a usage error, exit 2, before the library is
opened.

## `excerpt`

```sh
timegrapher excerpt RECORDING --out FILE.flac [--from S] [--to S] [--json]
```

Writes a stretch of a recording as one FLAC file, FILE ending in `.flac`
(any other ending is a usage error, exit 2), its samples untouched,
for a program that keeps the sound beside a reading (a shop's records,
say). RECORDING is a sound file or a take folder, whose segments are read
one after another as `session` reads them. `--from` and `--to` are seconds
from the start of the recording, as a session reading's
`measurement.start_s` and `end_s` give them, so the stretch a test read
is `--from` its first reading's `start_s` `--to` its last one's `end_s`.
`--from` defaults to 0 and `--to` to the end; a `--to` past the end stops
at the end. The file is decoded again and checked sample for sample before
it is written (core's `excerpt`), and it is never written over: a FILE
already there exits 1 and is left as it was. A take kept as its analysis
alone has no sound to cut and exits 1. It never opens the microphone.
Where the take lost sound at a break, the file doesn't say so, and its USB
lines give a slightly different clock: take figures from the take, not from
its excerpt (#2994).

`--json` prints `timegrapher.excerpt/1`: `out` (FILE as given), `from_s`
and `to_s` (the stretch cut), `duration_s`, `sample_rate`, `channels`,
`bits_per_sample`, `bytes` (the file's size) and `sha256` (its SHA-256,
lowercase hex). `input.files` lists the sound files read and
`input.settings` the `from_s` and `to_s` asked for (`to_s` null when not
given).

## `stand`

Angles, signs and pose names follow [stand-vocabulary.md](stand-vocabulary.md);
an agent reports a servo's place to a person as an angle from 6 Down with its
full turns, never as a count.

```sh
timegrapher stand list
timegrapher stand read [--id N]... [--all-ids] [--every MS --for S] [--controller C]
timegrapher stand jog --id N DEG [--controller C]
timegrapher stand move POSITION | --tilt DEG --rotation DEG [--id N] [--controller C]
timegrapher stand release [--id N]... [--all-ids] [--controller C]
timegrapher stand set-bus-id N TO [--controller C]
timegrapher stand wiggle [--id N] [--times K] [--controller C]
```

A motorised stand (#3030) is a USB controller board driving two Feetech
STS bus servos: the rotation servo on
the stand base, which turns the watch about its dial axis, and the tilt
servo it carries. `list` names each controller on this computer and opens
no port; every other action opens one, named by `--controller` as its
port (`/dev/ttyACM0`, `COM3`, `sim:1`) or its USB serial number, or the
only one found. Any USB serial device is listed, as only asking it tells
whether servos answer, but the temperature sensor the app has found (#739). So with several found and none named, `read`,
`move`, `release` and `wiggle` without `--id` open the one a stand is kept
for (`stands` in `list`), and exit 1 where a stand is kept for none or
several, or `told_apart` is false; `jog`, `set-bus-id` and `wiggle --id`
exit 1, since another stand's servos can have the same bus IDs (#4810). `OTG_SIM_STAND=N` (1 to 8) lists N simulated controllers
too, each with servos on bus IDs 1 (tilt) and 2 (rotation) at count
2048. A simulated stand lives only as long as the command, so each
command starts from count 2048. With `OTG_SIM_STAND_PACED=1` too, its servos take
as long over a `move` as real ones do; a real stand ignores it.

Nothing moves unless the action says so: `list`, `read`, `release` and
`set-bus-id` move nothing. Every move starts from where the servo reads
and ends with its torque off, so it makes no sound while a take records.
`move` turns only a stand that is set up, as `list` gives it (#3830); any
other moves only by `jog` or `wiggle`. A servo with a direction, zero and
limits in the store moves only inside its limits and never through the gap
between them. One without them jogs along its raw counts, by at most 15° a jog, and never across its encoder's seam (count 4095 to
0). Every move is checked before anything turns: a refused move (one a
limit, the gap or the seam stops, or a servo read in the gap) exits 1
and moves nothing, and the message says what to do from where the servo
reads (from the gap: jog back the other way, toward the limit it names).
A move that starts but doesn't arrive is not a refusal: a servo that
stops more than 1° from where it was sent (2° once limp, both servos
checked again after the last move) or, further off than that, gets less
than 1° nearer to it in a second (#3142), rests outside its limits, or is
stopped part way, exits 1 with both servos' torque off where they stand,
so a `move` can end part way, the tilt at 0 and the rotation short
(#3187).
`read` says where they are then. An interrupted command can leave a
servo holding with its torque on: `release` switches it off.

A set-up servo's encoder seam lies in the gap between its limits, and
no move crosses it, so one reading gives its angle. The rotation's seam
sits at +191.25° (the same point as −168.75°), 11.25° past 12 down,
the nearest poise stop, and its limits run from −163.75° to +186.25°
(plan #3198): inside them the tilt cable never winds a full turn, so no turn
is counted or kept.

- `read`: the servos on the IDs given (`--id`, repeatable; every one
  given must answer, or the read is refused), else each answering on 0 to 20, or 0 to 253 with `--all-ids` (about 25 s on a real
  bus). Its raw count, torque, fault bits, and for a servo in a stand its
  role, its limits (`limits_deg`, low then high) and angle, or how far
  into the gap it reads. Then what the servo reports of itself (#3342),
  in the units of its register table: `speed_deg_per_s` and `load_pct`
  (the duty cycle driving the motor, %) without their direction,
  `voltage_v`, `temperature_c` (inside the servo), `current_ma` (the
  motor's phase current, 6.5 mA steps), `moving`, `firmware` and
  `servo_version` (major.minor), and the servo's own fault thresholds:
  `max_temperature_c`, `voltage_range_v` (low, high) and
  `max_torque_pct`. And its own protection from an overload (#3537,
  registers 19 and 34 to 36, read only): `overload_protection` (whether
  it is on), and at what figures: a load above `overload_torque_pct` for
  `protection_time_s` then holds at `holding_torque_pct`.
  With `--every MS --for S` (1 to 60000 ms; above 0, at most 3600 s) it
  reads again on a fixed schedule from the first read (0, MS, 2 MS, ...
  up to S) and prints each read as it is made: with `--json` one
  `timegrapher.stand/2` document per line (JSON lines), each with
  `elapsed_ms`, the time since the first read began; as text each read
  under `+T s`. Later reads ask only the servos the first one found. A
  read held up past its slot is made at once and shows in `elapsed_ms`.
  It moves nothing and keeps the port open throughout (#3199). A read
  that fails (no reply, a servo gone) ends the log there: the lines
  printed so far stand, and the command exits 1 with the error.
- `jog`: one servo by DEG (negative the other way). Set up: positive is
  clockwise as seen from the front (rotation) or the way that brings the
  clamp toward you (tilt), and a jog stops at a limit; from the gap it
  stops at the first limit it reaches. Not set up: positive is rising
  counts.
- `move`: a stand set up, to a position (`DU`, `DD`, `"12 down"`,
  `"3 down"`, `"6 down"`, `"9 down"`, a poise stop such as `1H30`, or
  Witschi's names) or to `--tilt` and `--rotation` angles in degrees (0 at
  6 Down: dial toward you, 12 at the top). The text names the position in
  words (`move "6 down"` says "To 6 Down"); JSON's `position` stays its code. An angle left out stays
  where that servo reads. An angle outside the servo's limits is
  refused, never turned to the same point by whole turns: `--tilt 400`
  is not 40° (#3473). Both servos are read and every move planned
  before any is made. The rotation turns only with the tilt at 0, as in a
  test's turns: when it must turn, the tilt goes to 0, then the rotation,
  then the tilt to its angle; when it needn't, the tilt alone. A servo
  within 1° of its angle isn't driven. `--id` names a servo of the stand
  when several on one controller are set up.
- `release`: torque off on the IDs given, else every servo answering on
  0 to 20 (0 to 253 with `--all-ids`).
- `set-bus-id`: gives the servo on N the bus ID TO, kept through power
  off. Servos come from the factory on ID 1, so connect them one at a time
  until each has its own. Refused when another servo answers to TO or a
  stand on the controller already has a servo on TO. A stand kept with
  the servo is changed to name TO in the same command
  (`store_updated`).
- `wiggle`: turns one servo 5° and back, K times (1 to 60, default 1) half
  a second apart, so you can see which servo or stand it is, or a
  microphone can hear it. Every way back aims at the count it started on;
  the text says where it rests, since a tilt under a watch can sag a few
  counts once its torque is off. With no `--id`, the rotation servo of the
  one stand kept for the controller. It turns + (clockwise as seen from
  the front, or the clamp toward you) when set up, up its counts when not,
  unless a limit or the seam is that way. A refusal from the gap names the
  limit to jog back toward whose way doesn't pass the seam.

Stands are kept in `stands.json` (schema `timegrapher.stands/1`) in the
settings folder beside `clocks.json`. `set-bus-id` writes it, under the
store's lock, replacing the file whole; the cable winds a store written
before plan #3198 kept are read and dropped. Set Up in the app (#3030)
makes a stand's entries; until then its servos can only be jogged and wiggled. When the file
can't be read (cut short, or written by a newer version), `list`, `read`
and `release` still work, without roles or angles, and add `store_error`
(why); `jog`, `move` and `wiggle` are refused, since they can't tell a
servo's limits, and `set-bus-id` too, since it couldn't check or update a
stand kept with the servo.

`--json` prints `timegrapher.stand/2` (version 2 took out `wind` and
`read`'s `cable_wind`, with turn counting, plan #3198) with `action`
(`list`, `read`, `jog`, `move`, `release`, `set-bus-id` or `wiggle`) and
`input.controller`
(the `--controller` given, else null):

- `list`: `controllers`, each `port`, `serial_number` (null when the
  board reports none: it is then known by where it is plugged in, so a
  stand set up on it is lost when it is plugged into another port),
  `known_by` (`serial`; `usb_port`, its USB port path, on Linux; `port`,
  its port's name, elsewhere; or `simulated`), `product`,
  `usb_vendor_id`, `usb_product_id`, `told_apart` (false, on Linux, when a
  stand kept for it is kept by a port's name, as before #3220, while another
  stand in the store is on a board with no serial number, or another such
  board is plugged in: that name may be the other board's, so check which stand it
  is before using it) and `stands` (each `rotation_bus_id`,
  `tilt_bus_id`, `set_up`: matched in Set Up, with each servo's limits kept and
  its encoder's seam outside them, as the app counts it); and
  `store`, the store's path (null with no settings folder); `store_error`
  only when the store can't be read.
- `read`: `controller` (the port opened) and `servos`, each `bus_id`,
  `raw` (0 to 4095), `torque_on`, `faults` (any of `voltage`, `encoder`,
  `temperature`, `current`, `overload`), `role` (`rotation`, `tilt`, or
  null in no stand), `set_up` (its stand is, as `list` gives it),
  `angle_deg` (null with no zero and limits kept for it, or in the gap) and
  `outside` (`past_high_deg`, `short_of_low_deg`; null
  unless it has limits and is in the gap; high is the clockwise or
  clamp-toward-you limit, low the anticlockwise or clamp-away-from-you
  one, as the text names them), `limits_deg` (low, high; null when
  none are kept), and the servo's own report as the `read` command above gives
  it: `speed_deg_per_s`, `load_pct`, `voltage_v`, `temperature_c`,
  `current_ma`, `moving`, `firmware`, `servo_version`,
  `max_temperature_c`, `voltage_range_v`, `max_torque_pct` (#3342),
  `overload_protection`, `overload_torque_pct`, `protection_time_s`,
  `holding_torque_pct` (#3537);
  `store_error` only when the store can't be read.
- `jog`, `move` and `wiggle`: `controller`, `position` (the position's
  code for a `move` to one, else null), `wiggles` (0 but for a wiggle)
  and `moves` in the order made (a jog's one; a move's tilt, rotation
  and tilt when the rotation turns, else its tilt; a wiggle's last there
  and back), each
  `bus_id`, `role`, `from_raw`, `goal_raw`, `to_raw` (read once it
  stopped and, its torque off, rests), `angle_deg` (null when not set up) and `moved` (false when it
  was already there and nothing was sent).
- `release`: `controller` and `released`, the bus IDs switched off.
- `set-bus-id`: `controller`, `from`, `to` and `store_updated`.

## Building without sound input

Sound input uses `cpal` behind the default `live` feature (on Linux it needs
the ALSA development package, `libasound2-dev`). `cargo build
--no-default-features` builds without it, and without `update`; `doctor
--file` still works.

## Later

- `schema KIND`: print a JSON Schema for each document.
- An MCP server, if live streaming to an agent or use from chat-only apps
  turns out to need it; it would wrap the same core.

## Explicit scalar input domains

Before command execution, explicit analysis/acquisition arguments are checked for
mathematical and representation constraints, and the lift angle for its one
range (core `input_domain::LIFT_RANGE_DEG`, which the app's lift fields use too):

- `--bph`: a whole number from 12000 to 72000 (core `input_domain::BPH_RANGE`,
  the slowest and fastest standard rates; a decimal is refused, never rounded),
  for `analyze`, `shape`, `profile`, `long`, `series`, `doctor`, `record`,
  `session`, `synth` and `report`, as are a session file's `bph`, MCP's `bph`
  and `watches edit --bph`. A rate kept outside it, a library watch's
  `watch.toml` rate or a calibre row's (the table's `IWC 9520` at 8000 bph, or a
  custom calibre), is set aside: the reading hears the beat rate (Auto), as with no rate
  set, and says why: `analyze`'s `Set rate` line, or a `note:` line on stderr
  with `--json`; `session`'s `calibre_notes`; a `note:` line on stderr from
  `record` and `session --init`, which writes the note in the session file as a comment in place of the `bph` line. MCP
  passes stderr's notes on.
- `--lift`: from 10 to 90 degrees, for `analyze`, `shape`, `profile`, `long`,
  `series`, `record`, `session` and `report`, as are a session file's `lift`
  and MCP's `lift_deg`.
- `--escape-teeth`: a positive `u32`, for `analyze`, `long` and `series`.
- `--card-ppm` (`analyze`, `long`) and the positional ppm in `clock set`:
  finite, with `1 − ppm × 10⁻⁶ > 0`, so the clock scale advances time and
  the correction denominator is positive. Zero and admissible negative ppm
  remain valid; this does not establish calibration accuracy.
- `--trend-average` (`analyze`): one of the app's averaging times, 2, 4,
  8, 10, 12, 20, 30 or 60 seconds (core `live::AVERAGES`), as is MCP's
  `average_s`. As in the app, under 10 s the amplitude and unlock beat
  error columns are read over the last 10 s, and the rate and drop beat
  error over the average chosen (#1951). A row whose amplitude or unlock
  was found in fewer than 60% of its 2 s windows reads that figure over the
  last minute, and gives none from fewer than 3 windows (#3977).
  The columns of `--beats`, `--windows` and `--trend`, `quality` and
  `heard` among them, are in the watchmaker skill's
  [CLI reference](../../skills/watchmaker/references/cli-reference.md#analyze).

CLI validation happens during argument parsing, before audio/device access,
output creation or storing a correction. MCP validates exposed measurement BPH
and lift arguments before invoking the CLI; its schema declares the same domains.
Defaults, explicit 52° lift and zero correction keep their existing meanings.
Passing these domain checks does not guarantee every subsequent numerical
operation is representable for extreme inputs or that a watch uses those settings.

This is an explicit-argument contract. Separately, consumed session manifests
validate `bph`, `lift`/`lift_angle`, `escape_teeth` and `card_ppm_fast` against the same
four domains. CLI session/record reject invalid stored values before audio or
append/report writes, even if flags would override them. Desktop opening validates
an applicable manifest before replay/analysis, retains unrelated valid-TOML/no-manifest
behavior, and rejects corrupt manifest syntax rather than silently defaulting.
See [sessions.md](sessions.md) for applicability and compatibility details.
Custom calibre catalogues, clock stores, other manifest numbers and internal
programmatic configurations remain outside these checks. Filter parameters and other
numeric arguments are not covered by these checks. Acquisition duration checks
remain as documented separately.

`report --bph/--lift` also use these domains: the report forwards these settings
to its analysis subprocesses, rather than storing them only as historical metadata.
The checks apply consistently even with `--no-audio` or without a recording.
MCP `make_report_bundle` applies the same BPH/lift rules before child spawn.


### Beat-error aggregate provenance

Source-aware position averages, session state means/spreads, isochronism differences,
and Steadiness beat-error statistics select one source before calculating: unlock
when present, otherwise drop. Each carries `beat_error_source`,
`beat_error_sources: {unlock, drop}`, and factual `caveats`. A
`beat_error_source_readings` caveat records `source`, `used`, and `readings` when
observations of the other source were excluded, and `counted`: `readings`, or
`windows` when the counts are of the amplitude's 2 s windows, as in the
steadiness figures. Reports written before `counted` read as `readings`. Drop-only statistics carry
`beat_error_from_drop`. In `series` it carries the same `why` as a reading's, from the
windows each figure is read from; `wind_down` gives each end's, so it can hold the
caveat twice where the two ends' reasons differ. In `session` the averages over
readings and positions, and `isochronism`, give their readings' reasons, each once, in the same
way. Minimum counts apply after selection; a difference with
only one selected endpoint is null.

Counts describe the immediate inputs to that statistic: repeated readings for a
position, position means for a session state, and endpoints for an isochronism or
wind-down difference. Steadiness series and wind-down stretches count eligible
fine-window readings before binning; excluded sources leave holes in the grid.
Series-level provenance applies to its spread, trend, cycles and other tests.

Saved FullWind rows now persist `beat_error_source`; absent fields deserialize
as null. Their individual values remain visible without an invented source.
The app uses source-aware aggregates; unknown-source rows are excluded from
pooled beat-error means and spreads, while rate and amplitude stay available.
A `beat_error_unknown_source` caveat carries the number of excluded `readings`,
including when no beat-error aggregate can be given. Source counts continue to
count only known unlock/drop inputs. The temporary `Figures`/`indices` adapter
has been removed.
Raw explicitly named unlock/drop fields retain their meaning. A direct
`Measurement` falling back to the beat-time fit still has no beat-error ±;
no uncertainty from drop windows is attached to that different estimator.
