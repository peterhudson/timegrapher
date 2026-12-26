# 20. Positions Test

![A guided Positions Test measuring the sixth position, marks 1 to 16](images/positions-test.png)

**What it shows:** the rate, amplitude and beat error in each position,
and the figures that sum up how they differ.

**Why you'd use it:** a watch runs at a different rate in each position,
and on the wrist it turns through all of them. A positions test shows how
much the positions differ and which one stands out, which is what you
need before regulating, and what you compare after a service. Run once
at full wind and again 24 hours later, it also shows how the rate moves
as the mainspring lets down.

The picture is a guided test with **Settle** set to 5 s and **Each
Position** to 20 s, short for the picture. Each position's sound is
2 minutes from a separate take of the same watch, a Dandong 3235 before
its service, played on the stand in turn.

The Positions Test pane is a hidden tab beside the Tick Tock Profile,
its icon a die showing six, under **Tests** in the icon bar and the View
menu.

## The Toolbar

| Mark | Control | What it does | Why you'd use it |
| --- | --- | --- | --- |
| | **Series** (three icons, at the left) | Turns each chart on or off: Rate, Amplitude, Beat Error. The charts sit beside the table, or above it in a narrow pane: each position a dot on a lane of its own, with a bar through it for its ± where it has one, Horizontal then Vertical, the averages as grey dashed lines. With all three off, the table stands alone. | To see at a glance which position stands out, or to give the table the whole pane. |
| | **New Test** | Sets a test up on a clear Bench and starts nothing; **Start Test** on the Listen card starts it. **Cancel Test** takes its place until then. Sound not saved is asked about first. | To begin. |
| | **Positions** (its button the number picked) | Which positions the next test measures: **Dial Up/Down**, **4 Verticals**, **6 Positions**, **10 Positions**, or any of the ten boxes you tick. The line under the boxes gives the order, which is always the same. Greyed while a test runs, and for a 24-hour half, which runs its full-wind test's positions. | Ten adds the 45° stops to the table and its Average. A few positions make a short test of just those. |
| | **Wind** | For a watch picked in the Watches view: **Full Wind**, just after winding, or **24 Hours After**, set against a full-wind test picked in **Compare With**. | To run the 24-hour half of the comparison (below). |
| | **Load Full Wind…** | With no watch picked, loads the full-wind half from a file. | The same, without a watch. |
| 1 | **Settle** | The seconds the watch settles after each turn before it is measured: 20 s unless set, 5 to 600 s. A field to type in, with a menu of 10, 20, 30 and 60 s. | A balance takes some seconds to steady after the watch is turned. |
| 2 | **Each Position** | The seconds each position is measured: 60 s unless set, 20 to 3600 s, with a menu from 30 s to 5 min. | Longer gives a smaller ± (M7). |
| 3 | **Save as CSV…** (comma-separated values, which any spreadsheet opens) | Saves the watch, its calibre, beat rate and lift angle, when the test began, its settling and measuring times, and the tables. The Standard Error columns give each figure's ±: one standard error ([M7](m7-the-plus-minus.md)). | For a spreadsheet or a service record. In a spreadsheet set to a decimal comma (German, French), use **Copy** and paste instead. |
| | **Save as Text…** | A plain-text report, lined up to read: the watch and how it was read (its calibre, beat rate and lift angle, the lift left out where the calibre's name already gives it), the date from the take's name, the table and the notes under it. In the 24-hour half, the full-wind test beside it. | To keep, print or send. |
| 4 | **Copy** | The same, on the clipboard, with tabs between the columns. | To paste elsewhere. |
| | **Save Results for 24 Hours…** | After a test at full wind: saves its results for the test 24 hours later. Saving the session keeps them too. | To compare later. |
| | **Info** (the "i", at the right) | Opens a panel with how a take's table is read: what Duration leaves out, and when a position shows figures. | To check why a position's time or figures look short. |

Settle and Each Position are kept between runs, and shared with the other guided tests: Dynamic Poise (chapter 20b) and the Complication Test (chapter 20c, where Each Position is called Each Stretch). On a test's take opened again both are the test's own times, as plain words you can't change.

## Running a Test

1. Wind the watch and put it on the stand **Dial Up**, where the test
   begins.
2. **New Test**, then **Start Test** on the Listen card. The status bar
   reads "Positions Test · No watch picked · DD, 2 of 6" as it goes,
   with the watch's name when one is picked.
3. The banner says which position it is in, and shows a bar while the
   watch settles and is measured.
4. When it is done, the banner says which position to turn the watch to.
   Turn it, then press the button naming that position, such as **Start
   CL Measurement**.
5. After the sixth, the test reads the six together and stops listening,
   as Stop does.

**Good practice:**

- **Demagnetise first** when the rate is far off or erratic: "Use a
  suitable device (e.g. Witschi Teslascope) to eliminate magnetic
  interference that can impair rate accuracy" ([Witschi 2025](https://www.witschi.com/wp-content/uploads/firmwares/8Z1UtLGf/20251118_witschi_testing-methods-for-mechanical-watches_en.pdf), p. 33).
- **The flat positions come first,** as Witschi advises: "Start with
  horizontal to reduce stabilisation time" (p. 33).
- **20 s to settle and 40 s or more to measure is the floor:** "20 s
  stabilisation time and ≥40 s measurement time for stable results"
  (p. 33). If a position's readings are still moving when it is
  measured, raise **Settle** for that watch.
- **When you regulate, set the beat error before the rate:** "correct
  the beat error (repère) first, then adjust the rate" (p. 35).

| Mark | Part | What it does or shows |
| --- | --- | --- |
| 5 | The banner | The position under way and how far through: "Crown Right (CR, 6 of 6)", "Measuring, 11 s of 1 min". Where the pane is wide enough, a chip for each position shows it measured, under way or to come. |
| 6 | **Pause** | Holds the test, leaving out what this position measured so far. **Resume** settles and measures it again from the start. |
| 7 | **Restart CR Measurement** | Names the position under way, or the one just measured, and settles and measures it again, after a knock for instance. |
| 8 | The bar | How far through the settle or the measurement. |

**Stop Test…** on the Listen card ends the test early, after asking, with
**Keep Measuring** the default; the positions measured so far keep their
rows. **Quit** asks the same question first. Only the measured seconds in
each position count.

## On a Motorised Stand

With a motorised stand picked and set up for the station
([chapter 3c](03c-motorised-stand.md)), the stand turns the watch and
you press nothing between positions.

1. Put the watch in the clamp, then **New Test** and **Start Test** as
   above. The Current Position card says where the stand is until **Start
   Test** turns it.
2. The first time the stand moves since the app opened, or since it
   lost track of the stand, the app draws the stand where its servos
   are and asks whether it matches. Check the three things it lists,
   then press **Yes, It Matches** and keep the silver tube and the
   cradle locked from then on, even while you change the watch. **No, Open Set Up** moves nothing and opens Set Up
   at Match. One Yes covers every test and plan after it, until the app
   restarts, finds the controller unplugged, or a move goes wrong.
3. The stand turns the watch to the first position before the test
   begins. The banner says "The stand is turning the watch to Dial
   Up. It settles there, then is measured."
4. Each move ends with the servos' torque off before the watch settles
   and is measured.
5. Once a position is measured, the stand turns the watch on to the
   next.

- **Into Dial Up or Dial Down** the stand rotates first, then tilts;
  leaving them, it tilts back first.
- **The stand is read back** as each measurement starts and ends. If
  either servo moved more than 1° while a position was measured, left
  its limits, or couldn't be read back, a note under the table says so
  for that position. The note is kept with the saved take, and shows
  under its table again when you open it.
  That position's figures still count in the Average and the Largest
  Difference, and in a Dynamic Poise result, as any other's do.
  **In a test plan**, with nobody there to ask, a stand found more than
  2° from the position turns back and measures it again
  ([chapter 20d](20d-test-plans.md#if-something-goes-wrong)).
- **Stop Test**, the test's end and quitting stop a move where the stand
  is, torque off.
- **If the stand can't turn the watch**, such as a position outside its
  limits or the controller unplugged, nothing more moves and the test
  stops. The positions measured so far keep their rows, as after **Stop
  Test**, and the status bar says why. If it fails before the first
  position is measured whole, the test stops and keeps nothing; it says
  it stopped before it began only if nothing was measured yet. Put right what it names, then start the test again.

## The Table

| Mark | Part | What it shows |
| --- | --- | --- |
| 9 | A position's row | Its name with both codes ("Crown Left (CL, 6H)"), its rate, its rate less the average of the positions measured (**From Average**), its amplitude and its beat error (as a size). Rate, amplitude and beat error each carry their ± (M7), "+2.1 ± 0.3", where core gives one; From Average, Average and Largest Difference carry none. The position under way reads "Settling…", then "Measuring…", then its figures so far. |
| 10 | **Average** | The mean rate, amplitude and beat error over the positions measured: X in M8, the usual letter for it on a timegrapher. The Beat Error average, the beat error's Largest Difference and the largest beat error are over the positions read from one source, the unlock where any is; when a position is left out, a note under the table says which: "The Beat Error figures across positions use only the 5 positions read from the unlock; Crown Down (CD, 9H), read from the drop, is left out." With fewer than two from that source there is no Beat Error average. |
| 11 | **Largest Difference** | The highest less the lowest of each: D (for difference) for the rate. |
| 12 | Vertical less horizontal | The mean of the crown positions less the mean of dial up and dial down, for rate and amplitude: DVH (difference, vertical less horizontal). Only when all six positions were picked. |

Under the table, **Largest beat error** gives the largest of the
positions' beat errors with its ±, and the position it was read in:
"Largest beat error: 0.57 ± 0.01 ms in Crown Right (CR, 12H)." It is
over the positions the Beat Error average is over, and its ± is that
position's. A saved 24 hour half keeps no ±, so its line has none.

Lines below the table name any condition found in a position's sound: no
regular beat, clipping, under 10 s of beats, or a beat error read as a
size. The table gives no verdict and no pass or fail.

**In the picture,** the five positions measured so far range from −22.7
s/d crown up to +73.3 s/d crown left, a largest difference of 96.1 s/d,
with the amplitude 242° to 267°.

## On the Strip

From the moment the test starts, the strip, its track and the charts mark
each phase in its own grey:

| Mark | Part | What it shows |
| --- | --- | --- |
| 13 | **Not Used for Positions Test** | Hatched: the time while you turn the watch (a turn by a motorised stand reads **Masked**), a measurement given up for a restart or a pause, the pause itself, and a position cut short by Stop Test. |
| 14 | **Settling** | A light shade over each settle. |
| 15 | A position's stretch | The darkest shade, named by the position: the seconds that count. |
| 16 | The status bar | The test and the position under way: "Positions Test · No watch picked · CR, 6 of 6". |

The sound before the test began is left plain under **Before Test**,
with a line where the test begins. Beats outside the measured stretches
are drawn faintly. The marks stay
until a new test or a new session, and a saved session keeps them.

## A Table for Every Take

With no guided test, the pane shows a table for the take on show or under
way, filling in as you press the Current Position card. So a free take,
in which you mark each position as you turn the watch, becomes a partial
or full positions test. **Duration** is the time marked in each position,
less the Settle at the start of each stretch and any masked time. Each figure carries its ± as the test's table writes it. A
position needs 10 s in one go before it shows figures ("Under 10 s"): two
shorter visits are not added up. One never
marked reads "Not marked". While the watch settles after you move it,
its position's row counts the Settle down, "Settling, 25 s", as the
cards do, then shows its time climbing. A position you marked but never read,
because you moved on or stopped before its Settle ended, reads "Ended in
Settle". The Average and Largest Difference rows follow
once two positions have figures. A 45° stop marked in the take, such as
1:30 Up, gets a row of its own under the Average and Largest Difference,
past a thin line: those two rows are the six positions' figures alone.
Under the table come the same lines as under a test's table: the
largest beat error, vertical less horizontal, and the note on any
position the Beat Error figures leave out.

**Save as CSV…**, **Save as Text…** and **Copy** save this table too, so
a take opened from the Watches view can be kept or sent as a test's
results are. As the take had no guided test, they leave out when a test
began and its settling and measuring times, and list the rows in the
table's own order. A Positions Test's take opened again shows the test's
own table instead, headed **This Test**, with its rows in the test's order
and From Average. The three are greyed ("Nothing measured yet") only while
the table has no readings.

Under the tables, one line says what to do next, such as "New Test leads
you through the six positions."; the steps are in the pane's **?**.

## Full Wind against 24 Hours

1. Run a test just after winding, then **Save Results for 24 Hours…**.
2. Leave the watch unwound and off the wrist for 24 hours.
3. Pick that test in **Compare With** (it lists the watch's full-wind
   tests from 12 to 36 hours ago), or load it with **From a File…** or
   **Load Full Wind…**. The pane shows it as a Full Wind table.
4. **Start Test** runs the same positions again. The banner names the hours since
   the full-wind test began.

The pane adds a **Full Wind Against N Hours** table, such as "Full
Wind Against 24.1 Hours": each position's rate
and amplitude at full wind and now, and the change; the largest change in
rate with crown right left out (**Im**); and the size of the change in the
mean rate (**Ie**). M8 gives how each is worked out. Im and Ie are there
only when both tests had all six positions picked.

Saving the session keeps the 24-hour test's results with the full-wind
results it was set against. Opened again later, the take shows its own
table and the Full Wind Against N Hours table as the run did, from those
saved figures, and Watches lists it as a Positions Test.

## What to Look For

| What you see | What it can mean |
| --- | --- |
| A small Largest Difference | The rate barely depends on position. |
| One vertical position far from the rest | It can point to the balance's poise. |
| A large vertical less horizontal | The pivots and jewels, which rest on their sides in the vertical positions and their ends in the horizontal. |
| The amplitude much lower in the vertical positions | Usual to a degree; how much is for you to judge. |
| A large Im or Ie | The rate moves as the mainspring lets down: isochronism (chapter 19, M12). |

**Good practice:** when you regulate, Witschi names three positions to
regulate in: "Regulation in the three main
test positions — CH, 9H, and 6H — ensures realistic rate stability"
([Witschi 2025](https://www.witschi.com/wp-content/uploads/firmwares/8Z1UtLGf/20251118_witschi_testing-methods-for-mechanical-watches_en.pdf), p. 21). CH is Dial Up, 9H Crown Down and 6H Crown Left.

## What It Can't Tell You

- **Whether the watch passes.** There is no tolerance or verdict; compare
  with the maker's or the standard's figures yourself.
- **The cause.** A difference between positions says the rate depends on
  position, not why.
- **More than the seconds measured.** Each position is one short reading,
  with its own ±.

---

Previous: [Isochronism](19-isochronism.md) ·
Next: [Dynamic Poise Test](20b-dynamic-poise-test.md)
