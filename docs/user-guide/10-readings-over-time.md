# 10. Readings Over Time

![Readings Over Time, the rate over the first 12 hours of a run-down, marks 1 to 5](images/steady-readings.png)

**What it shows:** every reading the tests read, in time order, with the
levels the tests found drawn over them.

**Why you'd use it:** it is the plainest view of what the other views
test. A step, a slide, two levels or a cycle that a test names should be
visible here, and so should the stray readings that a test is right to
look past.

| Mark | Part | What it shows |
| --- | --- | --- |
| 1 | A reading | One dot. For the rate, a 10 s reading; for the amplitude and the beat error, a 2 s window. On a long take, as here, a pale band from the lowest to the highest of a few readings, with a dot at their mean (below). |
| 2 | A stretch's level | A solid line at the mean of a stretch of constant level, from the change finder (chapter 15). Drawn when the tests name a level change, or a slide, which is drawn as its steps. |
| 3 | A change | Where one stretch ends and the next begins. Info (chapter 9) puts this one in words: "The rate's level also moves over the take, between −68.0 s/d and −45.9 s/d." |
| 4 | The key | What a dot is, and how many readings there are: "10 s readings (4317)". |
| 5 | The time axis | Time from the take's start. With positions marked, it is time in the position on show, its stretches joined end to end, and the axis says so ("Time in DU"). A pause in the recording stays in as an empty stretch, as the watch ran on through it. The Paper Strip counts only the sound recorded, so after a pause the same moment has an earlier time there. |

**In the picture** are the first 12 hours of the Dandong 3235 run-down
from chapter 8: 4317 rate readings. For the first 47 minutes after
winding the watch ran at about −46 s/d; then it settled to about
−68 s/d and held that level, with its scatter, for the next 11 hours.
An average over the first hour would read neither. The view shows the
change, where it came, and that nothing else changed level after it: the
dip near 9 hours comes back. A watch read on a timegrapher soon after
winding can read quite differently an hour later, and this is how to
see it.

**Two states.** When the tests find the readings flipping between two
levels, each level is drawn as a dashed line across the plot. The finder
names two levels only when they are well apart (at least two of their own
widths), each held at least a tenth of the time, with at least four
switches, and both seen in each third of the take, so a slow drift isn't
taken for two states.

**A long take** has more readings than the plot can show one by one. It
then draws each stretch of readings as a pale band from its lowest to its
highest, with a dot at its mean. The key still counts the readings, "10 s
readings (12000)", and pointing at a dot says how many it is the mean of,
and their lowest to highest.

**The scale** fits the readings, with a few stray ones left outside it.
The plot doesn't pan or zoom (chapter 9).

## What to Look For

| What you see | What it can mean |
| --- | --- |
| One level, evenly scattered | A steady watch: nothing to name. |
| Two solid levels, one after the other | The level changed once: a knock, a change of wind, a change in the watch. The CUSUM (chapter 15) tests it. |
| A slow slope | A trend: the mainspring running down, or the watch warming. The Info panel gives its rate per hour. |
| Two dashed levels, flipping back and forth | Two states. In the amplitude, the balance swinging at two amplitudes in turn. |
| Readings rising and falling in a regular wave | A cycle. Periods and Cycle (chapters 11 and 12) find and measure it. |
| Readings that wander, without a pattern | Correlation between readings. Autocorrelation (chapter 13) measures it. |

## Good to Know

- **The headline names what the tests found,** not what the eye sees.
  A step that looks clear can go unnamed if the tests can't tell it from
  wander, and the Info panel then gives the figures without a name.
- **The amplitude and beat error dots are 2 s windows,** so they scatter
  more than the rate's 10 s readings. The tests read them as 10 s
  readings, as the rate is, and look for cycles in the 2 s windows
  (chapter 9).

**Good practice:** judge a watch by how steady its rate is, not only by
how close it is to zero. A steady offset can be regulated out; a rate
that wanders can't. Witschi's example watch that runs a constant fast
rate day after day is the one it prefers: "Very high precision, easy to
adjust or compensate" ([Witschi 2025](https://www.witschi.com/wp-content/uploads/firmwares/8Z1UtLGf/20251118_witschi_testing-methods-for-mechanical-watches_en.pdf), p. 7). For a rate over several days, wind
at the same time each day, as the chronometer tests do: "Every day,
including weekends, the instruments are measured and wound"
([COSC, Methods of measurement](https://cosc.swiss/en/certification/methods-measurement)).

---

Previous: [Steadiness](09-steadiness.md) ·
Next: [Periods](11-periods.md)
