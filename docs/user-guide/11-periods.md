# 11. Periods

![Periods, the rate over the first 12 hours of a run-down, marks 1 to 9](images/steady-periods.png)

**What it shows:** how strongly the readings repeat at each period, from
seconds up to many minutes, on a log scale. A tall, narrow line is a
period the readings repeat at. The calibre's wheels' periods are marked
across it.

**Why you'd use it:** anything that turns with a wheel and disturbs the
beat once a turn shows here as a line at that wheel's period. This is where you look for a fault that comes and goes on a
regular beat.

## The Toolbar

| Mark | Control | What it does | Why you'd use it |
| --- | --- | --- | --- |
| 1 | **Rate**, **Amplitude**, **Beat Error** | Show or hide each series. | Rate alone at first. A fault at a wheel can show in one series and not another. |
| 2 | **dB Scale** | Draws the scores in decibels below the tallest, from 0 dB at the top down to −30 dB. Off: linear. | A small line beside a tall one still shows. |
| 3 | **Wheel Periods** | Marks the calibre's wheels' periods. On at first, and one setting for this pane only. | To match a line to a wheel. |
| 4 | **Mesh** | Marks each pinion's mesh ([below](#mesh-lines)). On at first, and one setting for this pane only. | To match a line to one wheel's teeth passing one pinion. |
| | **Export…** | Saves the pane as a picture. | |

## The Plot

| Mark | Part | What it shows |
| --- | --- | --- |
| 5 | The strongest line | The strongest line the search keeps gets a dot and a note: its period and, when it matches one, the wheel whose turn it matches, "5 s, Escape Wheel". |
| 6 | The dashed line | The score a period needs for the search to list it: its 1% false-alarm level over the whole search. |
| 7 | A wheel's period | A grey dotted line, named above the plot (inside its top on a short pane). |
| 8 | Half a wheel's period | A fainter dotted line marked ×2: where a wheel that is off centre shows, twice a turn. Not drawn where another wheel already turns at that period. |
| 9 | A mesh | A faint, loosely dashed line, named under the plot. |

With no calibre picked, or none of its wheels known, one minute and one
hour are marked in grey instead.

**A second mark, "the headline's cycle, 4 min",** shows where the headline
(chapter 9) names another cycle than the strongest line here. The search
scores how surely a period repeats; the headline goes by how much of the
readings' variation the cycle explains when folded. The statistics line
in Info gives both shares. Neither is given where the strongest line is too
fast for the readings to show: under 30 s for the rate, under 6 s for the
amplitude and the beat error. That is common, as the escape wheel's line
often is the strongest.

## Mesh Lines

A pinion's **mesh** is the time one tooth of a wheel takes to engage,
drive and leave the pinion it drives: the wheel's turn ÷ its teeth, the
same as the pinion's turn ÷ its leaves. A line at a mesh's period points
at that wheel and pinion, where the amplitude can step as each tooth
passes.

- **Where they come from.** The calibre's tooth and leaf counts
  (chapter 24, Teeth and Leaves). A calibre with no counts has no mesh
  lines.
- **The pointer** on one says what it is: "Fourth Pinion Mesh: 5.45 s, the
  time one tooth of the third wheel takes to pass through the fourth
  pinion's leaves."
- **Left to a wheel.** A mesh within 3% of a wheel's or a ×2's period is
  left to that line while Wheel Periods is on. With Wheel Periods off,
  each mesh is marked under its own name, and the minute and hour lines
  don't show.
- A mesh faster than the plot's shortest period isn't drawn, such as the
  escape pinion's, which is under a second.

**In the picture** are the first 12 hours of the Dandong 3235 run-down
from chapter 8. The tallest line is at 5 s, the escape wheel's turn (it
turns once in twice its teeth in beats: 20 teeth at 28,800 bph give 5 s,
15 teeth give 3.75 s). It is far above the rest, so it has the dot. The
smaller lines sit on marks too: the fourth wheel's minute and half
minute, 45 s at the third pinion's mesh, and 4 min 17 s at the centre
pinion's, the cycle that Cycle folds (chapter 12). The lines at 22.5 s
and 2 min 15 s are a half and three times the 45 s. A disturbance that
is sharp rather than smooth spreads over the **harmonics** of its
period, a half, a third, a quarter of it.

The plot shows each period's score before any line is taken out. A tall
score is not by itself a named line, nor does it say how big the swing
is: the 5 s line is a swing of only 0.1 ms in the beat timing.

**What a score means:** a score of 3 at a period means noise alone would
reach it at that period 1 time in 1,000, if the noise is as expected. Many
periods are tried, so only peaks above the dashed line are named.

## How It Is Worked Out

- **On the watch's own clock.** Each beat is placed at its number times
  the nominal beat period. A wheel turns once in a fixed number of beats
  (the fourth wheel every 480 beats at 28,800 bph), so on this clock its
  period is exact even when the rate changes.
- **Slow change taken off first,** with a running median over 30 minutes
  (a quadratic for takes under 20 minutes), so the mainspring running down
  isn't read as a long cycle.
- **Each period is scored with its harmonics,** its first 1, 2, 4 or 8,
  whichever scores best. A smooth cycle scores best on one; a short dip
  once a turn scores best on eight.
- **The strongest period is taken out and the search repeats,** so one
  fault isn't listed at several periods.
- **A line is listed** only when it passes the dashed 1% line, isn't too
  small to matter ([M10](m10-finding-cycles.md)), and passes Holm's
  correction across every test (chapter 9).
- **A line matches a wheel** when their periods agree to within 1%, or to
  the take's resolution (the period squared over the take's length),
  whichever is wider.

The rate is searched on the beats' timing, so its lines can be far
faster than the 10 s readings: the escape wheel's line is a swing in
the timing of the beats, given in ms, that no 10 s reading would show.
The amplitude and the beat error are searched on their 2 s windows, from
16 s up.

## What to Look For

| What you see | What it can mean |
| --- | --- |
| No line over the dashed line | Nothing repeats strongly enough to name. |
| A line at a wheel's period | The readings repeat once per turn of that wheel. |
| A line at half a wheel's period | Twice a turn: what an off-centre wheel can give. |
| Lines at a half, a third and a quarter of a wheel's period | A sharp disturbance once per turn of that wheel. |
| A line at a mesh's period | A repeat once per tooth of that wheel passing through that pinion. |
| A line at no wheel's period | A repeat from something else: the room, the stand, or a wheel the calibre table doesn't list. |

## What It Can't Tell You

- **Which part is at fault.** A line at a wheel's period says the readings
  repeat with that wheel's turn; it doesn't say whether the wheel, its
  pinion or something turning with it is the cause.
- **Slow wheels in a short take.** A cycle needs several turns inside the
  take. The 5-minute takes show no line over the dashed line: five turns
  of the fourth wheel are too few to tell a cycle from slower wander.
- **Long periods.** Periods longer than about half the 30-minute running
  median are weakened by it, so a barrel's turn of hours isn't found here.
- **How big the swing is.** The score is how sure the search is, not how
  large the swing. The Cycle view (chapter 12) and the Info panel give
  the size.

## What the App Says

| The app says | What it means | What to do |
| --- | --- | --- |
| "The period search needs a longer session." | Too few unbroken readings of this series to search. | Record for longer, or turn on another series. |

A cycle that "may be noise" is explained in
[chapter 9](09-steadiness.md#what-infos-sentences-mean).

---

Previous: [Readings Over Time](10-readings-over-time.md) ·
Next: [Cycle](12-cycle.md)
