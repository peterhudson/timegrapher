# 20d. Test Plans

![The Test Plan pane with a plan of four steps set up on a clear Bench, before Start Plan, marks 1 to 7](images/test-plan.png)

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
| 1 | **Plan** | Picks the plan, from the plans kept on this computer. **New Plan…** makes one. | Plans are kept for the whole app, so one plan runs on any watch. |
| 2 | **Edit Steps…** | Opens the plan in the Edit Plan sheet (below). | To change its name or its steps. |
| 3 | **New Test** | Sets the plan up on a clear Bench and starts nothing. **Cancel Test** takes its place until the plan starts. | To get ready: then press **Start Plan**. |
| 4 | **?** | What the pane shows, in short. | |

## The Steps

| Mark | Part | What it shows |
| --- | --- | --- |
| 5 | The title line | The plan's name and how many steps it has, and before the start what to do: "Wind the watch fully, put it in the clamp, then Start Plan on the Listen card." |
| 6 | A step's row | Its number, its kind and setting, and at the right where it stands: "Done 10:41 · 1:12:30", "12:05 of 2:00:00", "After step 1", "Due 24 h after winding", "Not run", or "Stopped 23:39 · 0:13" for a step Stop Plan ended. **✓** marks a step done, **▶** the one under way. |
| 7 | **Start Plan** | On the Listen card once a plan is set up, in Listen's place. Greyed here, because no watch is picked. |

## Making a Plan

**New Plan…** in the Plan menu opens a sheet titled **New Plan**, with
one step, a Full Wind Positions Test. **Edit Steps…** opens the same
sheet for the plan picked, titled **Edit Plan**.

- **Name:** the plan's name, as the Plan menu lists it. Two plans can't
  share a name.
- **Add Step** adds a step at the end; **↑** and **↓** move a step;
  **Remove** takes it out.
- **Save Plan** keeps it. **Cancel** leaves the plan as it was.

| Step | Its setting | What it does |
| --- | --- | --- |
| **Positions Test** | **Full Wind** or **24 Hours After** | A Positions Test ([chapter 20](20-positions-test.md)) with the Positions Test pane's own Settle and Each Position. A 24 Hours After step waits until 24 hours after Start Plan, and needs a Full Wind step before it in the plan to compare with. |
| **Dynamic Poise** | **8**, **12** or **16** stops | A Dynamic Poise Test ([chapter 20b](20b-dynamic-poise-test.md)). |
| **Cycle** | Its positions: **Current Position Only**, one of the six, **Cycle DU DD CD CL CU CR** or **Cycle the Positions Test's List**; and how long: **for 1 h**, **2 h**, **4 h**, **8 h**, **12 h**, **until 24 h after winding** or **until it stops** | In one position for a time, the stand turns the watch there and the app listens for that long. Otherwise a Power Reserve Test ([chapter 21](21-power-reserve-test.md)): the stand turns the watch through the positions in turn, one Settle and Each Position in each, only while the watch is heard. Until it stops, it listens until the watch stops, and steps after it never start. |

A Dynamic Poise step runs its own 8, 12 or 16 stops, and sets the
Dynamic Poise pane's **Stops** to them as it runs.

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
5. Each step keeps its own take in the watch. The watch's folder also
   keeps a record of the run: when each step began and ended (a step Stop Plan ended has only the run's stop time), and which
   take it kept.
   In the Watches view, the run's takes sit under one row: when the
   plan started, how many steps are done and the plan's name. Click the
   row to show or hide them.

- **Start Plan** is greyed, its hover saying why, with no stand picked
  for the station, a 24 Hours After step with no Full Wind step before
  it, a Cycle through My List with no
  named position, a stand that isn't set up yet or
  was taught position by position (a taught stand doesn't turn the
  watch in a test yet, [chapter 3c](03c-motorised-stand.md)), or no
  watch picked.
- **Stop Plan…** on the Listen card ends the plan after asking, with
  **Keep Measuring** the default (**Keep Waiting** while a step waits).
  The step under way ends and its take is kept, with every take before
  it; no more steps start.
- **The plan stops on its own**, saying why, when the stand can't turn
  the watch, the input stops, or a 24 Hours After step has no Full Wind
  Positions Test from this run to compare with. The takes made so far
  are kept.
- **Keep the app open** until the plan ends: the plan runs only while
  the app does.
- **If the app stops while a plan runs** (the computer loses power, or
  the app is closed or crashes), the plan can't be taken up again. The
  next launch ends it where it got to, as Stop Plan would have: every
  take made so far is kept, the take under way too, and the plan's row
  says how far it got, for example "Stopped · 2 of 5 steps done". Hold
  the pointer over the row to see when the step it reached stopped, for
  example "Stopped 03:00 · 41:00".
  The time is when the plan was last heard running. A second copy of the
  app, opened while the first has the Watches folder, leaves the plan
  alone.

## What It Can't Tell You

A plan only runs tests one after another. Each step's results are those
of its own test, read in its own pane, and the plan adds no figure of its
own.

---

Previous: [Complication Test](20c-complication-test.md) ·
Next: [Power Reserve Test](21-power-reserve-test.md)
