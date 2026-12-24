# 20d. Test Plans

![The Test Plan pane with a plan of four steps set up on a clear Bench, before Start Plan, marks 1 to 6](images/test-plan.png)

**What it shows:** a **test plan**, several tests one after another on a
motorised stand, and where each step stands: done, under way, due, or
not run.

**Why you'd use it:** a plan runs a morning's tests, or a day's, without
you there to turn the watch or start each one. A Full Wind Positions
Test, a Dynamic Poise and a Positions Test 24 hours later make one plan,
each step's take kept with the watch.

A plan needs a motorised stand on the station, set up
([chapter 3c](03c-motorised-stand.md)), and a watch picked in the
Watches view, since each step's take is kept with the watch.

The Test Plan pane is first under **Tests** in the icon bar and the View
menu, hidden until you show it.

## The Toolbar

| Mark | Control | What it does | Why you'd use it |
| --- | --- | --- | --- |
| 1 | **Plan** | Picks the plan, from the plans kept on this computer. **Edit Plans…** opens Settings › Test Plans (below). | Plans are kept for the whole app, so one plan runs on any watch. |
| 2 | **New Test** | Sets the plan up on a clear Bench and starts nothing. **Cancel Test** takes its place until the plan starts. | To get ready: then press **Start Plan**. |
| 3 | **?** | What the pane shows, in short. | |

## The Steps

| Mark | Part | What it shows |
| --- | --- | --- |
| 4 | The title line | The plan's name and how many steps it has, and before the start what to do: **New Test** first, then "Wind the watch fully, put it in the clamp, then Start Plan on the Listen card." While **Start Plan** is greyed, the line says why instead, and while another test runs, that the plan waits for it. |
| 5 | A step's row | Its number, its kind and setting, and at the right where it stands: "Done 10:41 · 1:12:30", "12:05 of 2:00:00", "After step 1", "Due 24 h after winding", "Not run", or "Stopped 23:39 · 0:13" for a step Stop Plan ended. **✓** marks a step done, **▶** the one under way. |
| 6 | **Start Plan** | On the Listen card once a plan is set up, in Listen's place. Greyed here, because no watch is picked. |

## Making a Plan

Plans live in **Settings › Test Plans** (or **Edit Plans…** in the Plan
menu), one card for each plan, up to three across in a wide window and
one under another in a narrow one. Every change is kept at once.

- **New Plan**, the dashed tile after the cards, makes a plan called
  "New Plan" with one step, a Full Wind Positions Test.
- **The card's header** holds the plan's name, which you can type over
  (two plans can't share a name), and a line such as "6 steps · ends
  when the watch stops".
- **Each step** has two lines. The first has its number, its kind and
  its setting, then **↑**, **↓** and **×** to move it or take it out (a
  plan keeps at least one step). The second has a Cycle's Until and its
  number, then the step's own **Settle** and **Each Position** (a
  Dynamic Poise's **Each Stop**). A new step
  copies the app's Settle and Each Position; after that a step keeps its
  own, and the plan never reads the app's while it runs. A Cycle in one
  position shows neither, as the watch is held there throughout.
- **Add Step** adds a step at the end; **Duplicate** keeps a copy of the
  plan ("Morning Check copy"); **Delete Plan…** asks once, then deletes
  it. Runs already made keep their own copy of the plan.

| Step | Its setting | What it does |
| --- | --- | --- |
| **Positions Test** | **Full Wind** and its positions, or **24 Hours After** | A Positions Test ([chapter 20](20-positions-test.md)) in the positions picked. A 24 Hours After step goes through the same positions as the Full Wind step before it. It waits until 24 hours after Start Plan, or starts later when the steps before it last longer, and needs a Full Wind step before it in the plan to compare with. |
| **Dynamic Poise** | **8 Stops** | A Dynamic Poise Test ([chapter 20b](20b-dynamic-poise-test.md)). It is skipped, its row saying so, if the verticals already average under 150° when it falls due. |
| **Cycle** | Its positions and its **Until** | The stand turns the watch through the positions, one Settle and Each Position in each, round and round, until its Until is met. |

The positions button opens the ten positions with a box beside each.
Tick the ones you want, or press **Dial Up/Down**, **4 Verticals**,
**6 Positions** or **10 Positions**. The line under them gives the order
the stand goes through them, which is always the same. The step keeps its
own positions, whatever the Positions Test or Power Reserve pane shows. To
watch a watch dial down and at 4:30 down for 36 hours, for example, add a
Cycle, tick those two, and set Until to **for a time…**, 36 h.

A Cycle's **Until** is one of:

| Until | Ends when |
| --- | --- |
| **for a time…** | the hours you type have passed ("30 min" and "1:30" are read too). |
| **until hours after winding…** | that many hours after Start Plan (at once, if that has passed). |
| **until the verticals average…** | the four vertical positions' latest whole visits average at or under the degrees you type (190° to start a Dynamic Poise). With one position it reads **until it is under…**, the average of its last 15 min. |
| **until it has fallen…** | amplitude has fallen that many degrees (70° to start with) below its full-wind figure, read from visits in the same positions within 2 h of Start Plan. A row says so if no step before it visits a position in time, and Start Plan is greyed. |
| **until Steady** | two half-hour stretches of whole rounds agree: amplitude moving no more than 10° an hour and rate no more than 2 s/d an hour. A pause starts the count again. |
| **until it stops** | the watch stops (10 min with no beat). Steps after it never start, and say so. |
| **until Continue…** | you press **Continue**. The note you type ("Note the dial time") shows on the pane and the status bar while it waits, and the watch keeps cycling. A run is one wind: don't wind the watch until the plan ends. |

A Cycle that waits on its visits says how it stands, on the pane and the
status bar: "Step 4 waits: the verticals average 196°, Poise starts at
190°". If the watch stops before its Until is met, the plan ends, the
row saying when: "Stopped at 41.2 h, before the verticals averaged
190°".

A plan kept by an earlier version opens as it was: a Hold a Position
step becomes a Cycle of that position, and a Run Down a Cycle until it
stops. Its steps run with the app's Settle and Each Position until you
change them on its card. Steps that followed the Positions Test's
positions are given those it has the first time the plan opens, and a
Cycle kept at Current Position Only asks for its positions before the plan
can start.

## Running a Plan

1. Pick the watch in the Watches view and press **Test Plan** under
   **New Take** (with several stations, pick the one with the stand), or
   show the Test Plan pane and press **New Test**. Pick the plan in the
   pane's **Plan** menu.
2. Wind the watch fully and put it in the stand's clamp.
3. Press **Start Plan** on the Listen card. The watch counts as fully
   wound from that moment.
4. Each step runs in turn: the stand turns the watch for each test and
   hold, as in [chapter 20](20-positions-test.md#on-a-motorised-stand).
   A 24 Hours After step waits for its time, with no take being made.
   A Cycle until Continue waits for **Continue**, on the pane or the
   status bar.
5. Each step keeps its own take in the watch. The watch's folder also
   keeps a record of the run: when each step began and ended (a step Stop Plan ended has only the run's stop time), and which
   take it kept.
   In the Watches view, the run's takes sit under one row: when the
   plan started, how many steps are done and the plan's name. Click the
   row to pick it and show them; click it again to hide them.
   A Cycle's Power Reserve counts from the plan's wind, not from its own
   first beat: a Cycle that began 24 h after Start Plan and stopped 17 h
   later reads a power reserve of 41 h.

- **Start Plan** is greyed, the line under the plan's title and its hover
  saying why, with no plan kept, no stand picked
  for the station, a 24 Hours After step with no Full Wind step before
  it, a Cycle until it has fallen with no visit to its position within
  2 h of the wind before it, a step with no positions picked, a stand that isn't set up yet
  ([chapter 3c](03c-motorised-stand.md)), or no watch picked.
- **Stop Plan…** on the Listen card ends the plan after asking, with
  **Keep Measuring** the default (**Keep Waiting** while a step waits).
  The step under way ends and its take is kept, with every take before
  it; no more steps start.
- **If the stand moves during a Cycle's visit**, that visit is left out,
  the Cycle goes on to its next position, and the step's row says so:
  "Left out a Dial Down visit: the stand moved during it". Two in a row,
  or a stand that can't be read, end the stand's turns: a Cycle **until
  the watch stops** goes on without them, and any other stops the plan.
- **The plan stops on its own**, saying why, when the stand can't turn
  the watch, the input stops or the recording fails, a Cycle reaches 80 h
  before its Until is met, or a 24 Hours After step has no Full Wind
  Positions Test from this run to compare with. The takes made so far
  are kept and no more steps start.
- **The Position card and New Test are greyed** until the plan ends or
  you stop it: the plan sets the position and starts the tests.
- **Keep the app open** until the plan ends: the plan runs only while
  the app does. The window can be minimised or behind another. With
  **Keep Awake** on, the computer stays awake until the plan ends, while
  a step waits for its time too.
- **Quit asks first** while a plan runs on any station, the same question
  as **Stop Plan…**. **Stop Plan** ends the plan and then closes the app.
- **If the app stops while a plan runs** (the computer loses power, or
  the app crashes), the plan can't be taken up again. The
  next launch ends it where it got to, as Stop Plan would have: every
  take made so far is kept, the take under way too (a Cycle's with each
  position it had reached), and the plan's row
  says how far it got, for example "Stopped · 2 of 5 steps done". Hold
  the pointer over the row to see when the step it reached stopped, for
  example "Stopped 03:00 · 41:00".
  The time is when the plan was last heard running. A second copy of the
  app, opened while the first has the Watches folder, leaves the plan
  alone, and so does it once the first closes: the next start ends the plan.

## Reading the Whole Run

Once a plan has ended (the watch stopped, the plan finished, or Stop Plan
was pressed) with two or more Cycle steps that kept a take, those takes
can be read as one run-down, from the wind to the stop. In the Watches
view, click the plan's row, then **Open** at the right of the Takes title,
or double-click the row. This works on any earlier run too. Right after
the plan ends, **Open Run-Down** under its rows in the Test Plan pane does
the same.

Only the Cycle steps are joined. Positions Tests and Dynamic Poises stay
tests of their own: open each one's take to read it.

- The **Power Reserve** pane comes into view and says "Reading the
  run-down of Morning Check…" until the takes are read, then "Run-down
  of Morning Check: 3 takes, 41 h 12 min from the wind". Each Cycle's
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

Opening another take, or setting up a new test or plan, puts the panes
back on the take.

## What It Can't Tell You

A plan only runs tests one after another. Each step's results are those
of its own test, read in its own pane; the run-down adds only the hours
from the wind and the isochronism over the takes together.

---

Previous: [Complication Test](20c-complication-test.md) ·
Next: [Power Reserve Test](21-power-reserve-test.md)
