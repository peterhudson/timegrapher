# Diagnosis: from what you see to what's wrong

A timegrapher can't see inside the watch; it hears it. So the job is
reasoning from patterns to likely areas, and saying how sure you are. Many
causes look alike, and Witschi's own warning applies: similar patterns can
have different mechanical causes. Name the likely area, what would
confirm it, and what a watchmaker would do. Don't name a broken part as
fact.

## How to think about it

Work outwards from the measurement:

1. **The measurement.** Clipping, auto gain, wrong lift angle, wrong beat
   rate, a loose clamp, noise, not settled. Rule these out first, every
   time. See [setup-and-microphone.md](setup-and-microphone.md).
2. **The oscillator** (balance and hairspring): sets the rate. Faults
   show mainly as rate: large gains, positional rate differences, rate
   jumps.
3. **The escapement** (pallet fork and escape wheel): delivers the
   impulse. Faults show as lost amplitude, asymmetry between tick and
   tock, odd tick shapes, scatter.
4. **The power** (mainspring, barrel, gear train): supplies the energy.
   Faults show as amplitude: low overall, falling over the reserve, or
   changing periodically with a wheel's turn.

Then use the positions to split one cause from another.

## What the positions tell you

| Comparison | What differs mechanically | A big difference points at |
| --- | --- | --- |
| Dial up vs dial down | Which balance pivot carries the weight on its end stone | One pivot or end stone (dirty, dry, damaged), end shake, a hairspring out of flat touching in one position, the balance touching something in one position |
| Horizontal vs vertical (amplitude) | Pivots run on tips (horizontal) or on their sides in the hole jewels (vertical) | Witschi's training course puts vertical at 250–270° against 250–330° horizontal; more than 50° below horizontal is the project's rule of thumb for mentioning it. Much more: worn, bent or dirty pivots, dirty hole jewels, thick oil |
| Horizontal vs vertical (rate) | Regulator pin clearance, amplitude | Regulator pins too open or closed (index watches), or simply low vertical amplitude |
| Vertical vs vertical (rate) | Gravity pulls the balance's heavy side round | Poise error, hairspring off centre |
| Opposite verticals (crown up vs crown down; crown left vs right) | The same axis, heavy side up vs down | Poise along that axis: opposite rate errors in opposite positions |

**Friction or poise?** Both make the vertical positions differ, but:

- **Friction** at the pivots costs amplitude, and the rate follows the
  amplitude. Look at the amplitude first: if one vertical position has
  much lower amplitude than the others, it's friction or something
  touching in that position.
- **Poise** error leaves the amplitude roughly even between vertical
  positions but moves the rate, in opposite directions in opposite
  positions. Its effect depends on amplitude: it vanishes near 220°
  amplitude and reverses sign above it (a property of the balance's motion,
  the zero of the Bessel function J1). Don't tell anyone which way a given
  heavy point moves the rate; the sign convention is easy to get wrong. So **a vertical rate spread that changes markedly
  between full wind and 24 hours, while the amplitude falls through the
  low 200s, is the signature of poise.** That's an adjustment for a
  watchmaker with poising tools.

**Poise, or the hairspring or regulator pins? Compare two amplitudes.** A
Dynamic Poise Test at full wind and another let down, in one session,
give `poise_compare` beside `poise[]` in `session --json` (and in the MCP
session summary). Its `outcome` says whether one heavy spot on the
balance explains both tests (`agree`, with the heavy spot), not
(`disagree`: part of the position error doesn't follow the amplitude,
so the hairspring, the regulator pins or an amplitude that changes round
the dial is the usual place to look), or that the tests can't tell
(`cant_tell`, with `why`). Quote its `text`; don't restate the figures in
your own words, and don't pick one cause where it lists several. An
`agree` is consistent with poise, not proof: it assumes nothing was
adjusted between the two tests, so ask.

**How much more to correct after a trial.** Where a Dynamic Poise take
kept in a Watches folder follows an older take of the same watch that
keeps a trial correction, `session --json` gives `poise_trial` (and the
MCP session summary its words): the takes it rests on and core's
`correction`, whose `outcome` is `share` (how much of the trial is still
needed, and where), `done`, `not_seen` or `no_share` (with `why`), or
`error` where the trial or a test can't be read, or a test spans more
than one state of wind. Quote its `text`; it
assumes only the trial changed between the tests, so ask.

## Magnetism

**Looks like:** a large gain, typically tens to thousands of s/d, often
erratic, the trace jumping about; sometimes beat error that looks wrong or
changes. Amplitude may look normal. Came on suddenly, often after the watch
was near a laptop, speaker, phone case clasp, handbag magnet, induction hob
or a tablet cover.

**Why:** the coils of a steel hairspring become magnetised and cling to
each other, which shortens the working length of the spring, so the watch
gains heavily and unevenly.

**Try first:** demagnetise at home with a cheap demagnetiser and re-test;
the steps are in
[when-to-see-a-watchmaker.md](when-to-see-a-watchmaker.md#demagnetise-first-at-home). A compass near the watch that
deflects is a rough check that it's magnetised; a still compass doesn't
rule it out, since a weak field may not move one.

**Conclude:** fixed after demagnetising: tell them, no harm done. Still
hundreds fast: the coils may be physically caught or the hairspring
distorted. Watchmaker.

Silicon, Parachrom (Rolex), Spron (Seiko) and similar hairsprings are much
less affected; on those, a large gain is less likely to be magnetism.

## Balance and hairspring

| Pattern | Likely cause | Notes |
| --- | --- | --- |
| Large gain in every position, steady | Coils touching (magnetism, oil on the spring, a shock that tangled it), or simply regulation | Demagnetise first. If not regulation, watchmaker. |
| Large gain or erratic in one or two positions only | Hairspring touching the balance arms, the cock or the regulator in that position; out of flat | Rubbing noise in `shape` (long tail after the drop); trace dots early; beat error drifting |
| Two trace lines drifting apart; beat error changing over a recording | Hairspring rubbing (Witschi), often on the regulator pins or stud | Witschi: "Listen for noise." Watchmaker |
| Vertical rate spread, amplitude even | Poise or hairspring centring | See above; an adjustment |
| Vertical rate spread with uneven vertical amplitude | Pivot friction or a bent pivot in some positions | Usually after a knock |
| Beat error large but steady | Hairspring collet or stud moved (after a shock or a careless service) | An adjustment |
| Very low amplitude in vertical, fine horizontal, after a knock | Bent or broken balance pivot (shock jewels didn't save it) | Stop wearing; watchmaker |
| Stops in one position | Broken pivot, balance fouling, very low amplitude | Stop wearing |

## Escapement

The escapement's health shows in amplitude, in the tick shape, and in the
difference between the two pallet stones (the Tick and the Tock). For the
tick shape see [tick-shape.md](tick-shape.md).

| Pattern | Likely cause |
| --- | --- |
| Tick and Tock amplitude differ by well over 20° on a clean signal (splits up to about 20° were common on the project's clean recordings; docs/research/validation.md, "Tick and Tock amplitudes apart") | Asymmetry between entry and exit pallet: lock or drop unequal, one stone set differently, or simply a large beat error; judge it only when the beat error is small |
| Late dots on one side, scatter below the line; amplitude low | Dry or gummed pallet stones or escape wheel (Witschi: clean the escapement or replace the escape wheel) |
| A smooth wave with the escape wheel's period (3.75 s at 28,800 bph with 15 teeth; 5 s at 21,600; 6 s at 18,000) | Escape wheel out of round, bent arbor or a pivot problem; a damaged escape tooth gives a sharp blip instead of a wave |
| Long gap unlock-to-impulse (deep lock); low amplitude | Lock too deep: energy lost in unlocking (Witschi "escapement fitting strong") |
| Unlock and impulse almost on top of each other, unlock faint | Lock too shallow: risk of the escapement tripping (Witschi "escapement fitting weak") |
| Steps in the trace, amplitude over about 320–330°, a double tick | Knocking (overbanking): the impulse pin hits the outside of the fork horn. Mainspring too strong, or fork and banking geometry. Watchmaker; it can damage the escapement |
| Permanent double beat | Severe overbanking (Witschi). Stop wearing |

Draw (the angle on the pallet locking face that pulls the fork against
its banking) can't be measured directly on a timegrapher; insufficient
draw shows as a fork that doesn't stay put, giving erratic behaviour after
shocks. This skill knows no timegrapher reading that shows it reliably.

## Lubrication and dirt

**Looks like:** low amplitude overall, worse in the vertical positions;
amplitude that is low now but used to be fine; a rate that wanders; a
trace that scatters; slow recovery after a position change (Witschi links
this to poor lubrication in the balance or train bearings).

**Why:** oil thickens, dries or migrates over the years; dirt and wear
particles build up. The train and escapement lose more of the
mainspring's energy before it reaches the balance.

**Typical history:** a watch some years past its service, amplitude
clearly lower than it was at its last test or below the set that fits the watch ([tolerance sets](when-to-see-a-watchmaker.md#tolerance-sets-by-source)). That's what a service is for, and it's the commonest
finding by far.

**A freshly serviced watch:** re-test after a week before judging it,
so the first days after the service don't decide the verdict.

## Mainspring and barrel

| Pattern | Likely cause |
| --- | --- |
| Amplitude low even fully wound, steady, everything else fine | Tired ("set") mainspring, or the train taking too much; a service with a new mainspring usually restores it |
| Large drop from full wind to 24 h (more than the watch's own earlier tests showed, or below a maker's 24 h floor such as Sellita's 200° crown left for the SW200), or a short power reserve | Weak mainspring, barrel friction, dry barrel |
| Automatic: amplitude drops briefly when wound past full | Normal slipping of the bridle; a ragged sawtooth or slipping too early is a worn bridle or barrel wall |
| Periodic change over hours | Barrel turn: its period is in the calibre's entry (`timegrapher calibres NAME`) where a source gives it, with the table's notes on how sure it is |
| Periodic change over minutes (e.g. every 5 min) | A barrel tooth meshing with the centre pinion: worn barrel arbor hole letting the barrel tilt (a documented Orient 48748 case, 5 min) |
| Amplitude too high, knocking | A mainspring too strong for the calibre (a wrong replacement spring) |

## Gear train: periodic changes

Every wheel turns at a fixed rate, so a fault on a wheel (a damaged tooth,
a bent pivot, an eccentric wheel, dirt in a tooth space) repeats every
turn. The period names the wheel. This is what the `long` command is for;
see [long-runs.md](long-runs.md).

| Wheel | One turn | Notes |
| --- | --- | --- |
| Escape wheel | 2 × teeth beats: 3.75 s at 28,800 bph (15 teeth) | Most escape wheels have 15 teeth; Witschi's *Testing methods for mechanical watches* (2025, doc. D40e, p. 36, its "escape wheel is out of round" fault) gives 15–21 |
| Fourth wheel (seconds wheel) | 60 s | Carries the seconds hand on centre-seconds and most small-seconds calibres. The commonest periodic culprit |
| Third wheel | Calibre-specific, often around 7–10 min | Depends on centre wheel teeth and third pinion leaves; give it with `--wheel` if known |
| Centre wheel | 60 min | Carries the minute hand (direct-drive calibres; check for indirect) |
| Barrel | Hours (often 5–7 h) | Needs a run of days |

Also look at **tooth-mesh periods**: one leaf of a pinion engaging comes
round at the wheel's period divided by the number of leaves, and watchmakers
report tooth interaction is more often the cause than an eccentric wheel.

**Shape of the cycle:**

- **A sharp dip once per turn** (the average cycle in the `long` report is
  mostly flat with one notch): one damaged or dirty tooth or pinion leaf,
  or something rubbing at one point in the turn.
- **A smooth wave once per turn**: an eccentric wheel, a bent arbor, a
  worn pivot hole letting the wheel wander.

Some meshing variation is normal. Witschi: each mesh varies the torque by
typically 5–10%, and across the train this can give amplitude variations
of up to 30°, "generally considered normal". So a few degrees once a
minute on an otherwise healthy watch is a curiosity, not a fault.

### The hands

A hand touching something is a very common "gear-train fault" that isn't.

- **Seconds hand** touching the dial, the crystal, or the hour or minute
  hand: an amplitude dip once a minute, always at the same point of the
  minute. If it's touching the **dial or crystal**, the dip stays at the
  same seconds position whatever the time. If it's catching the **hour or
  minute hand**, the point in the minute where it happens moves as the
  hour and minute hands move round. Re-running with the hands at a
  different time separates the two.
- **Minute or hour hand** touching: once an hour or at a particular time.
- **Date change**: many calibres load the date wheel over the hours before
  midnight. A slow amplitude dip around then, every day, is the date
  mechanism and usually normal. No source here says how big a dip is
  acceptable, so compare it with the watch's own earlier runs.
- **Chronograph running**: amplitude drops with the chronograph engaged.
  A small drop is expected; a large one wants adjusting (no published
  tolerance found).

A watchmaker confirms a train fault by taking the balance and fork out and
watching the train spin down, or by inspecting the teeth under the
microscope.

## Shock damage

After a drop or a hard knock, compare with any earlier reading:

- Stopped, or stops in some positions: stop wearing.
- Amplitude much lower in some positions than others, new: bent pivot,
  damaged jewel, or the balance fouling. Stop wearing.
- Large gain, new: hairspring caught or tangled. Demagnetise first in case;
  otherwise watchmaker.
- Beat error suddenly large: hairspring shifted. An adjustment, but check
  the rest.

## Decision rules & interactive bench testing

Before concluding anything is wrong, in this order:

1. Re-check the set-up with `timegrapher doctor`; re-clamp the watch.
2. Check the beat rate and the lift angle are right for the calibre.
3. Fully wind, wait a few minutes, re-test. Let it settle as the program
   does (20 s, `take::SETTLE_S`) after each position change.
4. If it gains a lot: demagnetise and re-test.
5. Test more than one position; test again the next day without winding.
6. For a regular wave: run `long` for at least half an hour, better two
   hours (or overnight), and see whether the period matches a wheel.

When an anomaly or user-reported symptom appears, use the case-closed
hypothesis loop in [bench-hypothesis-testing.md](bench-hypothesis-testing.md)
to rank causes from what was measured, pick the cheapest differentiating bench
test, and confirm before referring to the open-case inspection points below.

Then:

- One measurement off, others fine, and it goes away on re-test: the
  set-up or settling. Fine.
- Consistent across re-tests: real. Use the tables above to name the
  likely area, and [when-to-see-a-watchmaker.md](when-to-see-a-watchmaker.md)
  for the verdict.

## Once the case is open: what to inspect

When case-closed bench testing has confirmed an internal fault, tie the inspection
directly to what was measured:

- **Dial and hands:** If a line the program matches to the fourth wheel
  (`periods`) or a hand-position anomaly was found, inspect hand clearances
  across 12 hours under a loupe before uncasing the movement. Check clearance
  between seconds hand, minute hand, hour hand, applied dial markers, and the
  crystal underside. Check dial-washer height and cannon-pinion tension.
- **Hairspring and regulator pins:** If an isochronism slope was measured
  on an index-regulated calibre, inspect the hairspring between the regulator
  pins: verify that the outer coil breathes symmetrically without resting
  biased against one pin, and check hairspring flatness and concentricity. When
  beat error is already low and rate is stable across positions, preserve the
  stud and collet geometry and regulate only via timing screws or index.
- **Chronograph mechanism:** If chronograph engagement produced a heavy
  amplitude drop or stalling, observe coupling engagement under the microscope:
  check oscillating pinion or coupling wheel meshing depth, and verify that the
  brake lever and reset hammers clear the central seconds and minute counter
  heart cams throughout 360° of rotation.
- **Endshakes and balance pivots:** If the vertical-to-horizontal amplitude drop
  (`dvh_amplitude`) is large or DU and DD diverge, check balance staff and
  escapement endshakes in both horizontal and vertical attitudes. Inspect balance
  pivots for wear, burrs, or grooving, and check cap jewel lubrication and
  epilame coating.
- **Going train spin-down:** If a periodic rate or amplitude cycle was detected,
  safely let down power, remove the balance and pallet fork, and observe the
  going train spinning down freely under light torque. Watch the specific wheel
  indicated by the periodogram (fourth, third, or escape wheel) for radial
  runout, axial wobble, bent pivots, or damaged teeth. Check any sweep-seconds
  friction spring for dry contact or excessive tension.
- **Mainspring barrel and bridle:** If persistent post-wind knocking or
  irregular torque steps were seen, open the barrel drum, inspect the barrel
  wall and bridle for scoring or dried lubricant, and re-grease with the
  appropriate braking grease so the bridle slips smoothly at full wind.

