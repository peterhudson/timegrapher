# 20d. Test Plans

![The Test Plan pane with a plan of five steps set up on a clear Bench, ready for Start Plan, marks 1 to 6](images/test-plan.png)

**What it shows:** a **test plan**, several tests one after another, on a
motorised stand or by hand, and where each step stands: done, under way, due, or
not run.

**Why you'd use it:** a plan runs a morning's tests, or a day's, without
you there to turn the watch or start each one. A Full Wind Positions
Test, a Dynamic Poise and a Positions Test 24 hours later make one plan,
each step's take kept with the watch.

A plan needs a motorised stand on the station, set up
([chapter 3c](03c-motorised-stand.md)), unless you turn the watch
yourself at its pauses ([below](#pauses-and-plans-by-hand)), and a watch
picked in the Watches view. Quick Listen, with no watch, can't run one: each step makes
a take of its own, and the app keeps it under the watch as the step ends,
with nobody there to ask where.

The Test Plan pane is first under **Tests** in the icon bar and the View
menu, hidden until you show it.

## The Toolbar

| Mark | Control | What it does | Why you'd use it |
| --- | --- | --- | --- |
| 1 | **Plan** | Picks the plan, from the plans kept on this computer. **Edit Plans…** opens Settings › Test Plans (below). | Plans are kept for the whole app, so one plan runs on any watch. |
| 2 | **New Test** | Sets the plan up on a clear Bench and starts nothing. **Cancel Test** takes its place until the plan starts. | To get ready: then press **Start Plan**. |
| 3 | **?** | What the pane shows, in short. | A reminder without leaving the app. |

## The Steps

| Mark | Part | What it shows |
| --- | --- | --- |
| 4 | The title line | The plan's name and how many steps it has, and before the start what to do: **New Test** first, then "Wind the watch fully, put it in the clamp, then Start Plan on the Listen card." While **Start Plan** is greyed, the line says why instead, and while another test runs, that the plan waits for it. |
| 5 | A step's row | Its number, its kind and setting, and at the right where it stands: "Done 10:41 · 1:12:30", "12:05 of 2:00:00", "After step 1", "Due 24 h after winding", "Not run", or "Stopped 23:39 · 0:13" for the step the plan stopped in. The length after "of" leaves out the time the stand takes to turn, so a step past it reads "2:48 so far"; this is normal. **✓** takes the number's place once a step is done, and the number of the one under way is on a blue disc. |
| 6 | **Start Plan** | On the Listen card once a plan is set up, in Listen's place. It starts the plan, and the watch counts as fully wound from then. |

## Making a Plan

Plans live in **Settings › Test Plans** (or **Edit Plans…** in the Plan
menu), a card for each. Every change is kept at once.

![Settings at Test Plans: a plan of five steps on its card, the last step's position boxes open, marks 1 to 9](images/test-plan-card.png)

| Mark | Control | What it does | Why you'd use it |
| --- | --- | --- | --- |
| 1 | The name | Click it to type another; two plans can't share one. The line under it says how many steps the plan has, or runs as, and when it ends. | To find the plan in the pane's menu. |
| 2 | The step's kind | **Positions Test**, **Dynamic Poise**, **Cycle** or **Pause** (below). | Tests in positions, many hours of turning between them, or a stop for you to do something. |
| 3 | **Full Wind** or **24 Hours After** | When a Positions Test runs. | To compare the two winds, put one of each in the plan. |
| 4 | **Settle** and **Each Position** | The step's own times (a Dynamic Poise's **Each Stop**). Type a time ("90 s", "5 min"), or pick a common one with ⏷. A new step copies the app's; after that the plan never reads the app's. A Cycle in one position shows neither, as the watch isn't turned. | Short times for a test, longer ones for a run of days. |
| 5 | A Cycle's **Until** | What ends it, and its number (below). | To go on at the right moment, not at a guessed hour. |
| 6 | **↑**, **↓**, **×** | Move the step, or take it out. A plan keeps at least one. | The steps run from the top down. |
| 7 | The positions | The button says which are picked. It opens the ten positions with a box beside each, under four usual sets: **Dial Up/Down**, **4 Verticals**, **6 Positions** and **10 Positions**. The line under the boxes gives the order the stand goes through them, which is always the same. | To test only the positions you want, such as dial down and crown left. |
| 8 | **Add Step**, **Duplicate**, **Delete Plan…** | Adds a step at the end; copies the plan ("Full Check copy"); deletes it, after asking. Runs already made, and one under way, keep their own copy of the plan, so a change here doesn't reach them. | To change a plan and keep the old one, duplicate it first. |
| 9 | **New Plan** | Makes a plan with one step, a Full Wind Positions Test. | To begin your own. |

A step keeps its own positions, whatever the Positions Test or Power
Reserve pane shows.

| Step | Its setting | What it does |
| --- | --- | --- |
| **Positions Test** | **Full Wind** and its positions, or **24 Hours After** | A Positions Test ([chapter 20](20-positions-test.md)). A 24 Hours After step goes through the same positions as the Full Wind step before it. It waits until 24 hours after the latest wind (Start Plan, or the Resume of a Full Wind pause), or starts later when the steps before it last longer, and needs a Full Wind step before it, on the same wind, to compare with. |
| **Dynamic Poise** | **8 Stops** | A Dynamic Poise Test ([chapter 20b](20b-dynamic-poise-test.md)). It is skipped, its row saying so, if the verticals already average under 150° when it falls due. |
| **Cycle** | Its positions and its **Until** | The stand turns the watch through the positions, one Settle and Each Position in each, round and round, until its Until is met. |
| **Pause** | **Full Wind**, and your message | The plan waits for you, recording nothing, until you press **Resume** ([below](#pauses-and-plans-by-hand)). |

A Cycle's **Until** is one of:

| Until | Ends when |
| --- | --- |
| **for a time…** | the hours you type, or pick with ⏷, have passed, 80 at most ("30 min" and "1:30" are read too). |
| **until hours after winding…** | that many hours, typed or picked, after the latest wind (at once, if that has passed). |
| **until the verticals average…** | the latest whole visits in the vertical positions picked average at or under the degrees you type (190° to begin with, for a Dynamic Poise next). With one position, or only dial up and dial down, it reads **until it is under…**; one position goes by the average of its last 15 min. |
| **until it has fallen…** | amplitude has fallen that many degrees (70° to start with) below its full-wind figure, read from visits in the same positions within 2 h of the latest wind. Where one of its positions can't be visited in time, its row says so and **Start Plan** is greyed. |
| **until Steady** | two half-hour stretches of whole rounds agree: amplitude moving no more than 10° an hour and rate no more than 2 s/d an hour. A pause starts the count again. |
| **until it stops** | the watch stops (10 min with no beat). Steps after it never start, and say so, up to the next Full Wind pause. |
| **until Continue…** | you press **Continue**. The note you type ("Note the dial time") shows on the pane and the status bar while it waits, and the watch keeps cycling. Don't wind the watch then: only a Pause with **Full Wind** counts a new wind. |

A Cycle that waits on its visits says how it stands, on the pane and the
status bar: "Step 4 waits: the verticals average 196°, Poise starts at
190°". If the watch stops before its Until is met, the plan ends, the
row saying when: "Stopped at 41.2 h, before the verticals averaged
190°". With a Full Wind pause later in the plan, it goes on to that pause
instead, and the steps between say "Skipped: the watch stopped".

## Pauses and Plans by Hand

A **Pause** stops the plan until you press **Resume**: to wind the watch,
turn it by hand, or note the time on its dial. Its row on the card has:

- **Once**, or **Before Each Position** where a Cycle through two or more
  positions comes next: the plan then pauses before each of them, and the
  Cycle's time is for each position. The first pause is left out where the
  plan would begin with it. Six positions of 24 h run as 11 steps, and
  the card says so.
- **Full Wind**: wind the watch fully in the pause. The moment you press
  **Resume** is the watch's new wind: 24 Hours After, the hours after
  winding and a fall from full wind count from it, and **Open Run-Down**
  joins only Cycles on one wind. Without the tick the watch runs on, and
  so do its hours.
- **Your message**, one line of up to 200 characters.

When the plan pauses, a sheet says what to do, which step Resume starts
and how long the plan has been paused, and the app's icon asks for your
attention if you are in another window. There is no sound. **Later** (or
Esc) closes the sheet; the plan stays paused, with **Resume** on the pane
and on the status bar. Return doesn't press Resume. There is no time
limit, and nothing is recorded.

Close the app in a pause, or lose the power, and the next launch has the
plan still paused. In any other step a plan ends then.

**With no stand**, a plan runs where no step has to turn the watch: each
step holds one position, with a Pause wherever the next one differs. For
six positions of a day each, add a Pause set to **Before Each Position**,
then a Cycle of **6 Positions** for 24 h. The pane and the sheet say which
position to put the watch in.

## Running a Plan

1. In the Watches view, pick the watch and press **Test Plan** under
   **New Take** (with several stations, pick the one with the stand). Or
   show the Test Plan pane and press **New Test**. Then pick the plan in
   the pane's **Plan** menu.
2. Wind the watch fully and put it in the stand's clamp.
3. Press **Start Plan** on the Listen card. The watch counts as fully
   wound from that moment.
4. Stay for the first turn. If the app asks whether the stand matches its
   drawing, check it and press **Yes, It Matches**: the stand doesn't
   turn until you do
   ([chapter 3c](03c-motorised-stand.md#when-the-app-asks-if-the-stand-matches)).
5. Leave it to run. The stand turns the watch for each step. A 24 Hours
   After step waits for its time, with no take being made. If the stand or
   the station's microphone is unplugged meanwhile, the pane and the
   status bar say so ("Station 1's microphone isn't connected. Step 2
   needs it."): plug it in again before the step is due, or the plan stops
   there. A Cycle until Continue waits for **Continue**, on the pane or the
   status bar.

**Start Plan** is greyed when something is missing, and the line under
the plan's title says what:

- no plan kept, or no watch picked;
- another copy of the app has the Watches folder open;
- no stand picked for the station, where a step has to turn the watch, or
  one that isn't set up yet ([chapter 3c](03c-motorised-stand.md));
- a 24 Hours After step with no Full Wind step before it on the same wind;
- a Cycle until it has fallen, where one of its positions can't be
  visited within 2 h of winding, in it or in a step before it.

### While It Runs

- **The E-STOP holds the plan.** Press **All Clear…** to go on
  ([chapter 3c](03c-motorised-stand.md#e-stop-and-all-clear)); the step
  whose turn has come reads "After All Clear", and those after it "After
  step 2" as usual.
- **Keep the app open.** The plan runs only while the app does. The
  window can be minimised or behind another. With **Keep Awake** on, the
  computer stays awake until the plan ends, between its steps too.
- **The Position card and New Test are greyed**: the plan sets the
  position and starts the tests.
- **Stop Plan…** on the Listen card ends the plan, after asking. The
  step under way ends and its take is kept, with every take before it.
  One stopped before any sound came leaves no take.
  **Quit** asks the same question first, but not in a pause: the plan is
  still paused when you open the app again.

### What Is Kept

Each step keeps its own take in the watch. In the Watches view a plan's
takes sit under one row, with when it started, how many steps are done
and the plan's name. Click the row to pick it and show them; click it
again to hide them. Hold the pointer over it to see how each step ended.

A Cycle's Power Reserve counts from the plan's wind, not from its own
first beat: a Cycle that began 24 h after Start Plan and stopped 17 h
later reads a power reserve of 41 h. After a Full Wind pause it counts
from Resume.

### If Something Goes Wrong

Every take made so far is kept, whatever ends a plan.

| What happened | What the plan does |
| --- | --- |
| The stand moved during a Cycle's visit | Leaves that visit out and goes on to the next position. The step's row says so: "Left out a Dial Down visit: the stand moved during it". |
| The stand moved more than 2° from a position a Positions Test or Dynamic Poise was measuring | Turns back to that position, settles and measures it again from the start; nothing of the first try is used. The step's row says so: "Turned back to measure Dial Down again: the stand moved during it". If it moves there again, or can't be read, the plan stops, and that position has no figures. |
| It moved in two of a Cycle's visits in a row, or can't be read | The stand turns no more. A Cycle **until it stops** goes on without it; any other ends the plan. |
| The stand can't turn the watch, the input or the recording fails, a Cycle reaches 80 h before its Until is met, a Cycle hears no beat in its first 10 min in position, or none by the time its hours are up, a Positions Test or Dynamic Poise hears no regular beat in any position, or a 24 Hours After step has no Full Wind test from this run to compare with | Stops, saying why. |
| A step's end can't be noted because the disk is full | Stops, saying why in the pane. Its stop is written once there is room. |
| Nobody has said whether the stand matches its drawing by the time a Cycle's Until is met | Stops, saying so. The step isn't marked done, and its take names no position. |
| You changed the last take while the plan waited (its lift angle, say) and didn't save it | Saves the change with that take, then starts the next step. If it can't be saved, the plan stops, and the change stays on the Bench for you to save. |
| The computer lost power, or the app crashed | In a pause, the next launch has the plan still paused. In any other step the plan can't be taken up again. The next launch ends it where it got to, and its row in the Watches view says how far that was: "Stopped · 2 of 5 steps done". |

## Reading the Whole Run

Once a plan has ended (the watch stopped, the plan finished, or Stop Plan
was pressed) with two or more Cycle steps on one wind that kept a take,
those takes can be read as one run-down, from the wind to the stop. With
more than one such wind the latest is read, and the pane names the steps
left out. In the Watches
view, click the plan's row, then **Open** at the right of the Takes title,
or double-click the row. This works on any earlier run too. Right after
the plan ends, **Open Run-Down** under its rows in the Test Plan pane does
the same. Either way the run opens in a tab of its own, named for the plan.

Only the Cycle steps are joined. Positions Tests and Dynamic Poises stay
tests of their own: open each one's take to read it.

- The **Power Reserve** pane comes into view and says "Reading the
  run-down of Full Check…" until the takes are read, then "Run-down
  of Full Check: 3 takes, 41 h 12 min from the wind". Each Cycle's
  hours sit at their hours since the wind, so the amplitude and rate
  from full wind to the stop are in one chart and table. The time
  between takes (a Positions Test, a Dynamic Poise, a turn) is left as a
  gap. A step whose take has been deleted or moved, or that a power cut
  ended before its positions were kept, is left out, and the pane says
  which.
- The **Isochronism** pane, under the same caption, reads the takes
  joined, each position on its own, so a position's offset is never read
  as isochronism. It comes into view once the takes are read. It
  names the same steps left out, and any whose beat rate differs. The
  Walk view is not shown for the joined takes: the
  time between them is taken out.

The run stays on its tab until you close it with **×**. Another take
opens in a tab of its own.

## What It Can't Tell You

A plan only runs tests one after another. Each step's results are those
of its own test, read in its own pane; the run-down adds only the hours
from the wind and the isochronism over the takes together.

## What the App Says

When a plan stops by itself, the status bar and the pane say "The plan
stopped", then why. Every take made so far is kept, and a stopped plan
can't be taken up again: wind the watch and start it anew.

| The app says | What it means | What to do |
| --- | --- | --- |
| "Pick the watch in Watches first: a plan keeps each step's take with it." | No watch is picked, so the takes would have no home. | Pick the watch in the Watches view. |
| "A plan turns the watch: set up a stand on this station first" | The station has no stand paired, and a step has to turn the watch. | Pair one, show the tab of the station that has it, or put a Pause before each turn. |
| "A plan turns the watch: set up this station's stand first, in Settings > Stations" | The stand is paired, but its Set Up isn't finished. | Press **Set Up…** on the station's card. |
| "Step 2 needs a Full Wind Positions Test before it in the plan" | A 24 Hours After step compares with one, and there is none. | Add a Full Wind step above it. |
| "Needs a visit in DU within 2 h of the wind: add a step before it that visits DU." | A Cycle until it has fallen needs a full-wind figure in each of its positions; DU is Dial Up. | Add a step that visits it early, or drop the position. |
| "Another test is running on this station. Once it ends, New Test sets the plan up." | A plan can't start over a test. | Wait, or stop the test. |
| "A test plan is running: Stop Plan… on the Listen card ends it." | **New Test** is greyed while a plan runs, between its steps too. | Wait, or press **Stop Plan…**. |
| "Never starts: the plan ends when the watch stops", or "Never starts: the watch has stopped by then" | The step is after a Cycle until it stops. | Move the step above that Cycle, or put a Full Wind pause between. |
| "Skipped: the verticals had fallen under 150°" | The watch had run down too far for a Dynamic Poise. | Put the step earlier in the plan. |
| "The plan stopped" and "Input stopped. The sound card refused this input. …" (or another reason after "Input stopped.") | The microphone's sound went: it was unplugged for 10 min, or another program took it. | Plug it back in, or do what the reason says, then start again ([chapter 3](03-setting-up-the-microphone.md#what-the-app-says)). |
| "The plan stopped" and "No beat was heard in step 3.", or "No regular beat was heard in any position." | The watch had stopped, or wasn't heard. | Check the watch is wound and seated, and the level. |
| "The plan stopped" and "Step 2's take couldn't be saved. It is still on the Bench." | The disk is full, or the Watches folder can't be written to. | Make room, then save the take from the Bench before anything else. |
| "The plan stopped" and "The change to the last take couldn't be saved. It is still on the Bench." | You changed the last take while the plan waited, and it couldn't be written. | Save it from the Bench. |
| "The plan stopped" and "Its watch isn't in the Watches folder now." | Another Watches folder was chosen, or the watch was deleted, while the plan waited. | Choose the folder the watch is in. |
| "A plan called "Full Check" is already kept" | Two plans can't share a name. | Type another. |
| "Couldn't read the plans kept: …" | The file the plans are in is damaged or can't be opened. No plan can be run or changed. | See the reason after the colon. |
| "This plan is still running: open it once it has ended" | A run's Cycle takes open as one only when the plan is over. | Wait, or press **Stop Plan…**. |
| "Only a plan run with two or more Cycle takes on one wind opens as one: pick a take under it instead" | There is nothing to join. | Open one of the takes under the row. |

---

Previous: [Complication Test](20c-complication-test.md) ·
Next: [Power Reserve Test](21-power-reserve-test.md)
