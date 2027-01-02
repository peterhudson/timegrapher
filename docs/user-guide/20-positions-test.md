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
| | **New Test** | Sets a test up on a clear Bench and starts nothing; **Start Test** on the Listen card starts it. **Cancel Test** takes its place until then. Sound not saved is asked about first. A take holds one test, so after a test New Test starts a new take. | To begin. |
| | **Positions** (its button the number picked) | Which positions the next test measures: **Dial Up/Down**, **4 Verticals**, **6 Positions**, **10 Positions**, or any of the ten boxes you tick. The line under the boxes gives the order, which is always the same whatever order you tick them in. The test begins in the first position of that line, which is Dial Up only while Dial Up is ticked. Greyed while a test runs, and for a 24-hour half, which runs its full-wind test's positions. | Ten adds the 45° stops to the table and its Average. A few positions make a short test of just those. |
| | **Wind** | For a watch picked in the Watches view: **Full Wind**, just after winding, or **24 Hours After**, set against a full-wind test picked in **Compare With**. **Start Test** on a Full Wind test also sets the watch's **Wind** on the Listen card ([chapter 5](05-the-readings-cards.md)) to fully wound now, so wind the watch before you press it. | To run the 24-hour half of the comparison (below). |
| | **Load Full Wind…** | With no watch picked, loads the full-wind half from a file. | The same, without a watch. |
| 1 | **Settle** | The seconds the watch settles after each turn before it is measured: 20 s unless set, 5 to 600 s. A field to type in, with a menu of 10, 20, 30 and 60 s. | A balance takes some seconds to steady after the watch is turned. This one setting is also used by every take in which you mark positions, so changing it with such a take open reads the take again and can change its figures. |
| 2 | **Each Position** | The seconds each position is measured: 60 s unless set, 20 to 3600 s, with a menu from 30 s to 5 min. | Longer gives a smaller ± (M7). |
| 3 | **Save as CSV…** (comma-separated values, which any spreadsheet opens) | Saves the watch, its calibre, beat rate and lift angle, when the test began, its settling and measuring times, and the tables. The Standard Error columns give each figure's ±: one standard error ([M7](m7-the-plus-minus.md)). | For a spreadsheet or a service record. In a spreadsheet set to a decimal comma (German, French), use **Copy** and paste instead. |
| | **Save as Text…** | A plain-text report, lined up to read: the watch and how it was read (its calibre, beat rate and lift angle, the lift left out where the calibre's name already gives it), the date from the take's name, the table and the notes under it. In the 24-hour half, the full-wind test beside it. | To keep, print or send. |
| 4 | **Copy** | The same, on the clipboard, with tabs between the columns. | To paste elsewhere. |
| | **Save Results for 24 Hours…** | After a test at full wind: saves its results for the test 24 hours later. Saving the session keeps them too. | To compare later. |
| | **Export…** | Saves the pane as a picture, PNG or SVG. | For a service record or a report. |
| | **Info** (the "i", at the right) | Opens a panel with how a take's table is read: what Duration leaves out, and when a position shows figures. | To check why a position's time or figures look short. |

Settle and Each Position are kept between runs, and shared with the other guided tests: Dynamic Poise (chapter 20b) and the Complication Test (chapter 20c, where Each Position is called Each Stretch). On a test's take opened again both are the test's own times, as plain words you can't change; Settle is a dash where the take kept no marks of it.

## Running a Test

1. Wind the watch and put it on the stand in the position the test
   begins in: **Dial Up**, unless you unticked it in **Positions**. The
   pane names it once **New Test** is pressed: "It begins in Dial Up."
2. **New Test**, then **Start Test** on the Listen card. The status bar
   reads "Positions Test · No watch picked · DD, 2 of 6" as it goes,
   with the watch's name when one is picked.
3. The banner says which position it is in, and shows a bar while the
   watch settles and is measured.
4. When it is done, the banner says which position to turn the watch to.
   Turn it, then press the button naming that position, such as **Start
   CL Measurement**.
5. After the last position, the test reads them all together and stops
   listening, as Stop does. The banner then reads "Positions Test done".

**The order** is Dial Up, Dial Down, Crown Down, Crown Left, Crown Up,
Crown Right. With all ten it is DU, DD, CD, 7H30, CL, 4H30, CU, 1H30, CR,
10H30, so each upright turn is 45° the same way round. Positions you
didn't tick are skipped.

**The figures can change a little just after the test ends.** The table
first holds what was heard while listening. The app then reads the same
positions again from the saved sound, with the line "Analysing the saved
take: these figures may change." over the table, and those figures
replace the first ones. That is normal. While that line shows, **Save as
CSV…**, **Save as Text…**, **Copy** and **Save Results for 24 Hours…** are
greyed. With no watch picked, all this starts only once you have answered
"Keep This Positions Test?".

**Every rate can move together when the test stops,** usually by 1 to
4 s/d. This is the sound card's clock, not the watch: with no Quartz
Correction kept, and no USB lines in the sound to give one
([M3](m3-the-sound-cards-clock.md)), the rates heard while listening
aren't corrected for it.
Once the test has stopped, the take is read on its own clock log, if it is
long enough (about two minutes). All positions move by the same amount, so
**From Average** and **Largest Difference** stay as they were. To have the
rates right from the start, keep a Quartz Correction for the microphone
([chapter 3](03-setting-up-the-microphone.md#quartz-correction)).

**With no watch picked,** the app asks "Keep This Positions Test?" when
the test ends: in Unsorted, in a watch, or thrown away
([chapter 23](23-takes-and-sound-files.md#keeping-a-take)). A test's
sound is always saved or asked about, never dropped as a Quick Listen
take's can be.

**With Beat Rate on Auto,** every position is read at the rate the first
position was read at, so one test never mixes two beat rates. If that
rate is wrong, set the beat rate and run the test again.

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
| 6 | **Pause** | Holds the test, leaving out what this position measured so far. **Resume** settles and measures it again from the start, for the whole **Each Position** time. |
| 7 | **Restart CR Measurement** | Names the position under way, or the one just measured, and settles and measures it again, after a knock for instance. Earlier positions can't be measured again in the same test. After the last position it stays, so that position can still be measured again once the test has ended (below). |
| 8 | The bar | How far through the settle or the measurement. |

**The last position, once the test has ended,** can be measured again:
put the watch back in it and press its **Restart** button in the banner,
which says "To measure Crown Right again, …". Listening starts again in the
same take, settles and measures, and the new measurement replaces the old
one. The button is there after a Positions Test or a Dynamic Poise Test
that ran to its end. It isn't there after **Stop Test**, while a test plan
runs, or once another take is on the Bench.

**Stop Test…** on the Listen card ends the test early, after asking "Stop
the Positions Test?", with **Keep Measuring** the default. A position
measured in full keeps its row, also when the test was waiting for you to
turn the watch; one part way through is given up. The take is kept even
when no position was measured. **Quit** asks the same question first. Only
the measured seconds in each position count.

## On a Motorised Stand

With a motorised stand picked and set up for the station
([chapter 3c](03c-motorised-stand.md)), the stand turns the watch and
you press nothing between positions.

1. Put the watch in the clamp, then **New Test** and **Start Test** as
   above. The Current Position card says where the stand is until **Start
   Test** turns it.
2. If the app asks whether the stand matches its drawing, check the stand
   and press **Yes, It Matches**; the stand turns nothing until then
   ([chapter 3c](03c-motorised-stand.md#when-the-app-asks-if-the-stand-matches)).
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
  under its table again when you open it. It reads, for example, "Crown
  Left (CL, 6H): the stand moved 1.6° while this position was measured,
  more than the 1° a reading allows."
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
  it stopped before it began only if nothing was measured yet, as "The
  Positions Test stopped before it began" with "The stand couldn't turn the
  watch: …" under it. Put right what it names, then start the test again.

## The Table

| Mark | Part | What it shows |
| --- | --- | --- |
| 9 | A position's row | Its name with both codes ("Crown Left (CL, 6H)"), its rate, its rate less the average of the positions measured (**From Average**), its amplitude and its beat error (as a size). Rate, amplitude and beat error each carry their ± (M7), "+2.1 ± 0.3", where core gives one; From Average, Average and Largest Difference carry none. The position under way reads "Settling…", then "Measuring…", then its figures so far. |
| 10 | **Average** | Once two positions are measured, the mean rate, amplitude and beat error over them: X in M8, the usual letter for it on a timegrapher. The Beat Error average, the beat error's Largest Difference and the largest beat error are over the positions read from one source, the unlock where any is; when a position is left out, a note under the table says which: "The Beat Error figures across positions use only the 5 positions read from the unlock; Crown Down (CD, 9H), read from the drop, is left out." With fewer than two from that source there is no Beat Error average. |
| 11 | **Largest Difference** | The highest less the lowest of each: D (for difference) for the rate. For a test of other than the six positions its name gives their number, as in "Largest Difference over 10 stops". |
| 12 | Vertical less horizontal | A line under the table, not a row in it: the mean of the four crown positions less the mean of dial up and dial down, for rate and amplitude, as "Vertical less horizontal: +2.9 s/d in rate, −21° in amplitude." It is DVH (difference, vertical less horizontal). Only when all six positions were picked. |

Under the table, **Largest beat error** gives the largest of the
positions' beat errors with its ±, and the position it was read in:
"Largest beat error: 0.57 ± 0.01 ms in Crown Right (CR, 12H)." It is
over the positions the Beat Error average is over, and its ± is that
position's. A test 24 hours after that an earlier version saved kept no ±,
so its line has none.

**A grey beat error** was read from the drop, or its source wasn't
recorded; one from the unlock is not grey. The line over the table says
so: "Grey beat errors: from the drop, or source not recorded." M5 says
what each source is.

Lines below the table name any condition found in a position's sound: no
regular beat, clipping, under 10 s of beats, or a beat error read as a
size. The table gives no verdict and no pass or fail.

Where a [temperature](05-the-readings-cards.md#temperature) was logged or
typed in for the take, one line gives it, "Temperature: 22.4 to 22.9 °C." or
"Temperature: 22.5 °C, typed in.", and **Save as CSV…** has it for each
position in a last column. A logged one is the lowest and highest while the
positions were measured, leaving out the time the watch was turned and settling.

After a full-wind test, one line says how to run the test 24 hours later
([Full Wind against 24 Hours](#full-wind-against-24-hours)).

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

1. Run a test just after winding. A test kept in a watch keeps its
   results with its take. With no watch picked, press **Save Results for
   24 Hours…** to save them to a file.
2. Leave the watch unwound and off the wrist for 24 hours.
3. Press **New Test**. Do this before you pick the full-wind test: New
   Test clears one picked or loaded earlier.
4. With the watch picked in Watches, set **Wind** to **24 Hours After**
   and pick that test in **Compare With**, or load it with **From a
   File…**. With no watch picked, press **Load Full Wind…**. The pane
   shows the test as a Full Wind table.
5. Press **Start Test**. It runs the same positions again. The banner
   names the hours since the full-wind test began.

**Compare With** lists only the watch's full-wind tests begun 12 to 36
hours ago. An older or newer one isn't listed; load its file with **From a
File…**. The times in that list and beside **Full Wind** are in UTC
(Coordinated Universal Time), not the computer's own time zone:
"2026-10-27 18:58 UTC · 6 positions".

With a file loaded, the test set up is a 24-hour one. **Remove**, beside
**Full Wind**, sets the results aside and makes it a full-wind test again.

**Save Results for 24 Hours…** is there only after a full-wind Positions
Test that measured something.

The pane adds a **Full Wind Against N Hours** table, such as "Full
Wind Against 24.1 Hours": each position's rate
and amplitude at full wind and now, and the change; the largest change in
rate with crown right left out (**Im**); and the size of the change in the
mean rate (**Ie**). M8 gives how each is worked out. Im and Ie are there
only when both tests had all six positions picked. Where the two tests'
rates or amplitudes don't compare, their change is blank and a line under the
table says why.

Saving the session keeps the 24-hour test's results with the full-wind
results it was set against. Opened again later, the take shows its own
table and the Full Wind Against N Hours table as the run did, from those
saved figures, and Watches lists it as a Positions Test.
After an update of the app, or once another clock correction is stored for
the microphone, both tests are read again from their sound,
so that they agree with the Rate card. Where the full-wind test's take
can't be read, both stay as saved.

## What the App Says

What a card shows in a figure's place while a test runs is in
[chapter 5](05-the-readings-cards.md#when-a-card-shows-words-instead-of-a-figure).

| The app says | What it means | What to do |
| --- | --- | --- |
| "Turn the watch to it, then press Start CL Measurement. Until then the strip marks it Not Used." | The position before is measured. The test waits, for as long as you need. | Turn the watch, then press the button. |
| "Reading them together and keeping the take…" | The last position is measured and the test is ending by itself. | Wait. |
| "Reading…" or "Catching up…" in a position's row | The app is still working through sound already recorded, so the row lags the watch. No sound is lost. | Wait. |
| "Waiting…" in a position's row | The stand won't move until you say it matches its drawing. | Answer the question on the screen ([chapter 3c](03c-motorised-stand.md#when-the-app-asks-if-the-stand-matches)). |
| "Analysing the saved take: these figures may change." | The test has ended and its positions are being read again from the saved sound. | Wait before you copy the figures. |
| "Analysing the saved take: wait for its figures" | Why **Save as CSV…**, **Save as Text…** and **Copy** are greyed just after a test. | Wait. |
| "These are the figures heard while listening: the saved take couldn't be analysed again (…). Opened again, the take may read differently." | The second reading failed; the brackets say why. The first figures stay. | Open the take again from Watches to read it afresh. |
| "These figures are from before the beat rate or escapement was changed: the saved take couldn't be analysed again (…)." | You changed a setting, but the take couldn't be read with it. | Open the take again. |
| "No regular beat was heard in any position." | The test ran to its end with no watch heard. | Check the microphone, its level and the beat rate, then run a new test. |
| "The test was stopped before any position was measured." | Stop Test came before one position was measured in full. The take is kept, with an empty table. | Run a new test. |
| "Heard at 28800 bph, not at the test's beat rate", after a position's name | The watch heard there beats at another rate than the test was read at. | Check that the right watch is on the stand, then run the test again. |
| "No regular beat found at this beat rate (the beats found don't come when its beats would, as with a watch beating at another rate)" | The beat rate set is probably wrong for this watch. Said while the test runs, and on its take opened again. | Set the watch's beat rate, or Auto, then run the test again. |
| "Heard at 28800 bph, not at the beat rate set" | The same, said just after the test, with the rate the app heard. | Set the watch's beat rate to the one it names if that is right for the calibre, then run the test again. |
| "Held by E-STOP. After All Clear, Crown Up settles, then measures the time it has left." | The stand's E-STOP was pressed. | Make the stand safe, then press All Clear ([chapter 3c](03c-motorised-stand.md)). |
| "No rate change is given: …", under Full Wind Against N Hours | The two rates can't be set against each other: only one is corrected for the sound card's clock, or neither is and the tests weren't made on one sound card, or it isn't known that they were, or an older version of the app kept the results and didn't say. Im and Ie are blank too. | Make both tests on one sound card, with its clock corrected in both or in neither ([M3](m3-the-sound-cards-clock.md)). |
| "No change is given: the two tests were read at different beat rates.", in the same place | One of the two was read at a wrong beat rate, or they are of two watches. | Set the watch's beat rate on the Calibre card in both takes. |
| "No amplitude change is given: …", in the same place | The two tests used different lift angles, or one wasn't kept. | Set the watch's lift angle before both tests. |
| "Fixed while the test runs." | A setting that can't change part way through a test. | Wait, or stop the test. |
| "Stop the take on the Bench first." | Why New Test is greyed: the app is listening. | Press Stop, then New Test. |
| "A test plan is running: Stop Plan… on the Listen card ends it." | Why New Test is greyed: the plan has the Bench, between its steps too. | Let the plan end, or stop it. |
| "24 Hours After measures the positions of the full-wind test it is set against." | Why **Positions** is greyed, once a full-wind test is picked or loaded. | Set **Wind** to Full Wind to pick positions. |
| "Seamaster has no Full Wind Positions Test from 12 to 36 hours ago." | Why **Start Test** is greyed with **24 Hours After**. | Load the test with **From a File…**, or set **Wind** to Full Wind. |
| "Pick the full-wind test to compare with, in Compare With." | Why **Start Test** is greyed: none is picked, or one was picked before **New Test**, which clears it. The app never picks for you, even when the list holds only one. | Pick one now. |
| "These figures are as the test kept them: the full-wind test's take can't be read again." | The app was updated since, or another clock correction was stored for the microphone, and the full-wind test's take is gone or can't be read, so neither test was read again. The Rate card reads this take as it is read now and can differ. | Put the full-wind test's take back among this watch's takes if you still have it, then open this take again. |
| "The two tests were read by different versions of the app, so part of a change can be the app's." | The two sets of figures come from two versions, which can read the same sound differently, now and then by a lot. | Don't judge the watch by this change alone. |
| "This test has typed angles, which are no longer measured" | The full-wind test was made by an earlier version that allowed typed angles, so it can't be run again. | Run a new full-wind test. |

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
