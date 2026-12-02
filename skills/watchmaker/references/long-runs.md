# Long runs: reading `timegrapher long`

A few minutes on a timegrapher tells you how the watch is doing now. An
hour or a day tells you how it behaves: how the rate and amplitude change
as the mainspring runs down, and whether anything repeats with the turn
of a wheel. A damaged tooth, a worn pinion, an eccentric wheel or a hand
that catches all repeat once per turn of their wheel, and that's how they
give themselves away.

## Recording a long run

- One position, usually dial up (the easiest to keep still), or the
  position where the problem showed.
- Fully wound at the start, unless you're deliberately looking at the end
  of the reserve.
- Don't touch it. A knock, a door slamming, someone picking up the stand:
  each upsets the run.
- **Keep a clock log** if you care about the absolute rate (see below).
- Length: at least 30 minutes for the fourth wheel (once a minute), and an
  hour or two is better; at least 6 hours for the centre wheel; a day or
  more for the barrel and the whole reserve. A component needs to repeat
  several times to be told from the watch's ordinary wandering: five turns
  of the fourth wheel in a 5-minute take is too few.

Recording commands are in
[setup-and-microphone.md](setup-and-microphone.md#recording).

## Running it

```sh
timegrapher long run.flac --clock run-clock.csv --lift 52
timegrapher long seg01.flac seg02.flac seg03.flac      # one capture in segments, in order
timegrapher long capture-folder/                       # every WAV/FLAC in it, by name
timegrapher long run.flac --wheel "third wheel=450"    # name another wheel you know the period of
timegrapher long run.flac --json                       # the summary as JSON
```

Results go to a folder next to the recording (`run_long/`, or `--out DIR`):
`report.html` (open it in a browser: rate and amplitude over the run, the
period searches, and for each component its average cycle and a raster
with one row per cycle), `summary.json`, and CSVs of every beat,
amplitude, slices and the folded cycles. Details in
[cli-reference.md](cli-reference.md#long).

## Reading the summary

```
Recording    30:00 at 48000 Hz, 28800 bph, 14399 beats (100.0% clean)
Clock        not calibrated: rates are read on the sound card's clock, whose error is not measured here (--clock, or a card error stored with `timegrapher clock`, corrects it)
Rate         +4.0 s/d over the run (the time gained over the time heard); 10 s slices from -19 to +8 s/d (5th-95th pct)
Beat error   0.40 ms (from the unlock; 0.40 ms from the drop)
Amplitude    269° median; slices from 255° to 270° (lift angle 52°, the default)
Periodic changes in rate (the rate itself, not 10 s readings):
  Shortest cycle searched: 3 s
      59.99 s ±2.00   rate swing 37.02 s/d peak to peak   explains    –  false alarm under 0.0003, beyond the simulated range  matches the fourth wheel (0.0% off; a match is within the search's resolution, ±2.00 s)
      12.07 s ±0.08   timing swing 0.010 ms peak to peak  explains    –  false alarm 3e-3
  A rate cycle is found in the beat timing, which wanders as a walk, so a share of its variation says nothing about the cycle and none is given (–).
  A rate cycle shorter than 30 s is sized as a timing swing in ms: a 10 s rate reading is too coarse to follow it.
Periodic changes in amplitude:
  Shortest cycle searched: 16 s
      60.03 s ±2.00   11.5° peak to peak                  explains 100%  false alarm under 0.0003, beyond the simulated range  matches the fourth wheel (0.0% off; a match is within the search's resolution, ±2.00 s)
Report       syn_long/report.html
```

`Recording` gives the take's length: its sound, frames ÷ sample rate on
the sound card's clock, the figure the app's Listen card and Watches row
give (#2351). `series` gives the same.

(That one is synthetic: a watch made to lose 30 s/d and 15° for 8 s of
every minute, `timegrapher synth syn.wav --duration 1800 --rate 8 --snr
24 --fault-period 60`, read with `timegrapher long syn.wav --wheel
"fourth wheel=60"`, since with no calibre no wheel is named. The 60 s amplitude swing reads low,
11.5° against the 15° put in, because the amplitude's average cycle is
kept to two harmonics, which round off a short dip; the repository's
`docs/reference/long-runs.md` explains why.)

- **Clean percentage.** Beats matched well. Under about 95% (the
  project's rule of thumb), something
  disturbed the recording or the watch's sound changed; treat the rest
  with care.
- **Clock.** Whether the sound card's error was corrected, and by how
  much. With no clock log, no card error given or stored, and no USB
  lines in the recording, nothing is corrected and the rates are on the
  card's clock.
- **Beat error.** Measured from the unlock (the figure to quote), with
  the drop's in brackets. Where the drop fit's sign turns over across a
  break, it and the slices' beat errors are sizes, given as positive.
- **Sides** (only on a paused take). Present when Tick and Tock were
  named by the beat count across a break, not told apart by their
  sound (the `sides_by_count` caveat).
- **Conditions** (only when it applies). "beat error given as a size:
  its sign differs either side of a cut" (the `beat_error_as_size`
  caveat).
- **Rate.** The average over the run (the time the watch gained over the
  time it was heard), and how far the rate wandered from
  slice to slice. A wide 5th–95th range is the "wandering trace".
- **Amplitude.** Median and range over the run. On a full-reserve run,
  the fall from start to end is the isochronism story (see
  [reading-the-numbers.md](reading-the-numbers.md#isochronism-full-wind-against-24-hours)).
- **Periodic changes.** Each line is a component found:
  - **period ± resolution**: how long one cycle is, and how finely this
    run can tell periods apart (a longer run resolves better);
  - **swing**: peak to peak size of the average cycle, named by its
    quantity: a rate cycle under 30 s as a "timing swing" in ms (too
    fast for a 10 s rate reading to follow), a longer one as a "rate
    swing" in s/d, an amplitude cycle in degrees.
    It reads high on a sharp step (the cycle is smoothed to a few
    harmonics, which overshoot). Quote this as "the swing a
    timegrapher shows". `series`' two-state finder gives a smaller
    figure for the same watch, the step between its two fitted levels:
    quote that only as "the step between its two states", never as the
    swing;
  - **explains** (amplitude lines only): how much of the wandering
    (after slow drift is removed) this cycle accounts for. As a rule of
    thumb, 5% is a ripple and 40% or more dominates. A rate line shows
    "–": the beat timing wanders as a walk, so a share of it says
    nothing about the cycle; size a rate line by its swing;
  - **false alarm**: the chance noise alone would have produced a
    component this strong anywhere in the search. Only components under 1%
    are listed (the program's cut-off). As a rule of thumb, 1e-5 is
    convincing and 1e-50 beyond doubt;
  - **wheel**: which wheel turns at that period, or the nearest one and
    how far off (only within 10% of its turn). A match is within the
    search's resolution or 1% of the wheel's turn, whichever is wider;
    the line says which. A 57 s cycle in a two-hour run (resolution ±0.5 s) is
    *not* the fourth wheel.

The **average cycle** in the report shows the *shape*: a sharp notch once
per turn (one tooth, one leaf, something catching at one point) or a
smooth wave (eccentric wheel, bent arbor, worn hole). The **raster** shows
whether every turn does the same thing (a fault on the wheel) or it comes
and goes.

### Which wheels are listed

The calibre's wheels, with `--calibre` (a calibre whose table entry
gives no escape wheel gets both common ones, 15 and 20 teeth). With no
calibre, no wheel is named but the escape wheel `--escape-teeth` gives
(2 × teeth beats), if any: which wheel turns once a minute or once an
hour is the calibre's to say, so the JSON lists 1 min and 1 h only as
`input.settings.reference_lines`, periods to mark, not wheels. Add a
wheel whose period you know with `--wheel`, such as the third wheel or
the barrel, which vary by calibre. Barrel periods (hours) are weakened by the trend removal in runs of
a day or less; they need a run of days.

## Calibrating the sound card

A sound card's crystal is typically 10–50 ppm off, which is 1–4 s/d,
and drifts with temperature. For the shape of things (amplitude, periodic
components, rate wander) it doesn't matter. For an absolute rate good to
better than a few s/d, it does.

`--clock` takes a log written during the recording: a timestamp from the
NTP-synchronised system clock against how much audio had been captured,
one line every minute or so. The program fits one against the other and
corrects every beat. The `Clock` line then says how far off the sound card
was. Format details are in the project's `docs/reference/long-runs.md`; a simple
logger is in [setup-and-microphone.md](setup-and-microphone.md#recording).

## Worked example: a Rolex 3235 over two hours

This is a real run from this project, and a good example of how to reason,
not a solved case.

**The watch.** Rolex calibre 3235 (Yacht-Master), 28,800 bph, dial up, 2
hours, C-Media USB stand fixed to no clipping, clock log kept.

**What `long` found.**

- Amplitude dropped by about **8° once every 60.0 s**, matching the
  **fourth wheel** (the seconds wheel). False-alarm chance about 1e-65:
  certainly real.
- The dip came while the **seconds hand was at about 42–50 s** on the
  dial.
- The rate **wandered between about +1 and +52 s/d** over tens of
  seconds. The mean, after correcting the sound card (running about 19
  ppm slow, −19 ppm, which reads about 1.7 s/d fast), was **+16.6 s/d**.

**Reasoning.**

1. Is it the measurement? The signal was checked clean, the run was
   undisturbed, and a 60.0 s period with a false-alarm chance that small
   isn't room noise. Nothing in a room repeats exactly once a minute
   (unless a clock is ticking near the microphone; ask).
2. Is it a fault or normal meshing? Witschi says meshing alone can vary
   amplitude by up to 30° across the train and that's normal. An 8° dip
   once a minute is within that, on its own. What makes it interesting is
   that it is **lined up with one part of the seconds hand's turn**, and
   the rate wander is large for a calibre held to −2/+2 s/d.
3. What turns once a minute? The fourth wheel, and with it the seconds
   hand. So the candidates are:
   - a damaged or dirty **tooth on the fourth wheel**, or a leaf of the
     escape pinion it drives, or of the fourth pinion;
   - the **seconds hand rubbing** on something during that part of its
     turn: the dial, the crystal, or the hour or minute hand.
4. What would tell them apart?
   - Run again with the hands set to a different time. If the dip moves
     to a different point in the minute, the seconds hand is catching the
     hour or minute hand. If it stays at 42–50 s, it's the dial, the
     crystal or the wheel.
   - Look closely with a loupe at the seconds hand around 42–50 s for
     contact with the dial or a sign of a bent hand.
   - A watchmaker can take the hands off and run it again: a dip that
     vanishes was the hand; one that stays is in the train.
   - The average cycle's shape: a sharp notch fits one tooth or a rub at
     one point; a broad dip fits a bent or eccentric wheel.
5. Verdict for the owner: the watch runs, the amplitude is moderate for a
   3235, the mean rate dial up is well beyond what a −2/+2 s/d watch
   normally shows (one position isn't the specification, but +16.6 is a
   long way off), and there's a
   repeatable once-a-minute disturbance. That's **service soon** (it's
   under warranty if recent, so back to Rolex), with a note of exactly what
   was measured. Not "stop wearing it".

What not to say: "the fourth wheel has a broken tooth". We don't know
that. We know something turning once a minute takes 8° off the amplitude
for a few seconds of each turn.

## Limits

- So far validated on synthetic recordings; the 3235 runs are the first
  real ones.
- One tick template from the start of the run is used throughout; a
  watch whose sound changes a lot late in the reserve may lose beats late
  on (the clean percentage shows it).
- Periods longer than about 15 minutes are weakened by the 30-minute
  trend removal; the barrel needs a separate slow look over days.
