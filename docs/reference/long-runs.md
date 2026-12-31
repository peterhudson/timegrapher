# Long runs

`timegrapher long` analyses a recording of hours or days: rate and
amplitude over the whole run, and any change that repeats, named after
the wheel whose turn it matches.

```sh
timegrapher long run.flac --clock run-clock.csv --lift 52
```

On a synthetic 30-minute recording whose watch loses 30 s/d and 15° of
amplitude for 8 s of every minute
(`timegrapher synth syn.wav --duration 1800 --rate 8 --snr 24 --fault-period 60`):

```
Recording    30:00 at 48000 Hz, 28800 bph, 14399 beats (100.0% clean)
Clock        not calibrated: rates are read on the sound card's clock, whose error is not measured here (--clock, or a card error stored with `timegrapher clock`, corrects it)
Rate         +4.0 s/d over the run (the time gained over the time heard); 10 s slices from -19 to +8 s/d (5th-95th pct)
Beat error   0.40 ms (from the unlock; 0.40 ms from the drop)
Amplitude    269° median; slices from 255° to 270° (lift angle 52°, the default)
Periodic changes in rate (the rate read from the beats, not 10 s readings):
  Shortest cycle searched: 3 s
      60.00 s ±2.00   rate swing 36.98 s/d peak to peak   explains    –  false alarm under 0.0003, beyond the simulated range
    The amplitude swings at the same period, and that moves the beats, so some or all of this may not be the rate.
  A rate cycle is found in the beat timing, which wanders as a walk, so a share of its variation says nothing about the cycle and none is given (–).
Periodic changes in amplitude:
  Shortest cycle searched: 16 s
      60.03 s ±2.00   11.5° peak to peak                  explains 100%  false alarm under 0.0003, beyond the simulated range
Report       syn_long/report.html
```

`Recording` gives the take's length: its sound, frames ÷ sample rate on
the sound card's clock, the figure the app's Listen card and Watches row
give (#2351). `series` gives the same.

The rate swing reads high (37 against 30 s/d) because the average cycle
is kept to its first eight harmonics, which overshoot on a sharp step.
The amplitude is read in 2 s windows, so its search stops at 16 s (eight
readings a cycle), and a cycle's score counts only its harmonics down to
there, in sets of 1, 2, 4 or 8. The 60 s cycle's fourth harmonic, at
15 s, is under that floor, so it scores on two (60 and 30 s), and its
average cycle is kept to two harmonics, so its swing reads low (11.5
against 15°). A rate line gives no share: it is found in the beat
timing, a walk, so a share of its variation is no measure of the line
(the `explained` field in `summary.json` stays). A rate cycle is sized
as a timing swing in ms below 30 s and as a rate swing in s/d above, one
place finer than the figure (0.001 ms, 0.01 s/d, 0.1°). A wheel's match
rule is said as the wider of its two parts, the search's resolution or
1% of the wheel's turn.

The recording is read in 47 s chunks, so memory use does not grow with
its length; a 30-minute file takes about 7 s on one core. Results go to a
folder next to the recording (`--out` to choose):

| File | Contents |
| --- | --- |
| `report.html` | The report: rate and amplitude over the run, the period searches, and for each component found its average cycle and a raster with one row per cycle. Self-contained; open it in a browser. |
| `summary.json` | The figures in the printed summary. |
| `beats.csv` | Every beat read (none from a stretch left out): number, time on the sound card's clock, calibrated time, match quality. Re-analysis needs only this and `amplitude.csv`. |
| `amplitude.csv` | Amplitude of the Tick and the Tock (columns `even_deg` and `odd_deg`), and beat error from the drop and from the unlock, in 2 s windows. |
| `slices.csv` | Rate, beat error (from the drop and from the unlock) and amplitude in slices of about 1/400 of the run. The unlock's beat error is left out (`-`) where the slice's windows disagree in sign, or too few give one. |
| `folds.csv` | The average cycle of each component found. |

A capture split into segments with no gaps is read as one recording by
listing the files in order (`timegrapher long seg01.flac seg02.flac ...`)
or by giving the folder that holds them. A folder uses the same order as the
desktop: existing direct WAV/FLAC files listed in its valid `session.toml` come
first (each physical file once), followed by unlisted files in natural name
order (`part2` before `part10`). Missing, nested and whole-folder `.` manifest
entries do not rank files. Without a readable valid manifest, folder expansion
uses natural order; session-loading validation still applies when running a
session itself. Only regular files with WAV/FLAC extensions, ignoring case,
are selected. Explicit command-line paths retain their order and repetitions;
each folder expands at its argument position. The same expansion is used by
`series`, session folder readings and report excerpts.

A take's folder (one holding a `session.toml`), given alone, is read as a
take, as `session` and the app read it. So is one sound file given alone
whose folder's `session.toml` lists it, read as the entries that name it
are read in the whole take (one that carries on from the file before it
doesn't settle again): its beat rate, lift angle, escape
wheel teeth, calibre and wheels, its `card_ppm_fast`, the clock log its entries
name and every entry's `masked` stretches, with `--bph`, `--lift`,
`--calibre`, `--escape-teeth`, `--clock` and `long`'s `--card-ppm` and `--device` given
first. A take of one recording whose entries name their positions is read
as `session` reads each entry: from the end of its settling (`settle_s`,
default 20 s) to its end, or for `measure_s` when one is set. Its
stretches are joined end to end, 5 s apart, as the app's Steadiness panes
join a position's stretches, and put on the take's clock as they are
joined; `beats.csv` and `amplitude.csv` then give the joined times in both
columns. A take that leaves nothing out this way (one entry with
`settle_s = 0`, as the app keeps a take of one position), whose entries
name no position, or whose entries' stretches overlap (the sound they
share would be read twice), is read whole. One whose entries all have nothing to read,
settling to their ends, gives no figures, and the reason `session` gives.
A take whose entries name several
recordings is read whole as its folder, in the order above; masks in such
a take, or entries naming two clock logs, are refused rather than placed
wrong. In a take of several positions with an hour's file gone from its
middle, the positions after it are left out too, and the output says so
(the `sound_gone` caveat, #4254); so is what follows it in a take of one
position whose times or masks reach past it (#4496). With its first file
gone, nothing can be placed, and the reason is given in place of figures
(#4495). The JSON's `input.settings` gives the session file read as `take`,
the stretches left out, masked by hand, settling, after an hour that is gone or heard no watch in, as
`masked`, and the stretches read, audio seconds, as `stretches` (null when
the take is read whole).

A folder of recordings with no `session.toml`, given alone, is read at
the calibre, escapement, beat rate and lift angle its `session.json`
says it was recorded with, as the app opens it, with the flags given
first.

Only the stretches a watch is heard in are read, as `series` reads them
([series.md](series.md)), with the heard flags from 10 s readings: a hum
before the watch goes on, or a stretch where it is off the stand, gives no
rate and joins no cycle. A take where the watch is heard throughout is
read whole, and so is one where it is heard nowhere, to say why there are
no figures. So too, by `long` and `series` alike, is one that reads whole as
no watch and has no three readings together that hear one: in a long take of
the stand's noise, one can pass by chance (#4248). Noise before the
watch is left out even where a reading of it passes for one: the take is
read from where `session` starts to read the watch (#4523).

Options as for `analyze` (`--bph`, `--lift`, `--notch`, `--highpass`),
plus three that name the periodic components after wheels:

- `--calibre NAME` takes the train from the table of common calibres
  (`crates/timegrapher-core/data/train-wheels.json`): "ETA 2824-2",
  "Rolex 3235", "NH35" and so on. A name not in the catalogue is an error
  that points to `timegrapher calibres --search NAME`, and one several
  calibres share is an error that lists them.
  It also sets the lift angle when `--lift` is not given (52° when the
  table has no lift angle for the calibre); it does not set the beat
  rate, which `--bph` gives or the recording shows.
- `--escape-teeth N` sets the escape wheel's teeth. A calibre whose
  table gives no escape wheel names none without it: many movements have
  15 teeth (30 beats a turn), others 20 (40 beats, the ETA 2824 family
  and Rolex's), and which is not guessed. With no calibre, no wheel is named
  but the escape wheel `--escape-teeth` gives, if any: which wheel turns
  once a minute or once an hour is the calibre's to say. The JSON then
  gives 1 min and 1 h as `input.settings.reference_lines` (`label`,
  `period_s`), periods to mark on a chart, not wheels.
- `--wheel "third wheel=450"` (repeatable) names another wheel whose turn
  period you know.

`series` takes the same three. Both list the wheels they used in the
JSON's `input.settings.named_wheels`, and the reference lines in
`input.settings.reference_lines` (empty when a wheel is named). The
calibre's meshes are in `input.settings.named_meshes` (`name`, the
pinion, as "fourth pinion"; `wheel`, the wheel driving it; `period_s`,
the time one of its teeth takes to pass through the pinion's leaves; and
`about`, that said to three figures, as the app's hover says it), from
core's `Catalog::meshes` (#1472):
marks for a chart, not wheels a cycle is named after, and empty with no
calibre or none of its tooth and leaf counts.

`input.settings.wheel_marks` gives the lines a period chart marks for
them, as the app marks them (#1694): each wheel's turn (`turn` `wheel`),
half of it (`twice`) unless another wheel turns within 3% of that, and
each mesh (`mesh`) where no wheel or ×2 already marks a period within
3%, each with its `name`, `short` name and `hover`, from core's
`steady_views::wheel_marks`. Every period is listed; a chart keeps those
inside its axis. `input.settings.mesh_marks` lists the same for the
meshes alone, none left out for a wheel (`steady_views::mesh_marks`):
what a chart marks with its wheels hidden, when a mesh beside a wheel is
named in its own right (#1764).

## Calibrating the sound card

A sound card's crystal is typically 10–50 ppm off (1–4 s/d) and drifts
with temperature. With `--clock`, beat times are mapped onto true time
using a log, written during the recording, of how much audio had been
captured against the system clock (right only where the computer corrects
that clock's speed: [M3](../user-guide/m3-the-sound-cards-clock.md#what-it-cant-tell-you)).
One entry per line, CSV or whitespace-separated, `#` comments, and an
optional header:

```
time_ns,bytes
1791484354282000000,5760044
1791484414282100000,11520044
```

With a header, the audio column is `audio_s`, `frames`, `samples` or
`bytes` (of audio data), and the time column `unix_s`, `unix`, `time_s`
or `epoch` in seconds, or any name ending `_ns` or `_ms`. Without one,
the time column is the one that looks like a Unix time (seconds,
milliseconds or nanoseconds, told apart by size), and the audio column's
unit is whichever of seconds, frames or bytes makes it advance one second
per second. Only the slope matters, so a constant offset in the audio
count (a WAV header, a pipe buffer) does no harm. An entry every minute is plenty. An entry half a
second or more late, where the ones after it fall back by as much (a
computer that froze and woke with the sound it had kept), is left out.
Entries more than five
robust SDs off the fit (a timestamp taken late) are dropped, unless they
are more than a quarter of the log: its times then fall in groups, and all
are kept, so the standard error is the whole log's. Runs over
four hours are mapped with a local straight-line fit every ten minutes
over two hours, which follows the crystal's drift with temperature.

The correction is applied only when the log measures it well: from 10
entries or more, with a standard error of at most 20 ppm (1.7 s/d), about
the error a crystal typically has and so what leaving the correction out
leaves in. A log every minute for half an hour measures to about 13 ppm. A
log of a minute or two can't: its entries carry tens of ms
of jitter each, so six entries over 42 s put a card's error at 63 ± 276
ppm, and applying that would move the rate by 5.5 s/d on noise. Such a log
still places its breaks, but the rates are corrected by the card's error
given or stored, as without a log (below), or stay on the sound card's
clock when there is none; the fit's `withheld` says what was measured and why (`few_entries`
or `unsure`, or `known_correction` for a log made on Windows too short to
rule the correction out, #4769).

When the recording has USB lines (see
[agent-interface.md](agent-interface.md#clock)), they set the rate
instead of the log, however well the log measured: they time the card
against the computer's USB clock to about 0.1 ppm. The log then only
places its breaks, the report names both, and `withheld` gives what the
log measured with `reason` `usb_lines`. Lines more than 100 ppm off are
used only where the log measures the card within 5 ppm of them.

Without a log, or with one that corrects nothing, `long` uses the card's error stored with `timegrapher
clock` (see [agent-interface.md](agent-interface.md#clock)): the one for
`--device NAME`, else the one for the input the recording's sidecar or
`session.json` names. `--card-ppm N` gives the error directly, ppm fast (negative: slow). A stored
error is one steady number, so it cannot follow drift; the report says
which correction was used, and `summary.json`'s `input.settings.clock_correction`
records it.

## Takes with pauses

A take that was paused, or saved and then continued, has audio that runs
straight on across each break while the clock jumps. `long`, `series` and
`session` find the breaks in the take's `session.json` (`breaks`), plus
any step in `clock.csv` that none of those explains (for older takes,
the steps alone), plus any jump in the beats that none of those
explains (Tick and Tock both stepping more than 4 ms off their expected
times together, as where the watch stumbles), as a break of unknown
length, `gap_s` 0, and read each stretch on its own:
the clock fit takes the gap out before fitting, so a pause no longer reads
as a huge sound-card error; rate and beat error are fitted per stretch and
combined weighted by beats (where the beat error's sign turns over across
a break, as sizes, given as positive, and then the slices' beat errors
and `series`' are sizes too); no 10 s window, slice or 2 s window (`series`' or `long`'s amplitude, #636) reaches into a
break's gap from either side (a slice that would, or that has a 2 s
stretch with no beat in it, is left empty, rate, beat error and
amplitude alike, rather than read from part of its span; one with a
stretch of more than 1 s and no good beat in it reads its rate on each
side apart, and none where neither is 10 s long, #4016), and the gap runs from the last sound before the pause to where
the clock log shows it took up again, so sound inside it belongs to
neither stretch; and the period search and Steadiness run on true time,
so a gap is a missing stretch. The JSON lists the breaks as `breaks`.
Where Tick and Tock were not told apart by their sound across a break,
nor by the beat error's sign (kept the same either side when it is
0.1 ms or more on both sides and its size changes by under half), the
sides after it are named by the beat count across it; the printed
`Sides` line and the JSON's `caveats` (`sides_by_count`, `count`) say so.
Where the beat error is given as a size, a `Conditions` line ("beat error
given as a size: its sign differs either side of a cut") and the caveat
`beat_error_as_size` say so, as for `analyze`.
On a co-axial, a `Conditions` line in the text and in `report.html` says
that the amplitude is an estimate, and the JSON carries the caveat
`coaxial_estimate`; `series` says the same.
`analyze` on a single file does not look for breaks, so read a paused
take with `long`, `series` or `session`.

## How the search works

1. **Watch time.** Each series is placed on the watch's own clock: beat
   number times the nominal beat period. A wheel turns once per fixed
   number of beats (the fourth wheel every 480 at 28,800 bph), so on this
   clock its period is exact and its phase does not wander when the rate
   does.
2. **Series.** Timing offset from a steady rate (every clean beat, in
   bins of one beat for runs up to 12 h, then of the fewest whole beats
   that last 0.5 s up to 80 h and 4 s beyond) and amplitude (2 s
   windows). Whole beats, so a bin holds the same number of beats
   whichever second the reading starts on. Slow drift is removed with a running median of 30 minutes (a
   quadratic for runs under 20 minutes). On the timing the median is taken
   twice: first a local robust line (the median slope over half a window,
   then the median level, joined between reads by a cubic through each
   read's level and slope), then the plain median of what is left. A
   plain median over a sloping series returns its middle sample, so on a
   long run, where the rate sits tens of s/d from the take's mean, it
   removed the cycles with the slope. No level is carried across a
   break: from 20 minutes each piece between breaks is detrended alone.
   Under 20 minutes the pieces share one quadratic and each gets its own
   level, so a jump at a break comes out, and a piece of fewer than 10
   readings is left out. The
   beat error's wheel lines are detrended the same way. The time-frequency
   maps, the kurtograms and the spectra are drawn from the search's own
   series, its slow drift taken off again with the named cycles out
   (step 4).
3. **Score.** The timing's first and last 5% are faded in and out, so that
   a jump the detrend leaves at an end doesn't spread over every period
   (#3901). The power spectrum is divided by the shape of AR(1) noise,
   with ρ read as everywhere else, and under the running median by the
   median's own noise shape (#723, #753). What is left is normalized
   using a local-median noise estimate; above the running median's
   corner (periods shorter than its window) that estimate reads only
   periods shorter than the window too, where the median's shape is
   known (#1030). The score assumes exponential normalized noise power and a
   Gamma reference for sums of independent bins. Each trial period sums
   its first 1, 2, 4 or 8 harmonics, and the best sum is scored against that
   model, with an approximate allowance for searching many frequencies. A sinusoid
   scores best with one harmonic, a short event (a dip for four minutes
   every hour) with eight; twice the true period loses because half its
   harmonics are noise. Only harmonics inside the searched band count: a
   strong line just below the shortest period searched (a 3.75 s escape
   wheel under the 4 s floor of a run over 12 hours, whose timing is
   gridded every half second) would otherwise lift every period it divides,
   7.5, 15 and 30 s. A clean, sharp event in the timing can score best at
   a half or a third of its period, so 2 or 3 times the period is taken
   where that passes too and its fold explains at least three times the
   variation (#3901). And a period in the timing must pass on power of its
   own: scored again without the harmonics that belong to one or two shorter
   cycles, or 60 s and 45 s would be named 180 s. What is left must also be at
   least 1% of its whole score, as strong cycles spill a little onto it. With default settings, a component must pass the
   model-based 1% whole-search threshold and, on the amplitude and beat
   error, explain at least 0.5% of the detrended variation; on the timing,
   whose walk puts most of its power at the longest periods, it must swing
   the rate by at least 0.05 s/d (`MIN_RATE_SWING_S_PER_DAY`), or, for a
   cycle shorter than 30 s, which is sized in ms, swing the timing by at
   least 0.0005 ms (`MIN_TIMING_SWING_MS`), so no line named reads 0.000 ms. A cycle in the timing under a twentieth
   of a stronger one, both in ms and in ms per second of its period, isn't
   listed: it can't be told from what taking the stronger one out leaves. This is not a calibrated 1% false-positive guarantee
   for every noise process, missing-data pattern or repeated search.
4. **Fold and subtract.** The strongest period is refined to where the
   score's own sum is highest, the series is
   folded at it (median per phase bin) to give the average cycle and the
   raster, that cycle is subtracted, and the search repeats, for up to four cycles. Where all four places are
   taken they are the strongest four, not all there are. The slow drift
   is then taken off again with the cycles out of the series, and each
   cycle's shape, size and raster are read from what that leaves: on a
   take of under an hour or so a running median, or a quadratic, holds
   part of a cycle of minutes, and a true 6 s/d swing read 3.6 to 9.0
   (#4395). Wheel periods
   are integer ratios of each other, so without the subtraction one fault
   would appear at several periods.
5. **Name.** A component matches a wheel when their periods agree within
   the run's resolution (period squared over run length) or 1%. Otherwise
   the nearest wheel and how far off it is are given, when the period is
   within 10% of its turn (`longterm::NEAREST_WHEEL_REACH`): a 57 s cycle in a
   two-hour run (resolution scale about 0.5 s) is not the fourth wheel.
   This scale, even when displayed with ±, is not a confidence interval for
   the fitted period; gaps, noise and the number of observed cycles matter.

The [precision and period-search assumptions](../research/measurement-precision.md)
include reproducible model probes and their limits. A score is evidence of
repetition under the search model, not the probability that a particular
wheel is faulty. Slow drift and periodic variation can be real watch
behaviour; separating them for analysis does not make them measurement error.

Rate components are searched on the timing offset and reported as rate:
minus the slope of the average cycle, in s/d. A cycle shorter than 30 s
(three 10 s rate readings) is reported as the timing swing instead, in ms
peak to peak: an escape wheel's tooth pattern moves each beat by a fraction
of a millisecond, which as a slope is hundreds of s/d that no rate reading
would show. The swing in s/d is that of the rate read from the beats,
moment to moment through the cycle. Where the amplitude has a cycle of the
same period, within the search's resolution, `long` says that some or
all of the swing may not be the rate (the JSON as the cycle's `note`): a
change of amplitude moves the drop, and with it the beats. A rate reading
is read from the two halves of its 10 s of beats, so `series`' cycle (folded from the readings)
and the FFT's swing in the readings (`spectra[].reading_swing`) show
less of it: (sin *x*/*x*)² of it, *x* = π·10/(2·*P*), for a
sine of period *P*. The JSON keeps `peak_to_peak` in s/d and adds
`timing_peak_to_peak_ms`, plus `size` and `size_unit` for the figure to
show.

The shortest period searched is eight bins of the series (the fold's
eight phase bins) and no less than 3 s: 3 s for runs up to 12 hours; at
28,800 and 21,600 bph 4 s up to 80 hours and 32 s beyond; and 16 s for
amplitude. Up to 80 hours that reaches a 5 s escape wheel (20 teeth at
28,800 bph, 15 at 21,600), but not a 3.75 s one (15 teeth at 28,800 bph),
which a run over 12 hours does not search.
With fewer bins per turn, a period that is a whole number of bins folds
onto a few fixed phases, and the slow wander the trend leaves behind reads
as a cycle. On a 16 h run gridded every second, five bins a turn, the
21,600 bph escape wheel's 5 s read 10.8 ms that way, where the beats show
0.5 ms.

A wheel faster than the shortest period searched is not just missed: the
grid can fold it into slower cycles that are not there. On a synthetic
13 h take, a 3.75 s timing ripple of 1 ms peak to peak read as a 54 s
cycle of 0.14 ms (the 1 s grid gave 18, 36 and 125 s cycles of about
0.05 ms).

## Limits

- Validated so far on synthetic recordings only
  (`crates/timegrapher-core/tests/long.rs`): no false cycles on a steady
  watch across chunk joins; a once-a-minute fault found at 60 s in rate
  and amplitude; an amplitude change alone not read as a rate change; a
  25 ppm sound-card error corrected. The 5-minute 3235 takes show no
  component above the 1% level: five turns of the fourth wheel are too
  few to tell a cycle from the watch's slower wandering.
- Periods longer than about half the 30-minute trend window are
  weakened, so the barrel (hours per turn) needs a separate slow analysis
  over days.
- One beat template, from the first chunk, is used for the whole run. A
  watch's sound can change greatly over days (a weak mainspring at the
  end of the reserve). A chunk where that template finds only 10 to 95%
  of the beats is read once more with a template of its own, used for
  that chunk alone where it finds more of the same beats. Beats may still
  be lost late in the run; the clean percentage in the summary shows it.
