# 21. Power Reserve Test

![Power Reserve filled from a 60-hour take that ran until the watch stopped, the Paper Strip above, marks 1 to 13](images/power-reserve.png)

**What it shows:** how long the watch runs from full wind until it stops,
in one position, and how its rate, amplitude and beat error change hour
by hour on the way.

**Why you'd use it:** the power reserve is how long a full wind lasts.
A watch that stops well short of its calibre's figure, or whose amplitude
falls away early, can point to the mainspring, its lubrication or the
barrel. The hour table also shows how the rate moves as the mainspring
lets down, the same thing Isochronism (chapter 19) reads by amplitude.

The Power Reserve pane is a hidden tab beside the Positions Test, its
icon a fuel gauge near empty, under **Tests** in the icon bar and the
View menu.

## The Toolbar

| Mark | Control | What it does | Why you'd use it |
| --- | --- | --- | --- |
| 1 | **Series** (four icons) | Turns each chart on or off: Rate, Amplitude, Beat Error, Temperature. The charts left on share the room; with all of them off, the table stands alone. Temperature is greyed when no hour has enough of it logged. | To give one chart the whole height, or the table the whole pane. |
| 2 | **Hide Outliers** | Scales each chart to the run. Hours far off it, such as the last ones before the watch stops, are marked at the chart's edge with a bar and an arrow, and that chart's title row counts them: "Off the scale: 1 h". The table keeps every figure. On unless switched off; greyed when no hour is far off the rest ("No hour here is far off the rest"). | Off, to see every hour on the scale, though a few wild ones can flatten the rest. |
| 3 | The position | "Runs in Dial Up (DU), set on the Current Position card". The test runs in the position on that card; the pane has no position setting of its own. With no position known yet it reads "Runs in the position set on the Current Position card"; while a test runs, "Runs in Dial Up (DU)". | Set the position on the card before you start. |
| 4 | **Keep Sound** or **Analysis Only** | Keep Sound keeps the run's sound in the take. Analysis Only keeps its analysis alone and never writes the sound, as if Keep Analysis Only had been used (chapter 23): tens of MB (megabytes), which every pane still reads, but which can't be measured again. Fixed while a test runs. | A run of 40 hours or more is a large file. Before a test, hover the line in the empty pane for the space free against the most an 80-hour run writes: 0.35 GB (gigabytes) an hour at 48 kHz, 16-bit. With too little room for that, a warning says so. |
| 5 | **New Test** | Sets the test up on a clear Bench and starts nothing; **Start Test** on the Listen card starts it. **Cancel Test** then takes its place. | To start a run. |
| 6 | **Save as CSV…** | Saves the watch, the run and the hour table, with a "Beat error from" column, a "BE Angle (deg)" column and, where it was logged, a "Temperature (°C)" column. | For a spreadsheet or a service record. |
| 7 | **Copy** | The same, on the clipboard, with tabs between the columns. | To paste into a note or a message. This pane has no **Export…** or **Save as Text…**. |
| 8 | **i** (Info) | Opens the Info panel: the run in full ("No beat heard since 17 Nov 22:42" when it ended that way), where the take is kept, the beats' pauses, and what grey means in the table. | For the whole story behind the title's short form. |

## On a Motorised Stand

With a stand on the station, mark 3 is a **Positions** button instead of
the line naming the card's position:

- **Current Position Only (DU)**: the run in the one position on the
  card, as without a stand. The default.
- **Dial Up/Down**, **4 Verticals**, **6 Positions**, **10 Positions**,
  or any of the ten boxes you tick: the stand turns the watch through
  those positions in turn, round and round, until it stops. The line
  under the boxes gives the order, which is always the same.

A cycled run starts once the stand has turned the watch to the first
position. Each visit is the Positions Test's one Settle and Each
Position. The stand turns the watch on only while it is heard, so a turn
never shakes a just-stopped watch back to life; after 30 s with no beat
it holds the position, and the run ends as any run does. When the app
loses sound (the computer slept, say), the visit runs that much longer, so
it still measures its whole time. The stand's
motors are off between moves. The Current Position card shows where the
stand last held the watch, and the Info panel says the positions it turns
through, in your Position Names, and, once the watch stops, the position
it stopped in.

The stand is read as each visit's Settle ends and again as the visit
ends. If it moved during a visit, or a turn didn't end where it should,
that visit is left out of the figures, the status bar says so, and the
stand turns the watch to the next position. If that turn fails too, or the
stand can't be read, it turns no more: the run goes on with the
watch where the stand left it, in no named position. Isochronism
(chapter 19) then draws one curve and one walk for each position.

## Running a Test

1. Wind the watch fully, set it to a minute marker so you can also see
   how far it has gained or lost, and set its position on the Current
   Position card.

   Dial Up is a good choice for a test in one position, as it keeps
   poise out of the figures: "The testing should preferably be done in
   the dial up position to eliminate poise errors as much as possible"
   ([Kleinlein, _Rules and Practice for Adjusting Watches_, 1920](https://archive.org/details/rulespracticefor00klei), p. 14).
2. **New Test**, then **Start Test** on the Listen card. A new session
   starts in that position, and the watch's **Wind** on the Listen card is
   set to fully wound now ([chapter 5](05-the-readings-cards.md)). From the Watches view, **Power Reserve
   Test** under New Take does the same; with several stations it first
   asks **Which station?** ([chapter 22](22-watches-view.md#several-stations)).
3. Leave it. While the test runs, the computer is kept awake whatever Keep Awake is set to (if the system refuses, Settings > General says so under Keep Awake), and the position can't change. Closing the lid, or choosing Sleep from a menu, still stops the computer. The pane shows
   the run time from the first beat heard, how the beats stand, and the
   stops on the way, with the hours so far.
4. The test ends by itself when the watch stops. **Stop Test…** on the
   Listen card ends it early, after asking, with **Keep Measuring** the
   default. The run so far is kept, and its run time then says it was
   stopped by hand. **Quit** asks the same question first.

**There is no pause.** Listening can't be paused and carried on during this
test, and a run that has ended can't be continued: a new test needs a new
full wind.

**A run stopped by hand is not a power reserve.** The watch was still
running, so the time only says how long it was heard.

**When no beat is heard:** the run ends at the last beat heard
before 10 minutes with none. A stopped watch and a pickup that slipped
sound the same, so the pane says only what it heard: "No beat heard
since 17 Nov 22:42", the last beat's time in this computer's time
zone. Noise loud enough to hide the watch, a fan's say, doesn't count
towards the 10 minutes, so the run goes on under it. A beat counts when it matches the watch's
sound with a quality over 0.4, in a run of at least eight such beats each
within one and a half beats of the last, so a lone click is not the
watch. With only the Tick or only the Tock heard, eight of those in a row,
evenly spaced, count too. Beats that come back sooner join the run, and each silence of 30 s
or more inside it is counted as a stop on the way, unless beats under
that quality show that the watch ticked on, in step, through it. Time under
noise loud enough to hide the watch isn't counted there either. Time the app lost the
sound for is no silence, nor is a stretch you mask in a long take read as
a run: to keep such a run's stop, leave 10 minutes of its silence unmasked. A run still going at
80 hours ends there.

The take is kept in the watch's history, named by its local start time
and "Power Reserve". The Watches view lists it as "Power Reserve 46 h
12 min", adding how it ended when the watch didn't stop it: "Stopped by
hand while the watch still ran", or "Reached the 80 h limit while the
watch still ran". If no beat was heard for the last 30 s or more, it says
that instead: "Stopped by hand, with no beat heard for the last 4 min 05 s".
If the recording itself fails, for example on a full
disk, the run ends there and reads "at least": "Power Reserve at least
2 h 01 min · The recording was cut off while the watch still ran". Its hours
so far are kept in the take, and the take keeps its sound even with
Analysis Only picked.

With Analysis Only, Quit asks about the test first, whichever tab is on
show: **Save** ends it and keeps its take.

The analysis is kept on the disk every 10 minutes as the test runs. If
the app stops before the test ends (a crash or a power cut), the next
start offers the run back: "An unsaved Power Reserve Test
was found (Analysis Only)". **Open** reads it up to the last 10 minutes
kept, and the run reads "at least", since the watch may have run on
after that, unless the watch's stop was already heard by then. The
notice says how much was recorded; the run, from the first beat heard
to the last, is no longer. **Move To…** puts it in a folder of your
own. Once kept in a watch it is a take like any other, its Info panel
saying that its beats and readings are kept without sound.

The beat rate can't be changed while an Analysis Only test runs, nor in
its take afterwards: with no sound to read again, the take is read at the
beat rate the test started with. If that is wrong, stop the test, press
**New Test**, set the beat rate and start it.

## The Results

| Mark | Part | What it shows |
| --- | --- | --- |
| 9 | The title | The run time in true time (through the sound card's measured clock) and how it ended, in short: "Ran 41 h 12 min · No beat heard". When the beats stopped and came back on the way, it adds how many times: "· Restarted 2 times". In a later step of a test plan the time counts from the plan's full wind, and says so: "Ran 41 h 12 min from the wind · No beat heard". The position is in the toolbar, and the run in full in the Info panel (mark 8). |
| 10 | The rate | The rate against hours since the first beat: a step for each hour, an ended run's last part hour included, with a shaded band for the hour's ± where it has one. An hour whose figure can't be given leaves a gap, in this chart and the two below, and a dash in the table. Hover a step, or an off-scale hour's mark, for its figure. |
| 11 | The amplitude | The amplitude against the same hours. |
| 12 | The beat error | The beat error (ms) against the same hours. A figure grey in the table (below) is a grey step in its chart. |
| 13 | The hour table | Each hour: its rate (s/d), median amplitude (°), beat error (ms) from the unlock, its BE Angle (°), and how much of the hour its whole 10 s readings cover (Read %). The last hour is as long as is left. In a run a stand turns through several positions, each hour is the mean of the positions, read over whole rounds; an hour with no whole round shows dashes. When one round takes an hour or more, each row is one whole round instead (below). |

**Long rounds.** A stand that holds the watch 20 minutes in each of six
positions takes about two hours for one round. The table then has a row, and
the charts a step, for each whole round over the time it took: "0.0–2.1 h",
"2.1–4.2 h" and so on, each the mean of all six positions. **Settle** and
**Each Position** set how much time each row covers: with 1 minute to settle
and 20 minutes in each of ten positions, a row is about 3.5 hours. Time that
isn't a whole round, as at the end of the run or after a pause, is a row such
as "6.4–7.8 h · part round". It shows dashes, because a mean of only some of the
positions couldn't be compared with the rest. While the test runs, the round
under way is that row. A run saved by an earlier version is read again this
way when you open it, and nothing is written into the take.

**BE Angle** is the hour's beat error as an angle of the balance's
swing: amplitude × π × beat rate / 7200 × beat error. The beat error in
ms grows as the amplitude falls, even when nothing in the escapement has
moved, because the balance passes its centre more slowly; the angle
stays the same. In the picture the beat error grows from 0.40 ms in the
first hour to 0.57 ms in the 53–54 h hour while the BE Angle falls only
from 1.3° to 1.1°: the angle moves far less than the ms, so most of the
growth is the amplitude, not the escapement. The angle rests on the
lift angle through the amplitude, so a lift angle 7% off makes it 7%
off; the ms does not. It is grey where its beat error or amplitude is,
and a dash where there is no amplitude. [M5](m5-beat-error.md) says
more.

![A made-up run of 4.5 hours with the temperature logged, but for 18 minutes of its third hour](images/power-reserve-temperature.png)

**Temperature.** When a USB temperature sensor logged the run
([chapter 5](05-the-readings-cards.md#temperature)), a fourth chart under
the beat error shows the temperature against the same hours, and the table
has a **Temp.** (°C) column before Read. Each hour's figure is the mean of
what was logged in it. It needs nine tenths of the hour logged; with less,
or with none, the table shows a dash and the chart a gap. Masking a stretch
of sound takes nothing away from it. The chart's scale always covers at
least 2 °C. Use it to see whether the rate moved as the room did: no
reading is corrected for temperature. When no hour has enough logged there is
no chart and no column. A temperature typed in is one value for the whole take, so
it isn't in the hours.

**Gaps and dashes.** A rate or an amplitude read from under a tenth of the
hour's windows isn't given at all: the cell shows a dash, and its chart
leaves that hour out. A few windows are too few to stand for an hour; the
figure they give can be far from the truth. It is normal in the last hours,
as the beats grow faint. A gap doesn't mean the watch stopped: the title
says when it did.

**Grey** in the table marks a figure that stands on less than the rest, and
the Info panel says what each kind of grey means. A beat error from the drop, where the
unlock isn't found or its two sides disagree (M5), or whose source wasn't recorded, is grey, and its hover names its
source. An amplitude or beat error read from under 60%
of the hour's 2 s windows, or a rate from under 60% of its 10 s windows, is
grey too, and its hover says how many
("read from 459 of 1798 windows"). A figure grey in the table is a grey step in its chart too.

**A beat error from the drop can be wrong late in a long run.** One hour
can read far from the hours beside it though the watch did nothing, as the
56–57 h hour does in the picture [below](#from-a-long-take). Weigh one grey
hour against its neighbours, not alone.

Scrolled down, the table's titles stay at the top.

While a test runs, about once a minute the hour in progress is measured
again, and it shows as a finished run's last would: a part hour labelled
"2–2.4 h", its hover giving the exact time, "A part hour: 26:28 past
2 h". The
charts start from the first whole hour.

## From a Long Take

A take that isn't a Power Reserve Test, in one position, with six hours
or more from its first beat to its last, fills the pane the same way, as
in the picture: one opened whole, or a Quick Listen still listening,
whose run so far is read again once a minute while the pane is shown and
says "Still listening, no stop found yet" until listening stops. Its wind
at the start isn't known, so its run is never called a power reserve: a grey chip
under the title reads "From a long take, not a Power Reserve Test", and
the title reads "Ran at least …" when the watch was still running at the
take's end. The Info panel says it in full: "Ran 59 h 46 min in … from
the take's start". Nothing is written into the take.

**In the picture** is a Dandong 3235, fully wound, left dial up on the
stand and recorded until it stopped: "Ran 59 h 46 min · No beat heard".
The Paper Strip above it shows the whole take, the amplitude line falling
to the right. Hour by hour, the amplitude falls from 253° in the first hour
to about 210° at 42 hours, then faster, to 121° in the 56–57 h
hour: the steady fall and the late drop of a mainspring letting down. The
last two steps of the amplitude chart are grey; the table's
last hours, below, say why. Three hours' beat errors are off the scale of
the others, so arrows at the chart's edges mark them: 0.14 ms in the
56–57 h hour, 0.88 ms in the 58–59 h hour and 1.90 ms in the last part
hour. The rate is −50 s/d in the first hour,
between −65 and −73 s/d from then to 15 hours, about −103 s/d at
42 hours, then climbs to about −35 s/d from 51 to 54 hours, and falls to
−144 s/d in the last part hour. So this watch's rate moves by about 70 s/d over its reserve: what it
keeps on the wrist depends on how far down it is allowed to run.

![The hour table scrolled to the run's last hours, marks 1 to 3](images/power-reserve-end.png)

| Mark | Part | What it shows |
| --- | --- | --- |
| 1 | **i** (Info) | The Info panel says what grey means in each column. |
| 2 | A grey beat error | Timed from the drop, or read from under 60% of the hour's windows; the hover says which. The BE Angle beside it is grey too. |
| 3 | A grey amplitude | Read from under 60% of the hour's windows; the hover gives the count. |

**Scrolled to its end,** the same table shows the watch's last hours.
The amplitude falls from 179° in the 50–51 h hour to 85° in the last. As
the beats grow faint, the unlock that the amplitude and the beat error
are timed from is found in fewer of the hour's windows: the beat error
is grey from 54 hours, and the amplitude from 58. The dip to 0.14 ms in
the 56–57 h hour is a misreading, not the watch: for a few minutes the app
timed one side on a sound before the drop. Without them the hour reads
0.47 ms. The wide band on the amplitude chart there comes from the same
minutes. The rate, timed from the whole beat, is still read: −55.9 s/d in the 58–59 h hour, then
−144.1 s/d in the last part hour as the watch stops.

## What the App Says

The title gives how a run ended in a few words, and the Info panel in full.

| The app says | What it means | What to do |
| --- | --- | --- |
| "Waiting for the first beats" | The test has started, but no beat of a watch has been heard yet. The run starts at the first. | If it stays, check the microphone, its level and the beat rate. |
| "No beat for 4:05" | While running: nothing heard for that long. At 10 minutes the run ends at the last beat heard. | If the watch still runs, put it back on the pickup within the 10 minutes and the run goes on. |
| "No beat heard" | The run ended: 10 minutes passed with no beat. This is how a run to the watch's stop ends. | Nothing: the run time is the power reserve, if the watch was fully wound. |
| "No beat heard, with noise" | The run ended with no beat heard, after noise loud enough to hide the watch, a fan's say. The watch may have run on under it, so the time is "at least". | For the full power reserve, test again somewhere quiet. |
| "Restarted once", "Restarted 2 times" | The beats stopped for 30 s or more and came back, so the run went on. | See **Stops on the way** in [What to Look For](#what-to-look-for). |
| "Stopped by hand" | You pressed Stop Test. | The watch may have run longer. |
| "Ended by its test plan" | The plan it was a step of ended it before the watch stopped. | See [chapter 20d](20d-test-plans.md). |
| "Reached the 80 h limit" | The longest run the app records. | The watch ran at least that long. |
| "Take ended" | The recording ended while the watch still ran. | The watch may have run longer. |
| "Still listening" | A take under way that isn't a Power Reserve Test, with no stop found yet. | Wait, or stop when you like. |
| "Recording cut off" | The take couldn't be written, for example on a full disk, or the app stopped before it was saved. | Free some space, then run again. The hours so far are kept. |
| "Input failed" | The microphone was unplugged, or no sound arrived, for 10 min. | Check its cable and Settings, then run again. |
| "Ended early" | The app heard a stop while listening that the saved sound doesn't show, so it isn't called one. | Read the run time as "at least". |
| "Stand couldn't turn back" | The stand couldn't turn the watch back after Set Up, so the test ended. | Put right what the Stand pane says, then run again. |
| "No sound is arriving from this input. The test carries on, and ends if none comes for 10 min." | The sound stopped coming, which is not the same as silence. | Check the cable at once: the run goes on if the sound comes back. |
| "This microphone was unplugged, or the computer took it away. The test carries on, and ends if it isn't back in 10 min." | The computer no longer has the microphone. | Plug it back into the same port: the run goes on. |
| "No run · Stopped by hand" | The title of a test that ended with no run to time; the words after the dot say how it ended. The Info panel says "No power reserve run: the sound couldn't be read as a watch's". There was only noise, or the watch beats at another rate than the one set, or it was heard for too short a time. | Check the microphone and the beat rate, then run again. |
| "Only 12.4 GB free where the take is kept: a long run could fill the disk." | A run to the 80-hour limit would need more. A shorter one may still fit. | Free some space, or pick **Analysis Only**. |
| "An Analysis Only test keeps the beat rate it started with. Stop the test, press New Test, set the beat rate and start it." | Why the beat rate can't be changed. | As it says. |
| "A Power Reserve Test can't keep its take: …" | The Watches folder can't be written, so the test didn't start. The words after say why. | Put that right, then start again. |
| "No Regular Beat" across an hour's row | Beats were heard, but too unevenly to be a watch's regular beat, as in the last hour of some run-downs. | Normal at the end. Earlier, look for noise. |
| "Heard, but too little of this hour held together to read a rate, amplitude or beat error." | A dash's hover: beats were there, in pieces too short to read. | Normal in the last hour. Earlier, look for noise. |
| "It works on one take at a time: open one of the run-down's takes" | Why **Save as CSV…** and **Copy** are greyed with several takes shown together as one run-down. | Open one take. |
| "The stand stopped turning the watch", then "The run goes on with the watch where the stand left it, in no named position." | The stand failed part way through a run in several positions. The run time is still good. | Leave it to finish, or press Stop Test. |

## What to Look For

| What you see | What it can mean |
| --- | --- |
| A run well short of the calibre's power reserve | The mainspring, its lubrication, the barrel, or a wind that wasn't full. |
| The amplitude falling steadily, then faster near the end | The mainspring letting down; the last hours have the least power. |
| The rate moving as the amplitude falls | The watch's isochronism (chapter 19). |
| Stops on the way | Silences of 30 s or more in which the watch wasn't heard ticking on: the watch stopping and starting, or its pickup slipping. |
| A low Read % in an hour | Little of that hour could be read: noise, or a weak sound late in the run. |

**Good practice:** compare the run with the maker's figure for the
calibre first. Without one, Witschi gives a yardstick: "Standard
watches (single barrel) 38 – 48 hours" ([Witschi 2025](https://www.witschi.com/wp-content/uploads/firmwares/8Z1UtLGf/20251118_witschi_testing-methods-for-mechanical-watches_en.pdf), p. 34), longer for
movements built for it.

## What It Can't Tell You

- **The cause** of a short reserve. The run time and the amplitude say how
  it ran down, not why.
- **The calibre's rated reserve.** Compare with the maker's figure; the
  app gives what this watch did.
- **Other positions**, from a run with Current Position Only. A Positions
  Test (chapter 20) compares them.
- **A wind it didn't see.** A run from a long take starts wherever the
  take started, not at full wind.

---

Previous: [Test Plans](20d-test-plans.md) ·
Next: [The Watches View](22-watches-view.md)
