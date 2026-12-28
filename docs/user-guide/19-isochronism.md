# 19. Isochronism

![Isochronism, the Curve view, over the first 44 hours of a run-down from full wind, marks 1 to 5](images/isochronism.png)

**What it shows:** the rate at each amplitude. As the mainspring lets
down, the balance swings less, and a watch's rate moves with it. The pane
sorts the take's 10 s rate readings by the amplitude of the same reading,
2° at a time, and shows the rate in each step.

**Why you'd use it:** a balance that kept the same rate at every
amplitude would be **isochronous**. None is quite, and how far the rate
moves as the amplitude falls is what decides how the watch keeps time
through a day's wind. Use it on a run-down, or on any take that covers a
wide range of amplitude, to see how much the rate moves per degree. After an adjustment to the
hairspring, the balance or the escapement, compare it with a take from
before.

The picture is the first 44 hours of a Dandong 3235, fully wound and
left dial up until it stopped 59.8 hours later: the part of the run in
which the amplitude fell smoothly, from 251° to 207°. The Walk view
below shows the whole run, and why the Curve stops there.

| Mark | Part | What it does or shows |
| --- | --- | --- |
| 1 | **View** | **Curve** (this view) or **Walk** (below). Kept between runs. |
| 2 | **Export…** | Saves the pane as a picture, PNG or SVG. |
| 3 | The slope | The title line, "Rate · +0.95 ± 0.01 s/d per degree, 207° to 251°": a straight line through every reading. The **i** in the toolbar gives the finding in full and how the slope and its ± are read. |
| 4 | The ends | The facts box: the median rate in the lowest and the highest 2° step. |
| 5 | A dot and its bar | The median rate in one 2° step of amplitude, and a bar over the middle half of its readings. |

**In the picture,** the dots climb from −97.8 s/d at 207° to −57.8 s/d
at 251°, a slope of +0.95 ± 0.01 s/d per degree. This watch
loses about 1 s/d more for each degree of amplitude it loses, so over
these 44 hours of the wind its rate moved by 40 s/d. That is its
isochronism, the figure an adjustment of the hairspring or the
escapement would aim to flatten, and a take from after the adjustment,
read the same way, shows how far it moved. The lowest step breaks the
climb: it sits above the two beside it, the start of what the Walk view
shows next.

## The Walk View

![Isochronism, the Walk view, over the same take, marks 1 to 4](images/isochronism-walk.png)

**Walk** keeps the time the curve leaves out: one dot for each 5 minutes
(once a take has more than 250 such 5 minutes, about 20.8 hours
without gaps, neighbours are joined, 10, 15 … minutes a dot, so there
are at most 250), at its median rate and its median amplitude (on a long take,
the mean of the joined 5 minutes' medians), in time order, joined by a
trail. Each dot is coloured by the hours since the take's start, with a
key. A ring marks the start, a large dot the end with its hour, and a
ring each 12 hours (each 24 hours on a take over 96 hours). The trail
breaks where a stretch was left out or the take broke. The pointer on a
dot gives its time and figures.

| Mark | Part | What it shows |
| --- | --- | --- |
| 1 | The start | A ring at the first 5 minutes, labelled "Start". |
| 2 | The end | A large dot at the last, with its hour: "59 h". |
| 3 | The trail | Dot to dot in time order, shading from each dot's colour to the next's. |
| 4 | The key | The colours from 0 h to the take's end, "59 h since start". |

**In the picture,** the watch starts at 255° and −40 s/d, top right,
and for the first 44 hours walks down and to the left: less amplitude,
a slower rate, the smooth part of the curve, with the 12 h, 24 h and
36 h rings along it. Then the walk turns twice almost straight up: near
207° (at about 44 hours) and near 174° (at about 51 hours) the rate
gains 15 to 30 s/d while the amplitude hardly moves. Those jumps don't
follow the amplitude: something else changed the rate at those
moments. A Curve view over the whole run, which has no time in it,
would fold them in with the isochronism and bend the curve, which is
why the picture above stops at 44 hours. From about 51 hours the rate
holds near −36 s/d down to 140°, then falls, and the walk ends at 86° at
59 hours, its last hours mostly faint. Charts (chapter 8) and the Paper
Strip show what happened at those hours.

Use it to see the path the watch took: a steady walk down in amplitude,
a step after a knock, or a return to where it was. Both views span the
same amplitudes, so a degree stays put when you switch.

## How It Is Worked Out

- **Rate against amplitude, reading by reading.** Each 10 s rate reading
  is paired with the amplitude of its own 2 s windows.
- **Steps of 2°,** each needing at least 10 readings, between the 2nd and
  98th percentile of the amplitudes, so a few stray readings don't add
  steps of their own. At least 3 steps are needed.
- **The slope** is a straight line through every reading, none smoothed
  (a reading over 6σ from its neighbours' median is left out first),
  corrected for the noise in the amplitude readings, with a ± that allows
  for correlated readings. It is withheld when that noise is half or more
  of their variance. M12 gives the method.
- **The walk** takes the median rate of the 10 s readings and the median
  amplitude of the 2 s windows in each 5 minutes; a 5 minutes with under
  10% of either read is left out, never filled, and one under 60% is drawn
  faint ("Thin" in the key). The full dots set the axes, so a faint one
  far off is cut at the edge and counted in the key ("Off the scale"). Where the rate goes on 15 minutes or more past
  the last dot with no amplitude read, as at the end of a run-down, the
  facts box's last row says from when ("No amplitude after"), and the
  **i** says the rate is on the Paper Strip.

## What to Look For

| What you see | What it can mean |
| --- | --- |
| Flat dots | The rate barely moves with the amplitude over this range. |
| The rate rising as the amplitude falls | The watch gains at low amplitude. |
| The rate falling as the amplitude falls | The watch loses at low amplitude. |
| A walk that doubles back | The amplitude rose again: a wind, or a change in the stand or the watch. |

**Good practice:** compare like with like: the same position, at full
wind and again a day later. That is how Witschi defines it:
"Isochronism refers to the difference in rate between 0 hours (fully
wound) and 24 hours" in the same position ([Witschi 2025](https://www.witschi.com/wp-content/uploads/firmwares/8Z1UtLGf/20251118_witschi_testing-methods-for-mechanical-watches_en.pdf), p. 28). A Positions
Test's Full Wind against 24 Hours (chapter 20) gives the figures.

## What It Can't Tell You

- **The cause.** The slope says the rate and the amplitude went together.
  Anything else that changed over the take, the temperature or the
  position, moves with them.
- **Much on a short take.** Over a few degrees, the steps are mostly
  noise. It is made for a run-down of many hours.
- **A mix of positions.** A take in several positions mixes them, and the
  pane says so. A Power Reserve run cycled through positions on a
  motorised stand (chapter 21) is the exception: it draws one curve and
  one walk for each position, each from that position's own readings, in
  a colour and marker of its own named in the key row. Nothing compares
  the positions for you: the curves together on one plot are the
  comparison.
- **The wheel cycle.** A cycle of a few minutes that moves the rate and
  amplitude together is in the Steadiness views (chapters 11 and 12), not
  here.

## What the App Says

| The app says | What it means | What to do |
| --- | --- | --- |
| "Needs 5 minutes of beats in one position; 3:10 heard so far." | As in every Steadiness view ([chapter 9](09-steadiness.md#what-the-app-says)). | Leave the watch in one position. |
| "No isochronism curve yet: no reading has both a rate and an amplitude." | The amplitude was not read, so there is nothing to put the rate against. | Look at the Amplitude card: it says why. |
| "No isochronism curve yet: too few readings. The curve needs at least 3 steps of 2° of amplitude with 10 readings in each; this take's 40 readings fill 1 of them. A longer take gives more." | The take is too short. | Record for longer. |
| "No isochronism curve yet: the amplitude has not moved enough. It stayed between 268° and 272°. …" | A watch on a steady wind swings the same for a long time. Nothing is wrong. | Let it run down for some hours, or open a Power Reserve take. |
| "no slope read", in the title line | The readings' own noise is half or more of the amplitude's variance, so a slope would mean little. The dots still stand. | A take over a wider range of amplitude, or a clearer sound. |
| "No walk yet: it needs the rate and amplitude over a longer stretch of the take." | Fewer than 3 dots of 5 minutes. | Record for longer. |
| "Thin: under 60% read", "Off the scale: 1" | In the key: faint dots read from too little, and faint dots outside the plot. | Trust the full dots. |
| "No amplitude read after 63 h. The rate to 65 h is on the Paper Strip." | The unlock was too faint to time near the end of the run, while the beats still gave a rate. | Read the end of the run on the strip. |

---

Previous: [Wavelet Map](18-wavelet-map.md) ·
Next: [Positions Test](20-positions-test.md)
