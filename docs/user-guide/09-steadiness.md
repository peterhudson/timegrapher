# 9. Steadiness: What It Is For, the Toolbar and Info

The readings cards give one number for each reading. The Charts show it
over time. **Steadiness** asks how it behaves over time: whether the rate,
the amplitude or the beat error holds one level, steps to another, drifts,
wanders, or repeats on a cycle. It runs a set of statistical tests on the
readings and shows what each one found.

It states what it finds, with the figures behind it. It doesn't say
whether that is good or bad for a watch: that is yours to judge.

## The Views

Steadiness has nine views. Each is a pane of its own, so two can sit side
by side. Their icons sit together under **Analysis** in the icon bar, and
in **View > Analysis**. They start hidden, as tabs beside the Tick Tock
Profile.

| View | Shows | Chapter |
| --- | --- | --- |
| **Readings Over Time** | Every reading in time order, with the stretches of constant level. | 10 |
| **Periods** | How strongly the readings repeat at each period. | 11 |
| **Cycle** | The readings folded at the cycle found, one cycle laid over the next. | 12 |
| **Autocorrelation** | How much each reading resembles the one a lag later. | 13 |
| **Allan Deviation** | How the scatter of an average changes as it gets longer. | 14 |
| **CUSUM** (cumulative sum) | The running sum of each reading's distance from the mean: steps in level. | 15 |
| **FFT** (Fast Fourier Transform) | The size of each period in the readings, like the FFT view on a Witschi timegrapher. | 16 |
| **STFT Map** (Short-Time Fourier Transform) | Each period's size over the take, read over 20 min windows. | 17 |
| **Wavelet Map** | Each period over the take, sharply placed in time, from short wave-shaped pulses (wavelets) matched to each period. | 18 |

## The Toolbar and Info

![Readings Over Time with the rate and the amplitude and the Info panel open, over the first 12 hours of a run-down, marks 1 to 7](images/steady-info.png)

| Mark | Control or part | What it does | Why you'd use it |
| --- | --- | --- | --- |
| 1 | **Rate**, **Amplitude**, **Beat Error** (the hare, the swing and the seesaw) | Show or hide each series in this pane. Rate alone at first; at least one stays on. | To compare the three, or give one the room. Each pane keeps its own choice, except the STFT and Wavelet Maps, which share one and show one series at a time. |
| 2 | **Export…** | Saves the pane as a picture, PNG or SVG. | |
| 3 | **Info** | Opens the Info panel down the right of this pane, or over its plots from the top right when the pane is under 600 pt wide. It opens and closes only when clicked; each pane keeps its own, between runs too. | To read what the tests found, in words and figures. |
| 4 | A series' sentence | What was detected in that series, in one or two sentences: a cycle, two levels, a level change, a trend, correlation between readings, or none of these. After a rate cycle of the amplitude's period, one more says that some or all of it may not be the rate: a swing of amplitude moves the beats. | The headline: start here. |
| 5 | The statistics | What was tested ("Tested on 4316 10 s readings"), the median, the standard deviation, the scatter from one reading to the next, the lag-1 correlation, the Ljung–Box p-value, the trend whenever one was fitted (and why it isn't named, when it isn't), the period when found, the number of stretches of one level, and any readings left out as more than 6 σ from their 5-minute level. | The figures behind the sentence. |
| 6 | The key | What a dot is, and how many are drawn. | To know what is plotted: 10 s readings for the rate, 2 s windows for the amplitude and beat error. |
| 7 | A stretch | A level the change finder found (chapter 15). | To see where the level changed. |

**In the picture** are the first 12 hours of the Dandong 3235 run-down
from chapter 8, the rate and the amplitude shown. The Info panel puts
into words what the plots show: "Rate repeats every 4 min, 8.21 s/d peak
to peak", the cycle chapter 12 folds, and "The rate's level also moves
over the take, between −68.0 s/d and −45.9 s/d." The change of level came
47 minutes after winding, and the amplitude stepped down at the same
moment, from about 254° to 246°. Both then dip together near 9 hours.
The statistics under each sentence say how far to trust it: the rate
readings follow each other (lag-1 r 0.42), so a plain ± over them would
be too small (M7), and the amplitude's 4-minute cycle is named with the
caution that it may be noise.

Some views add their own switches to the toolbar: **dB Scale** (Periods
and the two maps), **Timing** (FFT) and **Wheel Periods** (Periods, FFT
and the two maps). Their chapters cover them.

The words in the Info panel can be selected and copied.

**The plots don't pan or zoom.** Each fits its whole take. To look closer
at a stretch, use the Charts or the Paper Strip.

**The last line of the Info panel** says what the answer on show was
tested over, such as "Tested over 30:00 of beats". On a take with a change
of position it names the position too: "Tested over 30:00 of Dial Up
beats". Until there is an answer, a line under the toolbar says what the
tests wait for.

## What the Tests Read

- **The whole take, in the position on show.** Steadiness reads the
  position the watch is in now. When the take has several stretches in
  that position, they are joined end to end, and each join is a cut
  (M6). Changing the position on the Position card changes what is tested,
  so the wait can start again. A Power Reserve run cycled through
  positions on a motorised stand is tested whole, every position together.
- **Settled, unmasked and heard.** Settling time and masked stretches are
  left out, as for the readings, and so is any stretch where no reading
  hears a watch (silence, or the stand's noise): each is a cut.
- **5 minutes at least.** The tests need 5 minutes of beats heard, and
  "Tested over" counts only those. While listening, they run again each
  time another minute of beats has been heard; an opened take is read
  once, in the background. While listening, the last answer stays on show
  until the next is in. A new mask, lift angle or beat rate clears it, and
  the tests run again.
- **The same reading length for all three.** The rate is read in 10 s
  readings. The amplitude and the beat error are measured in 2 s windows;
  the windows inside each rate reading make one reading, their median.
  Cycles in the amplitude and the beat error are looked for in the 2 s
  windows, so the Cycle and Autocorrelation views can show one as short
  as 6 s; the period search starts at 16 s (chapter 11).
- **No reading over part of its span.** A reading short of a window, or
  touching a cut or a mask, is left out, not averaged over what is left.
- **The beat error is the one from the unlock** where the unlock is
  found, otherwise from the drop. Where its sign turns over across a cut,
  its readings are drawn as sizes.

## What Info's Sentences Mean

Info gives one headline for each series. Where more than one thing passes
its test, the first of these leads: two levels, a cycle, a level change or
a slide, correlation, nothing. Others that passed can follow it.

| The app says | What it means |
| --- | --- |
| "Rate: 360 10 s readings, median +4.2 s/d, ±1.1 s/d from one reading to the next; no cycle, level change, trend or correlation between readings detected." | Nothing named: a steady series. The ± is how far one reading strays from the next, not how sure the median is. |
| "Rate repeats every 4 min, 8.21 s/d peak to peak." | A cycle, with its size highest to lowest. A wheel in brackets, "(the fourth wheel)", turns in that time. Chapter 12 shows the cycle. |
| "…, five turns of a 48 s cycle whose shape changes from turn to turn" | The series repeats every 48 s, but not the same way each time: every fifth turn is alike. |
| "The amplitude swings at the same period, and that moves the beats, so some or all of this may not be the rate." | A swing of amplitude moves the drop, so the beats' timing swings with it even where the watch's rate doesn't. |
| "The beat timing repeats every 5.0 s, the escape wheel's period, …; 10 s readings are too coarse to show it" | A cycle seen only in the timing of the beats. Periods (chapter 11) and the FFT with **Timing** (chapter 16) show it; Cycle can't. |
| "Amplitude switches between two levels, 250° and 270°, about every 8 min" | Two states, in turn (chapter 10). |
| "…; Tick windows fall in two clusters; Tock windows do not", "…; the Tick side changes between the levels; the Tock side does not", "…; the beat error from the unlock jumps between the levels; the one from the drop does not" | Only one side, or only the unlock, changes. So it may be how that sound is read and not the watch: check the marks in the Tick Tock Profile (chapter 7) at both levels. |
| "Amplitude drops to a low level and back on a cycle" | A short dip that returns regularly. |
| "Rate shifts level 1 time: −46.0 s/d, then −68.0 s/d" | A step (chapter 15). With five levels or more it gives the range, the first and the last. |
| "Rate slides from +5.0 s/d to +1.0 s/d (−0.5 s/d per hour)" | A steady drift. |
| "Rate changes slowly along a curve: from …, lowest at 6.0 h (…), to … at the end" | A slow change that turns back. The time is the curve's lowest or highest point; nothing happened at that moment. |
| "Rate shifts level or slides, but its readings move together too much to tell which, so the larger share doesn't decide it: …" | The level changed. The tests can't say whether at once or gradually, and the percentages don't settle it. |
| "A slide explains about as much (41.0% against 43.0%).", "A shift at 47 min explains about as much (…)." | The headline names one of a step and a slide, but the other fits nearly as well. Look at Readings Over Time. |
| "Successive 10 s rate readings are correlated (…); no cycle, level change or trend detected." | The readings wander: each is like the last (chapter 13). |
| "24 10 s rate readings over 300 s: too few to search for structure, which needs at least 30 readings." | Too few whole readings, often because cuts or masks broke them up. The statistics line can still give the median. |

**When Info says a cycle may be noise,** one of three sentences follows,
each ending "this cycle may be noise":

- "On a take this short with its 2 s windows this correlated …": an
  amplitude or beat error cycle on a take under 2 hours whose windows
  follow each other closely. The search names a cycle in noise about 1
  time in 27 there, not 1 in 100. On a take of over 2 hours it is back to
  about 1 in 100.
- "The period search has no simulated noise for … of …": the take is
  outside what the search was checked on, so its 1 in 100 isn't known to
  hold.
- "The beat timing's noise is not the wander plus jitter the period search
  was checked against …": the same, for the rate, because of the kind of
  noise.

**In the statistics line,** a trend or a set of levels that the headline
leaves out says why:

- "not significant: p 0.03, over the 0.01 a trend needs";
- "not significant after Holm's correction (p 0.004 alone)" (below);
- "under the 20% a trend needs": it passes its test but explains too
  little of the scatter;
- "not the headline's finding": something else leads.

## How Sure the Tests Are

Every test that gives a p-value (the period search, the Ljung–Box test,
the trend and the CUSUM) is held to one standard across all three series,
so running many tests on one take doesn't add up to a false alarm.

- A finding is named only when its own test passes, and also passes
  **Holm's correction** at 0.05 across the whole family of tests.
- On a steady watch, the tests aim to name nothing on 95 takes in 100.
  On the project's seeded 2-hour steady takes they name nothing on 192
  in 200. On 30 minute takes with independent readings, they name something
  on up to 20 in 300.
- **Correlated readings** (each reading like the last, M7) raise the
  chance of a finding on short takes. On a 30 minute take whose readings
  follow each other closely (ρ 0.9), the tests named something on up to
  20 takes in 100; on a 2-hour take, on up to 7 in 100.

The thresholds are for detection: how sure a finding must be before it is
named. None of them is a tolerance for a watch.

## When You'd Use It

- **A rate that won't settle:** to tell drift, wander, a step and a cycle
  apart.
- **A periodic fault:** a cycle at a wheel's period points at that wheel
  (chapters 11 and 12).
- **After service or adjustment:** to see whether the readings now hold
  one level.
- **Long takes:** over hours, a slow change in amplitude or rate shows as
  a trend.

## What It Can't Tell You

- **The cause.** A cycle at the escape wheel's period says the readings
  repeat at that period; it doesn't say what is wrong with the wheel.
- **Anything faster than its readings.** 10 s readings can't show a
  change faster than 20 s. The rate's faster cycles come from the beat
  timing instead (chapter 11).
- **Anything in a short take.** 5 minutes is the least the tests run on.
  A cycle needs at least three turns inside the take to be found.

## What the App Says

In a view, in place of its plots:

| The app says | What it means | What to do |
| --- | --- | --- |
| "Needs 5 minutes of beats in one position; 3:10 heard so far." | Only beats heard in the position on show count, not silence, settling or masked time. | Leave the watch in one position. |
| "Needs 5 minutes of beats in one position; none heard so far." | No watch has been heard in the position on show. | Check the position on the Position card, and that the watch is heard. |
| "Needs 5 minutes of beats in one position, longer than a Positions Test stays in each. Record one position for 5 minutes or more to see it." | A Positions Test, or another test that turns the watch, is on show. | Record a Listen take in one position. |
| "Needs 5 minutes of beats, counted after each Settle" | A Power Reserve run cycled through positions: only its measured stretches count. | Wait. |
| "Searching the readings for cycles…", "Testing the rate, amplitude and beat error…", "Drawing the results…" | The tests are running in the background. On a take of many hours they take a while; any answer on show meanwhile is the last one. | Wait. |

Each view adds messages of its own; its chapter gives them.

---

Previous: [Charts and Distributions](08-charts-and-distributions.md) ·
Next: [Readings Over Time](10-readings-over-time.md)
