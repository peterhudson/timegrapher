# Desktop app

The desktop app (**Open Timegrapher** in the downloads, `timegrapher-app` when
built from source) is the live timegrapher screen: put the watch on the
microphone and it shows the paper-strip trace with rate, amplitude and beat
error, the way a bench timegrapher does. A recording, or a folder of
segments, opens analysed all at once to look back through.

```sh
cargo run --release -p timegrapher-app             # live from a microphone
cargo run --release -p timegrapher-app -- rec.flac  # analyse a recording
```

On Linux, building it needs the ALSA headers (`sudo apt install libasound2-dev`).

The app's look and behaviour are set by the [Design Guide](../developer/design/design-guide.md),
and how its parts fit together by [App Structure](../developer/design/app-structure.md).
Where today's app differs from them, the app changes.

## The screen

The row under the menus holds the tabs: **Watches**, then a tab for each
station's bench (every station always has its tab, from the start and
as soon as a station is added), named for its station (Station 1, or the name given in
Settings › Stations), then **+**. A station's tab shows its icon in its
colour before its name, and the tab on show is tinted that colour. Each
station's colour is picked in Settings › Stations (seven, named for
electrical tape (no green, the listening dot's colour), so a stand can
wear its tab's); a new station takes the first no station has, and a
station kept as green by an earlier build takes it at launch. Its icon is a mic stand with servos once a servo
stand is paired, else a cradle mic. A bench
listening or playing a recording has a dot before its icon; its hover
says what it listens to. A bench is
the take on its microphone or opened: the readings cards and the panes.
Watches is your watches and their takes (below). The app always opens on
the first station's bench. Ctrl+1 and Ctrl+2 (Cmd+1 and Cmd+2 on a Mac)
show the bench on show and Watches. Switching tabs never stops, pauses or
saves a take, and the status bar shows the take's state in every tab.
Open on a take, or starting Listen or a test from a watch, goes to the
bench.

**+** (hover: "Add a station on a free microphone, or open a take in a
tab of its own.") lists three groups, a separator between each:

1. The microphones no station has. Picking one adds a station on it and
   shows its tab. A microphone a station has isn't listed; with none
   free, one dim line says "Every microphone has a station".
2. **Open a Take** › your watches in the Watches list's order, then a
   separator and **Unsorted Takes**. Each is a menu of its takes, newest
   first, at most 10, each by its start and position as the Watches list
   words them ("2026-12-17 09:02 · DU"); one being recorded has
   "Recording" at its right, and picking it shows its station's tab. Then
   a separator and **Show All in Watches**, which shows that watch in
   Watches as picking it in the list does. A watch with no takes is
   greyed, its hover "No takes yet". With no Watches folder, Open a Take
   is greyed.
3. **Open a Take From a Folder…**: the same dialog as before, starting in
   the Watches folder.

In a narrow window the tab names are cut, keeping their last word and
at least four letters before it ("Stat… 2"; the hover names the station
in full; a take's date and time stay together, "41mm Dat… 2026-12-23
09.54", and only where that is too wide for the tab on show does it read
"… 09.54", or "… 12-23" for a date alone), and tabs past the room are listed first in **+**, which then shows how many ("+ 2"); the tab on
show always stays on the row.

A take opened, from **+**, Watches or the File menu, dropped on the window
or given on the command line, always opens in a tab of its own, and the stations are left as they are (#4685); only sound found
unsaved after a crash opens on the tab of the station that recorded it.
A take's tab belongs to no station
and never listens: Listen, the tests' New Take and Quick Listen are
greyed or say so there, and the microphone setup waits for a station's
tab. Opening a take some tab already shows, or records into, goes to
that tab, however it is opened. So does opening a recording in that take,
or the folder of a recording a tab shows; the status line then says which
the tab has. A take can't be open twice, so no tab saves its masks and
positions over another's. A watch clicked in Watches while a take's tab
shows opens that watch's page and leaves the tab and its take (#3454).
A take's tab shows **×** on hover; closing it keeps nothing
for a station. Take tabs are not reopened at the next start.

A take's tab is named for its watch (#4758). Where two or more open takes
are of one watch, or of watches of one name, each adds its date ("Datejust · 2026-12-23"), and where
they share the date too, its time ("Datejust · 2026-12-23 09.54"). The
tab says the take's own name instead when the take has no watch, when its
name holds no date where one is needed, or when two were begun in the
same minute. The name follows a watch renamed or another one picked. An
opened run of a plan keeps the plan's name.

While a take opens, its tab shows a small ring where the × goes, filling
clockwise with the part of its sound read, or a short piece going round
once all of it is read, or where its length isn't known. The × takes the
ring's place under the pointer. A tab listed in **+** shows the ring
before its name. The tab's hover says how far it is and about how long is
left ("Opening 2026-12-23 09.54: 43%, about 5:10 to go."), and the bar on the Paper
Strip and in the status bar moves a short piece back and forth while the
quiet parts are still checked for another watch.

A station's tab has no **×**: it goes only with its station, by Remove
Station in Settings › Stations. Where that tab is listening, Remove
Station asks first what closing it does with its sound; where it holds
sound or changes not saved, it asks to save. Cancel keeps the station
and its tab.

Along the very top, the menu bar. **File**: Open Recording… (Ctrl+O, or
Cmd+O on a Mac), Open Folder…, Save… (Save, with no "…", when the take goes
into the watch picked or Unsorted with no question) or Save Again (Ctrl+S), Save As…
(Ctrl+Shift+S), Save Analysis Only…, New Session and Quit (Ctrl+Q).
**Edit**: Remove All Masks… (asks first), Settings… (Ctrl+, or Cmd+, on a Mac). **View**: **Bench** (Ctrl+1)
and **Watches** (Ctrl+2); then ticks for **Readings**, **Compact
Readings** (below), the Paper Strip, the Tick Tock Profile, the Scope, Notes and the Stand,
an **Analysis** submenu with a tick for each Analysis pane, ticks for
**Positions Test**, **Dynamic Poise**, **Complication** and **Power Reserve**, and Reset Panes. All but
Bench and Watches are dimmed in Watches, as the panes are the Bench's.
**Watches**: **New Watch…**, **Find in Watches…**, which shows the
Watches view's list with its search ready to type in. Going back to
Quick Listen is **No Watch (Quick Listen)** on the Calibre card's title
(below). **Help**: Check for
Updates…, Report a Problem… and, on Linux, **Add to Applications Menu**,
which puts the app
and its icon (a black dial with red lines) in the desktop's menu, so the
window shows that icon too (it writes `timegrapher.desktop` and the icon
under `~/.local/share`, pointing at the program running now). Beside the
menus, on the Bench, one icon for each pane that shows or hides it (resting the pointer
on an icon names its pane), and a gear at the end that opens Settings.
In Watches the pane icons hide and leave their room, so the gear stays
exactly where it is on the Bench.
The icons come in groups: the core panes first (the Paper
Strip, the Tick Tock Profile, the Scope, Notes and the Stand, its icon greyed
with "Only for a station with a servo stand" on a station with none,
#3336; left off the bar at a window width where, with it there, any
tab on show would read less than its whole name or a tab would move
into **+** (#3354), decided the same
whichever tab is on show, and then reached from View; Notes is left off by the
same rule before the Stand, and where it would fold a group, #4832),
which never fold, then **Analysis** (Charts,
Distributions, the Steadiness views and Isochronism) and **Tests** (the Positions Test, Dynamic Poise, the Complication Test and the Power Reserve Test), each
under its name. The window is never smaller than 800 by 600 points, so
the panes' toolbars and Settings always have room. Where the window is too narrow for every icon, the
largest groups fold into a menu under their name, until the rest fit.
A folded group's name shows no count, so opening a pane never shifts the
bar; its menu ticks the panes that show (#3362).
Each icon is a small picture with a pun on
its pane: a pole dancer for the Paper Strip, a stethoscope for the Tick
Tock Profile, a die showing six for the Positions Test, a Ferris wheel
for Dynamic Poise (each seat comes to the top in turn), a light switch
for the Complication Test (off, on, then off again), a camel for
Charts (it charts a course across the take, as across a desert), a
jellyfish for Distributions (its body is called its bell), an Allen key
for Allan, and so on. A pane showing has its icon in the accent blue on a
tinted chip; a hidden one is grey. No pane icon takes a reading's colour.
The readings have pictures of their
own wherever the app shows or switches one: a hare for the rate, a swing
for the amplitude and a seesaw for the beat error, in their colours.
A pane of several plots, one for each reading (Charts, Distributions and
the Steadiness panes), shows the rate alone until its switches turn the
others on; each pane keeps its switches from then on.

**The readings**, across the top, are six cards, left to right:
**Current Position**, **Calibre** and **Listen**, then **Rate**,
**Amplitude** and **Beat Error**, sharing the rest of the width. Every card is the same three rows,
so the titles, the big figures and the controls each read in one line
across: a title row (the caption, the card's **?** in its top-right
corner, and what limits the reading in a small chip beside the ?; every
**?**, a card's or a pane's, opens with a one-sentence answer, which
hovering shows alone, then headed groups of short bullets and numbered
steps), a
figure row (the big figure with its ± and unit on the figure's baseline)
and a controls row. What stands behind a figure is in its hover: the
beats the rate is fitted to and their jitter, True Clock, the Tick and
Tock amplitudes, the beat error from the drop, how the beat rate was
found (on the Calibre card), and, for a stopped take, the whole take's reading (see below).
**Current Position** shows the watch as it lies, in teal, the colour of
position information everywhere, with no stand: the case, its crown at
3, the numbers 12, 3, 6 and 9, and the hands at 10:10. Standing, the
whole watch is turned so the hour that points up is at the top, numbers
and all, as the watch in your hand would be: the crown on top for Crown
Up, at the bottom for Crown Down, on the left for Crown Left and on the
right for Crown Right. Lying, it is drawn flat with its side wall below:
the dial for Dial Up, and for Dial Down only the case back's fluted
ring, crown on the left. The picture sits at the card's left, centred
between the title row and the picker; beside it is the position's name
("Crown Down") and, with a servo stand, a line under it: "Held by the
stand", or "Turning" while the card's stand turns it (Hugh 200's card B,
#3286), not while the app asks whether it matches its drawing (#3459). The picture's hover gives the position's label ("Crown Down (CD,
9H)"), its other names and how long each change of position settles
(the Positions Test pane's Settle). Across the controls row is the
picker, **‹ name ▾ ›**: the menu lists the six (or ten) by their labels
and sets a pick at once; ‹ and › step a cursor in core's order
(`position_cursor`): Dial Up, Dial down, then round the dial the way the
stand turns from 6 Down (at 6: 6, 9, 12 and 3 Down; at 10 the 45° stops
between), wrapping. Cmd + arrows on macOS, Ctrl + arrows elsewhere, step
it the same way (→ and ↓ forward, ← and ↑ back), on the Bench, not while
a field is typed in or a dialog is open. While the cursor is out the
picker names its pick in the accent, outlined, with a bar filling over
the wait; at `FLASH_S` (1 s) after the last step it flashes, and at
`SET_S` (1.5 s) the pick is set; Enter sets it at once. The card is the same height at 6 and at 10. The title row's **6 |
10** (kept between runs) adds the four 45° stops, **1H30 4H30 7H30
10H30** (1:30 Up and so on), to the picker; a 45° stop picked, painted
with the Position Brush or on a take on show turns the card to 10. The
ten v1.0 position keys (U, D and the hour digits) are gone (#3286).
While you listen, after Stop, or before anything is on show, the picker
sets the position. After Stop, a pick is the next take's:
the next Listen starts a new take in that position, and the stopped take
can't carry on.
With a servo stand set up on the
bench's station, a pick also turns the stand
to that position, the status bar saying so until it is there. The card
takes the position at the pick; while listening, the turn is masked
(hatched on the Paper Strip as it goes) and the watch settles from the
stand's arrival, so nothing heard while it turns counts for either
position (#3265). A Positions or Dynamic Poise Test whose stand turns the
watch does the same from each turn's start to its arrival, the first with
"Position not known" where the stand's isn't known, and the take keeps
those masks (#3749). Where listening runs behind the microphone, a turn
ends for the app, here and in every test, only once the sound up to the
stand's arrival is taken in, so none from before it is filed under the
new position (#3709), and the card and the Stand pane say **Arrived,
catching up** meanwhile, a test's row **Catching up…**, and its cards
**Masked** with no figure. A watch moved by hand while listening runs
behind has the sound still to come masked, and settles after it. A turn
the stand can't make says "The stand couldn't
turn the watch" on the status bar, with why in the whole message, and
stops listening, and the take keeps no visit to the position picked
(#3515). While a test or a plan uses the stand, or with no stand,
the watch is turned by hand; with a stand paired but not set up or not
connected, the status bar says why it didn't turn (#3236).
A stand set up and connected whose position nobody knows (since the app
started, after a turn that failed or was refused, or once Set Up closed
unfinished) leaves the card with no name and no picture, its picker
reading **Not known** (`app/not_known.rs`, #3449). So does a stand plugged
in after the app started, looked for every 2 s until it is found (#3656),
and one read more than 2° from the card's position (`app/stand_watch.rs`,
#3658): while a station listens with no test's or plan's stand open, its
stand is read as listening starts there and every 5 s, and one that has
moved is masked from its last good read on. A Set Up that moved the stand
and closed with it not set up leaves the card the same way, until a pick
says where the watch is (#3657). Nothing turns it until
a position is picked, on the card, in its menu or with the arrows, the
one the card had before among them. What is heard until that turn arrives
is masked, "Position not known" on the strip, and the reading cards say
"Position Not Known". A take saved before any pick names no position; one
saved after names those picked. The Stand pane says "Not known" too, and so do the card and All Clear
while the E-STOP holds the stand part way through a first turn; part way
through a later one, the card does until All Clear. A Power Reserve run
whose stand fails listens on, the card saying "Not known" (#3761). A
test or plan that turns the stand to its first position starts as usual;
a Complication Test, a Power Reserve Test in the current position and a
plan beginning with one can't start until a position is picked. Set Up
finished puts the card at 6 Down, listening too.
The **Stand** pane (`app/stand_pane.rs`) draws the station on show's
servo stand as the app believes it is, as large as the pane allows: its
words (the station's stand, the position, its state and, with a drawing,
"If the real stand doesn't look like this drawing, click Set Up.", and
while the station listens, "The take keeps recording.") go in a 300 pt
column beside the drawing or under it, whichever gives the larger
drawing. The drawing is never less than 120 pt, the pane scrolling; a
pane too short for that keeps the words beside it where it is wide
enough (#3347). Until a set-up stand's first turn this run arrives, and
after one that didn't, the large name is "Not known". Where such a stand
is still drawn, at the angles its servos last read, the line under the
name is core's `position_not_known::PICK_TURNS_IT`: "Pick a position on
the Current Position card to turn the stand there." Before that first
turn, the drawing's square says `position_not_known::PANE` instead:
"Pick a position on the Current Position card. The stand turns there and
is drawn here." While it turns, that line is
core's `stand::turning_to`, "Turning to Dial Down…"; under a position's
name it is "Turning" alone. The pane has no stop button: Esc
and the card's red button are the E-STOP.
Its controls are all in its toolbar (#3510): **Set Up…**; **On Drawing**
and **Read Every** (After Turns, 1 s, 5 s, 30 s or 1 min; 5 s at first);
**Copy Details**; and at the right **Details**, the "i". Details,
On Drawing and Read Every are remembered (`stand_details_open`,
`stand_details_on_drawing`, `stand_read_every`).
**While the stand turns**, each of the turn's checks of the servo that
moves, about every 20 ms, reads all it reports in one 15-byte block
(registers 56 to 70), and the resting servo's the same way after it
(`Controller::arrive`). Core keeps them in the stand's
`stand::live::Live`, and the drawing follows their angles, with Details
on or off; a turn that doesn't arrive leaves it at the last ones. The
resting servo's read is only for show: it waits for a reply no longer
than a check, never asks again, and never fails a turn. `timegrapher
stand` and Set Up don't make it.
**The heaviest load** (#3537) each servo read at a turn's checks is kept
too. Each finished turn puts a line in the app log: every move it made,
from and to, and its heaviest load; one stopped or failed puts none. The
`Live` keeps the heaviest of all of them, and how many turns drove the
servo, until the app closes; Details and Copy Details show it ("8.6% in
12 turns").
**Details** (#3342) shows both servos side by side: first what can
change (what the app believes each should read, what it reads, then
count, torque, moving, faults, speed, load, the heaviest load of its
turns, current, voltage and temperature), then its limits and the rest of core's
`stand::bench::ServoRow::facts` (the same values as `timegrapher stand
read`), the controller's port and when it was read. A value whose words
change sits on blue, bold, until 1 s after they last changed; the first
read lights nothing. An open Details wider than the 300 pt column widens
it, and the drawing beside it gives way. **On Drawing** puts Details
over the drawing instead: at its foot a column of values for each servo,
Rotation at the left edge and Tilt at the right (the angle, speed, load,
current, voltage and temperature, then faults when there are any), each
named as the pointer rests on it, with the position and state at the top
left, or beside the left column in a drawing too short for both.
Details reads as it opens, after each turn ends, and while the stand is
still as often as Read Every says; never while it is off or the pane
hidden. A stand a test, a plan or the card holds open is read by that
thread (`TestStand::ask_details`), so its port is never opened twice; one
nobody holds is opened, read and closed on a thread of its own, and a
turn that starts meanwhile waits for that read; while Set Up holds it,
nothing reads it. A read that fails says why where the values would be.
With no test on, the ports are then listed every 2 s, and a stand gone from
them is **Not connected** (#3661).
Values read before the stand's last turn are never shown once it is
still, nor a drawing of another pose: the pane waits for the next
(#3707). While a test, a run or a plan sets the position, a read
(made only with **Details** open) more
than 2° from it (core's `stand::turn::rests_at`) makes it not known, in
the pane and on the Current Position card, until the next turn arrives,
and the stand is drawn where it reads (#3708).
**Copy Details** copies core's `Details::text` (the software line, the
read as `stand read` prints it, the stand's Set Up settings) for a bug
report, and reads **Copied** for 1 s.
**Esc is the E-STOP** (#3285), and does nothing else anywhere in the app:
it stops every servo stand on every station at once, each where it is,
torque off, and holds it: no move starts until All Clear. It stops every
stand the app has open, whatever its station's Stand menu says now, on
every tab, before anything is logged or written (#3416), and Find Pairs,
which pairs nothing it heard (#3417). A button or key still held down
as Esc is pressed does nothing more until it is let go and pressed again
(#3649). A servo under way stops as Esc
reaches the window, though the app is busy; while the window is over
0.75 s in one frame and can't get an Esc, it holds where it is, torque
on, then goes on (#3536, core's `stand::window`). Quitting stops every
moving stand too, before anything is saved, and waits until its torque is
off, at most 3 s for Set Up's and Find Pairs' (#3587). Both switch off a
servo nothing in the app drives too, one whose controller was unplugged
part way through a turn and plugged in again, whatever window is open, and
so does opening a stand to turn it; one that doesn't answer is asked again
every 2 s while it is held (#3655). While any stand is held, Find
Stands, Find Pairs, each Stand menu and Remove Station (#3420) are
greyed, saying why, and so is Start Test on a held station (#3458), as
it is for a Complication Test, or a Power Reserve Test in one position,
until the station's stand has finished turning to the position picked
(#3629); a Stand menu is greyed too while a test, plan or turn has its stand, a
plan's waits between its steps included (#4219), and the Microphone menu
for as long as a plan runs on the station (#4241). Each
held stand is read back. Takes keep recording; what is heard from the stop until All
Clear is masked, and a Positions Test or Dynamic Poise measuring, or a
cycled Power Reserve Test's visit, is held: its step says **Held by
E-STOP**.
The status bar shows a red **E-STOP: N stands held · All Clear…** chip,
and a held station's card says **Held by E-STOP**, its buttons replaced
by a red **All Clear…**; either opens **All Clear**: a row per held
station, ticked, with where its stand is and what resumes. Until its
stand is read back since the last press, a row says **Reading where it
stopped…** and can't be ticked (#3419). A stand that couldn't be read
back is **Not known**, can't be ticked, and offers **Set Up…**; one whose
controller isn't plugged in is **Not connected**, and Resume lets it go
(where Set Up moved the watch and it was to turn it back, Resume stops
listening, and the row says so, #3625);
the ports are listed every 2 s while one can't be read, the sheet open or
not, and a stand plugged in again is read again (#3444, #3655), as is one
not known as the sheet opens. **Resume N Stands** (Return) finishes each ticked stand's
interrupted turn, asking first whether it matches its drawing where the
app lost track of it. A test or cycled visit held part way settles for
its own Settle, then measures the time it had left: the held stretch, to
the end of that settle, is masked and owed back, so the position still
measures its whole time, ending that much later; **Keep All Held** or a click outside keeps them held, and an
unticked stand stays held. In a test plan, a Cycle **for a time…** gets the held stretch back the
same way: its time left is as it was before the stop. Times counted from
Start Plan don't move. A Cycle **until hours after winding…** that falls
due while held ends at All Clear, and a 24 Hours After step that falls
due while held starts once the settle after All Clear is over. A
Cycle's other Untils are judged only on what is heard outside the held
stretch. If the watch stops while held, the step ends at the stop heard
and the plan ends, as at any time; the stand stays held. With no stand
paired and none open, Esc stops only a Find Pairs under way. With a take
opened from Watches or a folder, and during a test not yet ended (stopped
too) or a Power Reserve Test, the picker only shows the position, the
take's latest or the one the test set: an opened take's positions can't
be changed afterwards. **Listen** has a **Listen** icon, which starts Quick Listen
(below), or with a watch picked that watch's Listen take, and becomes a
**Stop** icon while the microphone opens and while listening (Stop while
it opens lets the opening go, however long the sound system takes);
beside it a **Save** icon (a floppy disk),
whose menu offers **Keep in a Watch** (your watches, then **New
Watch…**; shown for a Quick Listen take, and for a recording opened from
outside the Watches folder) and **Save in a Folder…**, which asks where,
or **Save Again** once it has been saved. On a take opened whose painted
positions or masks have changed, the menu offers **Save Changes** first
and the status bar says "Changes not saved". The Save icon is hidden for a
watch's own take, which records into its folder as it goes (below). Beside them are the take's
length ("12:48"), live while listening and the whole take for one
opened, from the moment it starts opening (#2129), and its state under it (Listening, Stopped, Opened, or 0:00 and
Not Started). Where a third icon, or a test's or a plan's words, leave them
no room there, at about 1300 to 1500 wide, the length is beside the card's
caption and the state in the button's hover, as on a compact card (#4546).
The status bar no longer gives the length. Under them
**Average Over** and its pop-up ("10 s"), the time the readings are
fitted over. **Rate**, **Amplitude** and **Beat Error** have no
controls: each is its figure. The Beat Error figure's hover starts with its **BE
Angle** (#1576), under the figure: "That's a BE Angle of 1.7 ± 0.2° of
the balance's swing, at 302° amplitude", then that degrees stay the same as
the amplitude falls while ms grow, and that they rest on the lift angle
through the amplitude (core `be_angle::card_words`). The angle is shown
beside the ms only there and in the Power Reserve table, never instead
of it.

**Compact Readings** (View > Compact Readings, or the pin at the right
end of the readings) folds the six cards into a strip 44 points tall
across the top: the position, the watch, Listen with the take's length and
state, and the three figures. Clicking the strip opens the full cards
over the panes, so nothing under them moves; they close when the pointer
leaves them. The pin stays where it is either way: lit, it
keeps the cards open in the layout, as they are with Compact Readings
off.

**Calibre** says which watch is on the microphone, and holds what the
readings are worked out for, in one place. Its title is the **Watch
line**: the watch picked, or **No Watch (Quick Listen)**, with ⏷; in a
test with none picked, set up or running, **No Watch** alone (#2127). It is
the one place on the Bench that says which watch a take goes into. Its
menu has **No Watch (Quick Listen)**, then under **Recent** up to five
watches, the one with the newest take first, then **New Watch…** and
**Find in Watches…**. While a Quick Listen is listening, picking a watch
there (or adding one with New Watch…) keeps the take in it and listening
goes on; while a watch's take is listening, another can't be picked. The
card is still the Calibre card: its hover and its **?** say so. With No
Watch, the **Calibre** pop-up is on its figure row
(its search covers the whole table, with **Manage Calibres…** at its
foot; see Calibre, below), and under it **Lift**, the lift angle, one
field typed in or picked from the common ones with its ▾ (52° by
default), then the beat rate's pop-up (**Auto**, found from the beats and
given beside it, "Auto 28800", or a standard rate, "21600 bph"; at the end
of a stopped or opened take whose last beats are too few to read, the
rate the whole take was read at, #2889). A calibre picked in Quick
Listen sets the beat rate, and the lift angle where the table has one,
which then show as text; Not Set puts back Auto and 52°. A calibre
picked that beats at another rate than the one heard says so in a chip
("Peacock SL1258 is 28800 bph"). With a watch whose calibre the table
knows, the card names the calibre (as "Peacock SL1258 is 28800 bph" when
the watch is heard at another rate), with the beat rate and lift angle
it sets as text (Edit… on the watch changes them), the calibre in the
figure's size. A watch with no calibre the table knows reads "No
Calibre" there, its Lift and beat rate set on the card, and what is set
there is saved to the watch, that figure alone (#4200), as Edit Watch
would ("Saved to Seiko 6R15 Diver." in their hovers). A watch changed in either place
changes for every tab where a take or a test of it hasn't started yet
(#4201). With an opened take's sound out of reach, as with its drive
unplugged, a beat rate or calibre picked waits and the figures stay
(#4331). Lines too long for the card end in "…", with
the whole sentence on hover.

**Narrower windows.** Current Position, Listen and Calibre keep their
full width first, since Rate, Amplitude and Beat Error need room only
for their figures, which take a smaller form (the ± over the unit
beside them, or in the figure's hover alone where even that has no room,
#825) where they are narrower. Then Listen, Current Position and
Calibre take compact forms in turn, down to the 800-point minimum, the
reading cards always keeping room for their captions whole: at the
narrowest they go without their "?", and the caption carries the same
help, opening on hover and kept open by a click; a card's limits chip
moves to the right end of its trend row, under the figure, on all three
cards alike. It moves there at any width where the title row has no
room for any of its words beside the whole caption, so a co-axial's
chips still say **Beta** at 1000 and 800; only at 800 in Quick Listen, where the Listen card's three icons leave the trend row too little room, the chip shows its warning sign alone, and its hover gives the whole sentence. In Quick Listen on the
microphone the Listen card holds a
third icon, the headphones, and is 40 points wider at its compact and
narrowest steps (180 and 168); only there do the reading cards go to
their short captions (**Amp.**, **B.E.**) at 800. In a watch's take, a
test or a recording opened it holds two icons and keeps 140 and 126.
The three figures share
one size, the largest at which every card's figure and unit fit whole. Compact,
Current Position is captioned **Position**, with a smaller picture and
nothing beside it, and under it the picker's menu alone, naming the
position ("10:30 Down ▾"); Cmd + arrows
(Ctrl + arrows) still work. Listen keeps
its icons, gives the take's length beside its caption ("Listen
12:48"; on the narrowest windows in the Listen icon's hover instead),
and its two boxes take the widest form that fits whole, down to **10 s**
and **Wind** without their arrows, as at 1000 and 800 wide. Their hovers
give the whole words. Where the upper row has room for it whole, a
**temperature** field stands at its right end, above Wind (#739): "Temp —"
greyed with none given, "22.4 °C" live from a USB sensor, "Typed 22.5 °C",
or, once a take that was logged is stopped or opened, its lowest and highest,
"22.4 to 22.9 °C". Its menu is **USB Sensor · 22.4 °C** (**Logged · 22.4 to
22.9 °C** in its place for such a take), **Typed [ ] °C**, **Not Given**, and
**Find a Sensor…**, which reads "Looking…" while it looks and "No sensor
found. Look Again" where it found none; the menu closes on one found. Elsewhere, as at 1000 and 800 wide, the
same choices end the
Wind menu, under **Temperature**. It is the take's, set before or after its
start or on a take opened, and the next take starts with the sensor's, or none
without one; a take that has a log can't be given a typed one. The live figure
is the median of the last 10 s, as a row of the log is
([sessions.md](sessions.md#a-takes-temperature)).

The look sends one read request (Modbus RTU, 9600 baud, address 1, register
0) to each USB serial port that isn't a stand's, and takes the first with a
well-formed answer from -40 to 125 °C; no register is ever written. The port
it is in is remembered in `temperature-sensor.json` in the settings folder,
as a stand's is, and used from the next start by every station; the look for
stands and `stand list` leave that port out. A look that gets no answer from
the port remembered forgets it. The status bar says "Temperature sensor
unplugged" as it goes, and on Linux "Can't open the temperature sensor: add
your user to the dialout group, then log in again" where its port is refused;
no fault of it stops or delays a recording. After a read that fails, the port
is opened anew for the next, at its own speed. `OTG_SIM_TEMPERATURE` naming a
file plugs in a simulated sensor, whose answer is the file's first word:
`22.4`, or `none`, `bad`, `silent`, `unplugged` or `refused`. Compact, Calibre keeps
its pop-up with the lift and beat rate under it; on the narrowest
windows the lift alone, since nothing finds the lift while Auto finds the
beat rate, with the beat rates in a **Beat Rate** submenu under the
Calibre menu's search. For a watch
with no calibre they head the title's menu instead, under **Beat Rate
(hidden at this width)**: the rate set, Auto and Other Rates, a change
saved to the watch. On the narrowest windows the title is a step
smaller, a long name ends in "…", and No Watch (Quick Listen) reads
**No Watch**.

**Quick Listen**, from the Listen icon on the Listen card, listens on the
microphone without picking or adding a watch first, for a watch handed
over the counter: it clears the take's name, shows **Unsorted Takes** in the
Watches view and starts a new session. It asks first only about what
isn't Quick Listen's: changed masks on a recording opened, or a watch's
unsaved details; and about an unsaved Quick Listen longer than 5 min (#4788). Over a recording opened with nothing unsaved, Listen
(a watch's take or a Quick Listen) asks **Close the recording and
listen?**, since it closes it (#2108). One icon starts and stops it; there
is no pause, and listening again starts a new take. Its take is not kept
until it is saved. While it is still listening, **Keep in a Watch** in
the Save menu, or a watch on the Watch line, makes it that watch's take
without stopping: the readings take the watch's calibre, lift angle and
beat rate from then (a beat rate already heard stays), and Stop saves it
into the watch as any take of it is. A watch another station listens to,
or has a test set up for, can't be picked for it: greyed in both menus,
with "Station 1 is listening to this watch." in its hover (#3451). Once it has stopped, **Keep in a
Watch** saves it into the watch picked from the Save menu (or **New Watch…** there adds one
first, and the take is kept in it when the form's button is pressed),
with the watch's calibre, lift angle and beat rate (a beat rate heard
that differs from the watch's is kept as heard; a take kept in a watch
without a calibre, by an older app, opens with the watch's),
**Save in a Folder…** saves it into a folder chosen, and **Save…** in the
File menu saves it into Unsorted, named as a watch's takes are. One saved
in a folder and then kept in a watch is copied into the watch, and the
folder's copy stays as it was saved (#4667). Once
kept, while it is heard the take records into its folder as it goes, and
so does a watch's own take: every 5 s of sound is added to the take with
no Save Again, so a crash or a power cut costs only seconds. Meanwhile the
Save icon is lit, its menu and hover say "Saving to" the watch, Unsorted
Takes or the folder, and it has no Save Again. File ▸ Save is dimmed
for the same reason, and the status bar says "Saved". "Saved" is shown only
while the take holds the sound saved into it. The app looks at the take
again when its window comes back to the front, after a save and when a
save is refused (#2052). Once the take no
longer holds its sound, the status bar says "Not saved", and its hover
says Save keeps it again. While the take is still recorded into, Save is
dimmed, and the hover says instead that the next few seconds of sound
save it whole again. If the earlier part the take held alone is
gone too, it says "Can't be saved", and its hover gives the refusal's
reason. Stop and quitting
add the last seconds and close the take with no question. The window closed
while a take is saved, on any tab, while one is copied into a watch,
while the Watches folder is moved or while a watch report is made waits for it in a small window, with a
bar of the bytes copied, and then closes by itself; Stay Open there calls
off the closing alone (#4660). Where the save fails, the app stays open and
Quit's question gives the reason first. A save that
fails says so, and the next is tried a minute later. A watch's folder, or
the whole Watches folder, moved or deleted meanwhile is not made again:
the save fails, and works once the folder is back (#3989). A write refused
because the take no longer holds the sound is said once, not every
minute, and the status bar says "Can't be saved" until the take holds it
again (#2061). Only the new
sound is written each time. After a crash, the next start says the take
holds all but its last few seconds, and offers **Open Take** or **Delete
Copy…** for the copy left on this computer with those seconds. Where the
take couldn't be written for a while before the crash (a full drive), it
says instead how much of the sound the take lacks, and offers the copy as
unsaved sound (#4032). A Positions or Power Reserve Test of a watch
picked records into the watch the same way, and its results are written
as it ends. One with no watch picked asks where it goes as it ends, so
until then its sound is kept only on this computer, and it is offered
back at the next start after a crash. A guided test's finished positions are
kept beside that sound as each ends, in a `session.toml` as a take's, so
they open as they were measured, without the turns between (#4155). Until it
is kept, its sound goes without a question when you quit, start another
take or open a recording (one longer than 5 min, or with a note or photos, asks, #4788, and once
Unsorted Takes is clicked, so does opening one), and is not kept for the next start to offer back. Starting a take
of a watch ends Quick Listen.

**The Watches view** fills the window below the tabs' row, which
holds only the menus, the tabs and the gear; the view's toolbar is its
own row at the top of the view. From 900 points wide, the list of watches
is a 280-point column at the left and the watch picked sits beside it,
its side growing to about 1100 points and no wider, so each figure stays
near its date; only the watch's side scrolls. Narrower, one shows at a
time: the list, or the watch with **‹ All Watches** (a back chevron and its words) in the toolbar, which
goes back to the list with that watch still marked and the search kept.
The list has **Unsorted Takes**, always first, then one row per watch
(see The Watches folder, below): its first photo (by name; a tile with
its initial while it has none, or one that can't be read), its name, its
calibre (or, with **List Shows** in the toolbar, one of the fields
every watch has, such as Customer; the choice is kept between runs, and
shows the calibre while the list of fields lacks it), how many takes it has and the date of the last, and the space
they use once it is 1 MB or more; a "—" while the Bench records a take
into it, as that take's row has, until it stops, and its hover says so (#2034). The row picked is marked. Under the rows, a line with a warning mark names
each watch or take whose folder can't be read (its `watch.toml` damaged or missing, say, or a take's `session.toml`; an empty folder is passed over, #4432): "Explorer II can't be read". A
search leaves these lines. Its hover gives the file and what is wrong with it, and a click shows the folder, which is left as it is (#4038). While a search is typed, a line under the
list says how many it shows of how many, "1 of 4 watches", and what it
found in each row's name and the line under it is in the accent blue. A
watch found by a field alone shows that field there, "Customer: R.
Hughes" (#4833).
While the bench on show listens, a Quick Listen or a watch's take, a
click on a watch or on Unsorted Takes only shows its page, as adding one
with New Watch… here does: nothing is filed in it, and the bench goes on
with what it listens to (#3489). To keep a Quick Listen in a watch, pick
it on the Calibre card's title, or **Keep in a Watch** in the Save menu.
**New Take** on the page shown starts on the first free station, with
that watch (below). While nothing listens, a click picks the watch for
the bench. A take stopped with no watch and not saved, as a Quick Listen
is, stays on the bench under its own name: a click then only shows the
watch's page too, and **New Take** there asks "Start a new take without
saving? This Quick Listen's 0:17 of sound hasn't been saved. Save… keeps
it in Unsorted Takes; otherwise it is thrown away." The page's watch is
picked once that is answered (#3565). A watch's own take not
saved, or a test or a plan set up for a watch and waiting for Start,
keeps that watch in the same way: a click on
another only shows its page, and **New Take** there sets up for the
watch shown (#3577). A test plan keeps its watch from Start Plan to its
end, its waits between steps included: a click only shows the page, and
the Watch line's menu greys its watches under "Stop the test plan to pick
another watch" (#3642). A take of another watch on the bench, opened or heard and
stopped, is put away when a watch is picked, so the card and the status
bar never name one watch over another's take; marks not yet saved are
asked about first (#1303, #3104). A recording opened from outside the
Watches folder stays on show, to be kept in the watch picked (#1966),
and one that names its own watch keeps that name on both (#3049). A station is **free** when its bench neither listens nor reads a
take, nor (when not on show) has a test set up waiting for Start Test,
and it has a microphone picked (the only station may listen to the System Default with none); the first free station is the bench on
show's, then the stations with a tab in tab order, then the rest in
station order (app `free_station`). Its toolbar has, left to right, **New Watch…**
(a watch and a plus), a search (a loupe; in the name, calibre, notes and
fields), **Sort** by Name, Last Take or Size, and **List Shows** (only while there is a watch). In a narrow window, Sort and List Shows fold
into the "…" menu first; New Watch… and the search always stay
in the row. The Watches folder's location, and Show in Finder (Explorer on
Windows, File Manager on Linux) for it, are in Settings. Clicking **Unsorted Takes** goes back to Quick Listen: no
watch, no calibre, the default lift angle and the beat rate found from
the beats (a watch's take on show is put away first; other readings on
show keep the settings they were measured with, and these apply from
the next Listen), and shows the
takes Quick Listen kept. Those takes have the same menu as a watch's, with **File Under a Watch** (into
the watch picked from it) in place of Move To, so a take
waits there until it is filed or deleted. No watch can be called
Unsorted. **New Watch…** opens a form:
it has Name, Calibre, Lift Angle and Beat Rate, and
only the **Name** is needed. Lift Angle and Beat Rate are
either the calibre's or yours:

- **With a calibre**, each figure the calibre table gives is shown ("50°
  from the calibre") and can't be changed.
- **A figure the table doesn't give**, or **with no calibre**, is set in
  the form: the lift angle as a number (52° until set), the beat rate
  from a menu that starts at Auto.

A watch is kept or deleted:
there is no hiding one (a watch an older version marked Archived is
listed like any other, and saving it clears the mark). The first watch makes the Watches folder, where none was chosen in Settings.

**A watch's page** (#4833) stands in columns right of the list, each
scrolling by itself: its **details**, 380 points wide, its **takes**, from
650 to 1,100, and the picked take's **note**, from 340 to 440. The note
gives way first: in a window narrower than about 1,760, **Takes 12 | Note**
stands at the top of the takes' column. Where the takes would have less than
650 beside the details too (narrower than about 1,390), one column holds all
three, with **Details | Takes 12 | Note** under the watch's name: a watch
opens on its takes, and one just added with New Watch… on its details.
Clicking a take there picks it and stays on the takes. Unsorted Takes has its
takes and their note, with no details, side by side down to about 1,350.
The details
column, or the one column, is headed by the watch's first photo or
initial, its name, and under it its calibre, beat rate and lift angle,
with **Edit…** at the right: the New Watch form, filled in.

The **details**, in this order:

- **The fields**: a box for each field every watch has, its name at the
  left. Every watch has the same ones, in the order Settings lists them
  (below). A watch an earlier version gave one field twice has a box for
  each value, and a value it kept with no name is in a box called **No
  Name**, on that watch only.
- **Edit Fields…** opens Settings at that list.
- **Notes on This Watch**: a box of as many lines as are typed.
- **Photos**, with **Add Photos…** at the right of its title: a strip of
  thumbnails (clicking one opens it in the
  computer's own viewer; right-clicking offers **Open**, **Show in
  Finder** (Show in Explorer on Windows, Show in File Manager on Linux)
  and **Delete…**, asking first; one that can't be read shows
  its name and "Can't be shown" instead).

There is no Save: what is typed is written into the watch's file as its
box is left, by Return (a new line in the notes), Tab, a click anywhere
else, another watch or tab, or the app closing. A box emptied takes the
value off the watch. What can't be written stays in its box, and the
status bar says why; it is tried again once something else typed is
written, and as the app closes. In a copy of the app that can only read
the watches the boxes are greyed, their hover saying so.

The **note** of the take picked (#4832) is headed **Note on This Take** with
the take's start, and has the same box, photos and **Add Photos…** as the
Bench's Notes pane (below). It is one note: where a tab has the take, what is
typed here shows there, and the other way round. It is written as the pane's
is, with no Save, and at once when another take is picked. With none picked it
says "Pick a take to see its note."

The **takes**, in this order:

- **New Take**: **Listen** (the blue one, the default), **Positions
  Test**, **Dynamic Poise Test**, **Power Reserve Test**, **Complication
  Test** and **Test Plan** ("Several tests in a row", #3062), six
  equal buttons, each with a line under it saying what it does: in one
  row where the window is wide enough for every name and line to show
  whole, else as few to a row as that takes, the rows as even as can be
  (three and three, or two, two and two). Test Plan sets the Test Plan
  pane up on the Bench for the watch, as Positions Test sets its test
  up. Each switches to the Bench and
  starts a new take on the microphone there, asked about first when
  there is unsaved sound other than a Quick Listen take's, and saved into
  the watch when it stops. With one station, while a take runs on the
  Bench, the six are greyed out, and the New Take row says "Stop the
  take on the Bench first." at its right; that row is always there, so
  nothing moves. With several stations (#1862), New Take starts on the
  bench on show when it is free, else on the first free station: that
  station's tab shows, with the watch picked on it. Beside New Take's
  title the row says where it starts, "On Station 1 · A Mic". The six
  are greyed when no station is free ("No station is free. Stop a take,
  or pick a microphone in +."), when a station already listens to the
  watch on show ("Station 1 is listening to this watch."), runs a test
  plan on it, waiting between steps too ("Station 1 is running a test
  plan on this watch.", #3647), or has a Power Reserve Test set up for it
  ("Station 3 has a Power Reserve Test set up for this watch."). The Bench's Listen, and every other way to
  listen there, refuse the same watch with the same words, so one watch
  is never heard on two stations at once (#3109); on a take's own tab New Take moves to a
  free station, and with none free says the take tab's reason. With
  several stations, **Power Reserve Test** and **Test Plan** ask
  **Which station?** (a plan needs the station with the stand): a
  menu under the button lists every station as "Station 2 · B Mic", one
  listening, reading a take, with a test set up or with no microphone
  greyed with why ("Station 2 is reading a take.", "Station 3 has no
  microphone. Pick one in Settings › Stations."); a pick opens that
  station's tab and sets the test up there. The other four don't ask.
- **Takes**, with the count, and **Open** and **…** at the right of its
  title, acting on the take picked (greyed out, their hover says the
  real reason: "There are no takes here yet", or "Pick a take
  first", #2007); then the takes as a table, newest
  first: Started, Position (such as DU, or DU, CU, or All 6; Power Reserve,
  Positions Test or Dynamic Poise Test for those tests, a test's positions in the row's hover), Length, Rate (s/d), Amplitude (°), Beat Error (ms, its size) and
  Size (MB), each unit on its own line under its title. The figures are the take's own reading of its last
  position on the take's clock, the same one `timegrapher watches` gives:
  as `timegrapher session` reads it, or, where the take lists that
  position as more than one entry (a take in ten-minute files), every
  entry in it read together, as the Bench reads the whole take there
  (core's `library::reading`, #2121); worked out from the take's sound the first
  time the list shows it (about a minute for a 9 hour take, the row
  blank until then, its hover saying it is being read), then kept. The
  takes of the watch picked are read ahead of any other watch's (#4271). A take
  read with no figure to give shows a dim "—" in each of the three, its hover
  saying why ("Heard at 21600 bph, not at the beat rate set", #3744). The
  take opened shows the same reading on its cards at its end, to the last
  bit, where the Average Over holds the whole stretch it reads and a
  watch is heard there (core's `LiveReading::at_whole_end`, #2073).
  The Charts and the Paper Strip's lines of a take just stopped read it
  as the cards do, once it is read whole (#3693).
  Otherwise a stopped take's cards, opened or just stopped, read the
  stretch ending at the watch's last beat: the end of the latest run of
  good beats with no gap over 2 s, at least 10 s long (core's
  `beats::last_watch_beat_s`, #2081), so a quiet stand after the watch
  is lifted, and any stray beat in its hiss, moves nothing. Fewer than 4
  good beats after a gap over 1 s, as a tick of another watch put on is,
  don't count as that run's end; 4 or more, still under 10 s and with no
  rate, don't either unless they are a watch heard on its own, reading
  back 10 s at most (#3859).
  Where a watch came back after that beat for a shorter run (its beats
  regular and their sound a watch's, not the clicks of handling it), or
  after a gap over 1 s with too few beats for a rate, they read the
  stretch ending at its last beat instead, and show **No regular beat
  found (the beats were regular, but no run of them lasted the 10 s a
  reading needs)** with no figures, never the run before the pause
  (core's `LiveAnalyzer::stopped_reading_at`, #2330). The row's
  hover says, on the line after its
  figures, that the cards at Stop can differ, as they read only the last Average Over. A test's last
  window never stands for the test: a Positions Test's row shows its Mean row, the
  figures its table shows ("Mean of the six positions" in the row's hover, or
  "the mean of 5 of the 6 positions measured" where one gave no reading),
  worked out again from the take, blank meanwhile, where the take is read
  at another lift angle, beat rate or escapement now than the test's results
  were, with other masks (#4223), or with a change of position dragged since (#4273), or where they
  say `listened: true` (#4490), or were read by another build's engine (#4859), as
  after a move to another watch (`positions-test.json` stays as it was),
  and a Power Reserve Test's shows its run time as its Length and a dim
  "—" for the figures, which are hour by hour in the take ("open it", the
  hover says; "and by position" too for one a stand turned through positions). A Complication
  Test's row shows the same "—": its figures are off and on in the take, and one stopped early has no On less Off, as
  its hover says (#3652). A Dynamic Poise Test's row shows its pane's Average row:
  rate, amplitude and beat error over its upright stops, each read again
  from the take on a thread of its own, one take at a time, by the one
  reading the pane shows when the take is opened (stops under 10 s left
  out), and a dim "—" when no stop was measured (#2010). Its row is blank
  while it is read, and its hover says so, or why it couldn't be read;
  once read, the hover says how many upright stops each figure is an
  Average of (one line when the three agree; on Auto with every rate
  withheld, the Amplitude and Beat Error still count theirs, and Rate
  says the stops measured give none; a Beat Error count is of its
  chosen source alone, core `session::group_count`), then the
  table's Beat Error lines, and names the stops as its pane does, 9H to
  10H30 (#2002). A row is read again when the take's files, the clock
  corrections or the user's calibres change, not at every scan; it is
  read with the take's own settings, never the Bench's. Its take is
  known by
  `poise-test.json` beside its sound. Rows show **Stand Fault** (a
  reading a motorised stand flagged, #3053), **Analysis Only**,
  **Incomplete** or **On Show** after the date when it is one, Stand
  Fault always first. Tags that don't fit after the date are left out
  whole, from the last, never cut with "…"; Stand Fault is never left
  out, as the date is cut first to show it (Hugh 186). A Stand Fault
  take's hover gives the stand's notes in a paragraph of their own after
  its Beat Error lines, one to a line, a Dynamic Poise Test's too. A
  take's hover leads with its whole start where known, which a narrow
  row cuts short (#3202). A take still being
  recorded, on any station, shows **Recording** instead, and a dim "—" after
  Started, as its library entry holds only its first write; its hover
  says they come once it stops, and it is read then (#2027). Nothing is inserted
  between rows. Clicking a row picks it; double-clicking opens it as
  Open does, in a tab of its own, and a take already open is not read
  again. Open is greyed out while the take's sound is being removed. A Positions Test stopped before any
  position was measured shows a dim "—" for its figures, as it has none
  (#2007).
- **A test plan's takes** sit under one row of their own (#3062): ⏵
  and when the plan started, with "Running · 2 of 5 steps done",
  "Stopped · 2 of 5 steps done" or "2 of 5 steps done" after it (nothing
  once it finished), and, closed, **Stand Fault** before those when one
  of its takes has it (#3053); its tags give way whole as a take's do; the plan's name in Position, whole (wrapped when
  long); dim dashes for Length and the figures, which are each step's
  own; and the size of its takes ("—" while a step records). Its hover gives each step as the Test
  Plan pane words it. A click picks the row, dropping any take picked,
  and shows its takes under it (⏷), in step order, indented, each tagged
  "Step <n>"; a click on the picked row hides them and drops the pick. It
  stays open while a bench runs the plan, between steps too, and while it
  holds the take on show or recording; a click then only picks it. With
  the row picked, **Open**, or a double click on the row, opens the run
  as one run-down (Open Run-Down, below; #3437). Open is greyed out while
  a bench runs the plan, then on a run with fewer than two Cycle takes,
  its hover saying which; **…**
  and a right-click give a report of its takes (below). Which takes go together is core's
  (`plan::takes::rows`): a take whose session file names a run the
  watch's `plan-runs/` lacks or can't read (moved in from another
  watch, or added) is listed on its own.

Rows are picked as files are (#1866): Ctrl-click (⌘ on a Mac) adds a row or
takes it out, Shift-click picks every row shown from the last one clicked, a
click alone goes back to one, and another watch clears them. A right-click on
a picked row keeps the picks. With several picked, a plan's row counting as
all its takes (core `plan::takes::covered`, each once, newest first), Open is
greyed, the note column is empty, and the menu is one item, **Save Watch
Report of <n> Takes**. A right-click on a watch in the list gives it for all
the watch's takes. Those being recorded, or whose sound is being removed, are
left out and counted under About the Readings; with none left the item is
greyed, as it is on several in Unsorted Takes. One Positions Test prints its
own page. Two print side by side (core `watch_report/two_tests.rs`), the
earlier first and grey whichever was picked first, where it is known which
that is and both can be read: each average, position and difference of both
with its change (core `session::test_changes`), the two figures' difference
as printed, an average's with the ± √(a² + b²). A change is blank, and About
the Readings says why once, at two beat rates or lift angles, where one rate
is corrected for the sound card's clock and the other isn't or neither is and
they aren't known to be of one sound card, where one beat error is from the
unlock and the other from the drop, and for an average or a difference of
other positions in each test. Anything else prints a list (core `watch_report/list.rs`), a line
for each take with what its row shows and its ± (a Positions Test's are the
averages of its own page, which one position alone has none of), or why there
are no figures, with the take's own lift angle or beat rate where the takes differ. A caveat
that is not every take's names its take.

Right-clicking a take, or **…**, offers **Open** (in a tab of its own; greyed while its sound is being
removed),
**Show in Finder** (Show in Explorer on Windows, Show in File Manager on
Linux),
**Save Watch Report…** (the take as a PDF for the watch's owner,
#1866, as the user's report in Settings › Reports has it; with two or more
reports kept, **Save Watch Report** opens a list of their names in the
order of their cards; opened in the computer's PDF viewer once saved;
greyed on one being recorded; a take's temperature is printed with it, as
"22.4 to 22.9 °C" or "22.5 °C (typed in)", #739), **Keep Analysis Only…**, **Move To** (the other watches, then
**Unsorted Takes**, where the take names no watch, and each calibre, lift
angle or beat rate that its watch sets goes back to the one it was
recorded with, #3506, #4268), **Set Wind**,
**Note…** and **Delete…** (asking
first, with its size; it can't be undone; deleting the take on show
leaves the window empty, as at the start). Keep Analysis Only… first saves
into the take what its station changed since its last save, a lift angle
say, the window carrying on meanwhile; where that fails, the take keeps
its sound (#3983). A take that changed while it was read, or another put in
its place in a file manager, is left as it is, and the status bar says so
(#4094). While it
works, and while a take is copied into a watch, Save refuses that take's
masks and positions, says why and keeps them unsaved until it is done
(#3998, #4022). Keep Analysis Only…, Move To
and Delete… are greyed out on the take the Bench is
recording into. Move To and Delete… are greyed out too on a Full Wind
test's take while the plan that made it runs and its 24 Hours After step
hasn't ended (#4242). On one another station is recording, the status bar
names the station to press Stop on, and on one being played says to
press Stop first, with no question asked (#2870). On one still being
saved, Move To waits, saying "… moves to … once it is saved.", as does each
other take asked for meanwhile (#3678), and Delete…
changes nothing and says to wait (#3663).
Keep in a Watch on a take kept in Unsorted Takes waits too, while the take
is being read, saying "… moves to … once its figures are read." (#4300).
**Note…** picks the take and puts the cursor in its note, showing the note
where it takes turns with the takes. It is greyed out only on a read-only
copy. The take's row has the first line of its note under its figures, dim
and cut short with "…". A note never changes how the take is
read, and the take's kept reading stays kept. Moving the take on show, or
filing it from Unsorted Takes, takes the Watches view to the watch it went
to, and the Bench's card and the status line name that watch. A take
moved or filed under a watch takes, in its `session.toml`, that watch's
name and the calibre, lift angle and beat rate the watch has set (the
calibre's own where the table gives them, as a new take of the watch
starts with), and the take on show, on any station, is read again with
them. Sound, marks and positions not saved yet stay, and the station takes
the watch's settings itself, so they are saved with them (#3669); what the watch leaves unset goes back to what the take was recorded with, where the take has it as the watch it leaves sets it (#4268); any other value stays, picked for the take or set by that watch before it was edited. A take kept as its analysis
alone keeps what it was measured with. A Quick Listen's take with no
wind also takes its hours since the watch's full wind, where that came
before the take, and lets go of them when it leaves that watch (#4236); a wind
set by hand stays, though it is the same (#4509). Keep
Analysis Only… asks
first, saying the take's size and its sound's and what is lost: the take
can't be measured again without its sound, and the Scope doesn't
work on it, while the readings, charts, Steadiness and the Positions Test
still do. Its beat rate can't be changed either, as its beats were read at
that rate: a pick says "This take was kept without its sound, so its beat
rate can't be changed." and changes nothing, and the lift angle can be
changed as on any take (#4079). It then reads the sound once more in the background, with
progress and **Cancel** under the table, whichever tab is on show (closing
the tab it was started from doesn't stop it, #4723), writes the analysis beside the
take, checks it reads back and opens as a take does, and only then puts it in the take's place
and deletes the sound; a take whose session file holds a value no reader
accepts, such as a lift of 95°, is refused before anything is written, the
status bar naming it (#3934); `session.toml` gains `audio = false` and keeps
everything else it says. It works on a take whose `session.toml` names
the whole folder in each recording entry, as the app's own takes do; a
take that lists its sound file by file has the item greyed out, its
hover saying why, as does one whose sound is already gone, one with
files missing, and any take while another's sound is being removed. A take Save Again saves into, one being analysed, or one
whose analysis is being kept is not renamed, moved or deleted until that
is done. **Add Photos…** copies the photos picked (JPEG, PNG, TIFF, or HEIC as
an iPhone takes them, each kept as it is) into the watch's `photos/`,
adding a number to a name already there. Thumbnails are read in the
background, turned the way the camera says, and kept in this computer's
cache folder (never in the Watches folder), so the next start shows them at
once.
Picking a watch, refused while listening, sets the take's name, calibre,
lift angle and beat rate from it; changing them on the readings' cards
changes that take, not the watch. With a watch picked, **Stop** saves
the take into it, as **Save** does, with no question, in a folder named by when the take
started (in this computer's time), never renamed after, so not by its
positions, which it may change as it goes (#1980);
Save Again then saves into the same take, and Save As… still asks. A
note written on the take since stays; where its session file can't be
read and may hold one, the save is refused, saying so (#4004).
The Watches view reads the folder again each time the window comes back
to the front, so a take another program added meanwhile
(`timegrapher watches add-take`, which works while the app is open, or a
sync) is listed without a restart; only takes whose files changed are
read again.
Watches another copy of the app has open are read only until that copy
closes or turns to another folder; this one then takes them over within a few seconds, with no click (#3491). A take open here then shows the masks and positions the other copy saved in it. Where some were changed here too, they stay unsaved, and Save keeps the masks added and brought back in both; positions painted in both are refused, with the reason (#3999). Until then New Watch…, Edit…, Add Photos… and a photo's Delete… are
off, Save refuses masks and positions painted on a take there, says why and keeps them unsaved, the Listen icon says Quick Listen can't keep its take, and Save…
asks where. **New Session**, in the File menu, clears what is shown,
and lets go of a recording opened, listening or not (listening carries
on into the new session, unless closing the kept sound fails). Picking or
adding a watch while readings are on show leaves them as they were
measured: the watch's details apply to its next take. **Keep in a
Watch**, for a recording opened from outside the Watches folder (a lone
file or a take folder), copies it into one of your watches, or into a
**New Watch…**, kept in the new watch when you press its button, asking
only what neither its files, the watch nor the take on show say (its
position, beat rate and lift angle are the ones on show, written with
it; when it started is offered to check); the original stays where it
is. **Keep** stays greyed out until what is asked is given. A copy is
refused at once, saying how much it needs and how much is free, when the
disk would be left with under 1.0 GB; it runs in the background, with a
bar in the watch saying how far it is ("Copying "name": 4.2 GB of 11.2
GB") and **Cancel**, which keeps nothing and leaves the original as it
was. Until it ends, Keep in a Watch is greyed for that take, saying why
(#4829). A copy left part way (the app closed, the computer stopped) is
cleared the next time the watches are opened, an hour on (#1970). A take never
saved, as **Unsaved Take Found…** opens, is saved as the watch's as it goes
in: it gets a `session.toml` with its positions, as recorded, and the
watch's calibre, lift angle and beat rate, where the watch has them
(#4398). So does a saved one with no calibre, only an assumed lift angle and
no other beat rate (#4647). A take keeps a calibre, lift angle or beat rate
its session file gives. Where that names no calibre and has no lift angle, or
only an assumed one, what was picked on the cards before the take was added
goes into the file (#4679).

**Open Recording…** or **Open Folder…** in the File menu first asks where
the recording goes (when there are watches and it isn't in them already):
**Add to a Watch** copies it into the watch picked in the question, or a
**New Watch…** named there, as a take of its own, and opens it there; **Just
Open It** opens it where it is, not in your watches (to add it later, open
it again). Adding asks only for what neither its files nor the watch say:
**Beat Rate**, typed (12000 to 72000 bph) or picked, and **Lift Angle**
(none when the watch, or its calibre, sets them), **Position** (none
when its session file or its file name gives it) and **Started**, the
minute it started in this computer's time (none when its session.json
says; offered from when its file was last written, less its length).
They are written into its session files, keeping the rest of a
session.toml as it was, comments too; a recording with no session file
gets one, as a take recorded here would have, named by when it started.
A take never saved keeps its folder's name and the positions its
`session.json` gives, and takes the watch's settings as **Unsaved Take Found…** does (#4469).
A **New Watch…** made there starts with the recording's calibre, and
with its beat rate and lift angle, from its files or as given in the
question (a lift angle left at the default is not given), except where
the calibre sets them: then the watch's are the calibre's, as Edit…
shows them.

Opening a recording, by **Open Recording…** or **Open Folder…** in the File menu,
a take's **Open** in the Watches view, or the command line, analyses it whole
in a tab of its own, all at once, which is how a watchmaker looks back through a take.
Dropping a file or folder on the window does as Open… does where the desktop
passes drops to the app (Windows, macOS and X11; not Wayland), and nothing
while a question is open. Photos dropped while the Notes pane is drawn go on
the take instead (above). A file that isn't WAV or FLAC, or a folder with
neither sound nor a kept analysis, is refused without asking where it goes.
However it is opened, a watch's take opens as that watch's, whichever was
picked in Watches: the bar, the cards and Watches change to it, and a
calibre, lift angle or beat rate set then goes to it and to no other
(#3662). A lift angle, beat rate (Auto too) or calibre picked on the card is
written to the take's `session.toml` too, so it reopens and lists with it
(#4190, #4225); its `session.json` then says that a beat rate was set, or
Auto. A take `timegrapher record` made is in a session folder that lists it:
that folder's `session.toml` and its other takes' get the pick too, and any of
them open in another tab is read with it (#4499). Where a tab's sound can't be
read again for a new beat rate or calibre, it stays as it was read and the
status bar names it: "DU: still at the old beat rate, as the sound can't be
read. Open again once the sound is back." (#4565) A take of the session whose
folder has been moved away, or has lost its `session.toml`, can't get the pick,
and the status bar names it: "Couldn't save the beat rate to "DU", in the same
session: its session.toml can't be found, so it will open again without the
pick." (#4606) Where no `session.toml` in its
folder lists the recording, none is changed and the status bar says it will open again
without the pick (#4510); a watch the card sets still keeps it. The table of a
test kept in it is read again at that lift or beat rate too, "Reading the
take…" meanwhile (#4211). One in Unsorted Takes opens there. A recording that isn't
in the watches leaves the watch picked as it was, to be kept in it (#1966),
or with **Just Open It** picks none; nothing set on the cards is saved to a
watch.

The beats found in a take's sound are kept in the system's cache folder
(`~/.cache/timegrapher/beats` on Linux, `~/Library/Caches/timegrapher/beats`
on macOS, `%LOCALAPPDATA%\timegrapher\beats` on Windows), so the take
opens again in seconds rather than minutes. A copy is only read back
for the same sound files (each one's place on disk, length, modified
time and sixteen samples of its bytes from start to end), the same
analysis settings and the same build of the engine, and then it is exact
to the bit; anything else, a take moved or renamed included, reads the
sound again. A take
whose files changed in the last two minutes, which may still be
recording, gets no copy. The folder is held to 2 GB, the copies used
longest ago going first, and deleting it only makes the next open slow.
Starting the app with `TIMEGRAPHER_NO_BEAT_CACHE=1` set reads every take
from its sound. Opening without a window, the command line and the MCP
server always read the sound.

When viewing a recording analysed as a whole, known jumps in its beat log also
bound each reading. Saved position and settling boundaries add to those cuts;
they do not replace them. Earlier and later pieces remain available to inspect.

Every other pane's own settings sit in a toolbar across the top of the
pane, one row, with the pane's **?** at its right. The toolbar is a row
of icons, each naming itself and saying what it does on hover, in the
words this guide uses: a switch is an icon that stays pressed, tinted,
while it is on; a choice between two settings is one icon showing the
setting in use, and a click changes to the other (the Paper Strip's
Direction is the exception: a two-part control, **Down | Across**, whose
words name it with no caption before it, "Direction" in its hover); a choice of more is a row of icons with the picked one tinted.
Icons are for what can be clicked: a setting that holds a value (Width,
Length, Settle, Span, Beats) shows its name in words before
its field, with the same hover; a search box keeps the magnifying glass
beside it. **Start Test**, **Start a New Test** and **Copy** keep their words
beside their icons. When the pane is too narrow for every icon, the last
ones fold into a **…** menu at the row's end, in words, as a Mac toolbar
does, and come back out when the pane is wide enough again; the pane's
plot never gives up room for its tools, and with everything in the row
there is no **…**. Every
pane but the Watches and Power Reserve panes has **Export…** (an arrow rising
out of an open box, as Share is drawn on a Mac) in its toolbar, which saves the pane as a picture: a PNG of it as it is on the
screen, or, with a name ending `.svg`, an SVG drawing whose lines and
text stay sharp at any size. A name with
neither ending gets `.png`; a file already there under that whole name is left as
it is, the status bar saying so.
In the picture the pane's name (with its own averaging time, if it has
one) and the charts' key take the place of its controls. The save starts
in the folder last chosen for a picture, else in the folder of the
recording last opened; the app forgets both when it closes. Titles and
labels are in Title Case. Across the top, the readings (above), and below
them the panes. Along the bottom, the
status line. Every card, pane and reading has a **?** beside its name: resting
the pointer on it shows the plain answer in a line or two, and clicking it
opens the whole explanation in place (click it again, or anywhere else, to
close it). Every setting gives a short hint when the pointer rests on it. Before anything is
open, the Paper Strip says where to start: **Listen**, on the Listen card,
listens without picking a watch, and Save keeps what it heard; for a
watch's history, **Watches** at the top lists your watches, to pick one
and then Listen, Positions Test, Dynamic Poise Test, Complication Test
or Power Reserve Test, each take saved
into it, or to add one with New Watch…; and recordings and folders open
from the File menu, analysed all at once. While a recording is being
analysed the Paper Strip shows how far the analysis has got, in hours of sound and time
left, with **Cancel**; a problem shows in the status bar behind a red
failure icon, its
whole message and Dismiss a click away, so nothing in the window moves. The status bar holds one message for every
tab, led by its station's name on the others'; but why a station's
listening stopped by itself (its input went, its stand couldn't turn, no
beat heard) stays on its own tab, any other station's message, or its own
"Saved", after it,
until something else is said or done there (#4372). A recording that can't be opened leaves the one
shown in place. The app follows the
desktop's light or dark setting (Appearance, in Settings, overrides it),
and uses the Inter typeface with figures of even width, so readings don't
shift as they change. A name or note in letters the app has no font for,
such as Japanese, Chinese, Korean or Arabic, is drawn in one of the
computer's own fonts, found the first time such a letter is shown. Where the
computer has none, the letter shows as an empty box. Arabic letters are not
joined, and run from left to right. A watch report is written the same way,
and its file holds only the letters it uses, of fonts whose makers allow it.

**A folder of segments.** A long take saved as segments (the recorder's
hourly files, or an overnight run split into 10-minute FLACs) opens as one
recording: **Open Folder…** in the File menu, or the folder's path given to the app
when it is started from a terminal (`timegrapher-app FOLDER`; see
[Without a window](#without-a-window) for its name in each download).
A saved take opens from its own folder or from the folder it was saved
into, when that holds just the one take; with several, the message names
them so one can be picked.
Its WAV and FLAC files are joined end to end in the order its
`session.toml` lists them as `[[recording]]` entries, with any it doesn't
list after them; without such a list, in natural name order, where a run
of digits counts as a number (`part2` before `part10`, `take_part01-099`
before `take_part02-001`). The files' dates never change the order, but
when a file was written earlier than the one joined ahead of it by more
than that file's own length, the window says so, so a wrongly named file
can be spotted. A 16-hour night takes some minutes to analyse; the
window shows the hours done, the time left and the files in order, and
Steadiness then covers the whole night.

**Readings.** The **Calibre** card gives the beats per hour the
readings use: found from the beats while its beat rate is Auto ("Auto
28800"), or the one set there or by the calibre. Rate (seconds per day gained, +, or lost, −), amplitude (degrees) and beat error (ms), each a
fit over the last few seconds of beats (10 s by default, or 2, 4, 8, 12, 20, 30
or 60 s; the setting is Average Over, on the Listen card). Early in a session, or after a break in listening or a gap of
more than 2 s with no beats, there are fewer seconds of beats than asked
for: the readings are fitted to the beats there are, and the rate's hover says so
("190 beats in 24 s of 1 min"); they never fit across a break or gap, since the watch may have
been moved or have drifted meanwhile. Average Over is one setting for the
whole app: the panes that average (the Paper Strip's Rate Line, guides
and overlays, the Tick Tock Profile, Charts and Distributions) all
average over it, and have no time of their own. A new Average Over, lift
angle, position or mask moves the cards at once; the charts are read again
in the background, their old curves on show until then, and when that takes
more than 0.5 s the status bar says "Redrawing the charts…" (#3535). The cards follow the
Paper Strip: with the strip moved back off the newest beats, Rate,
Amplitude and Beat Error and their sparklines are read over Average Over
ending at the strip's newest edge. The strip's own label says when
("at 0:40"), and each figure's hover says it was set by the Paper Strip;
the status bar stays live. Where a stopped take has sound after its last
position's reading ends, as a test cut short does, the cards, the Tick Tock
Profile and the Scope end with that reading, and the hovers say when (#4186).
Under 10 s, amplitude and the unlock beat error
are read over the last 10 s instead, since a shorter span holds too few
lift readings; rate and the drop beat error keep the time chosen, and the
Amplitude and Beat Error hovers say so (#1951). Where fewer than 60% of
those 2 s windows found the amplitude or the unlock, that figure is read
over the last minute instead, or since the latest break or mask, its hover
saying how far back; where fewer than 3 of those found it, it isn't shown,
and the beat error is the drop's (#3977). The Amplitude hover then says how
many of them found it and how many it needs (#4161). The big amplitude is the average of the two
swings, in whole degrees, with a ± figure: the standard error of the
median of its 2 s windows, estimated from successive window differences
and widened for the windows' lag-one correlation.
It is model-based precision, not accuracy: a wrong lift angle moves
every amplitude together (1° of lift angle moves it about 4°).
Its hover gives the amplitude from the ticks and from the tocks. The sound can't tell which beat is
which pallet, so each take starts positive: the beat that comes late
over the take's first few seconds is called the tick, listening live and
reading the saved take alike (nearer no beat error than 0.1 ms, the first
beat heard). A beat error that reads negative later turned over in the take. The big beat
error is timed from the unlock, as tg measures it (checked against tg
in the regression tests); its hover gives the beat error timed from the beat as a whole,
nearer the drop, which is the gap between the two lines on the strip.
Beside the rate, when it is at least 0.05 s/d, is its ± figure: the
estimated standard error from short-window rates, scaled to the averaging
time. It is not the covariance error of the fitted beat-time slope.
The rate's hover gives how many beats the readings used and
the jitter: how far single beats land from a steady line within 10 s
windows (the windows' median robust standard deviation, in microseconds),
which is the spread of the dots across the strip; smaller means less
scatter. Noise, a muffled sound and the stand add to it as well as the
watch. The **?** on
each reading explains it at length.

**What limits a reading.** Each figure carries its ±, worked out as
`analyze` and `session` work out theirs (`timegrapher_core::measure`),
over the averaging time. These are model-based precision estimates, not
bounds on total error or measures of the watch's true variation. Window
readings that follow one another are counted as fewer independent ones,
from their lag-one correlation; memory of another shape can still make
the estimates too small. The
[precision assumptions and probes](../research/measurement-precision.md) explain what
is calculated and what has been checked. The amplitude's and beat error's ± are the
standard errors of their 2 s windows in the averaging time. The rate's ±
is the scatter of the 10 s rates from one to the next, over how many of
them the averaging time holds. A rate that drifts over minutes, as it
does while a watch settles after a move, doesn't widen it, since the
reading is about the last few seconds (#1950). Each
± takes its scatter from at least 30 values: a reading with fewer borrows
it from the 30 nearest in the take, so the rate's ± waits for about
5 min of beats and the others for about a minute (#1470). The Rate
figure's hover says how many of the 30 there are so far, and once there
is a ±, how many of them are this run's own. What the ± can't show is named, as a
plain fact, in a chip with its sentence on hover: beside the reading's
caption when it limits that card alone, and otherwise once, in a chip in
the status bar headed "About the readings shown:", #1975 (a click keeps it open, as the ? does; with several, the chip
shows the first and how many more, "12 s of Beats +1", and the hover
lists them all; with no room for its words beside the caption, the
caption's hover gives them): "12 s of beats" when the beats span under 10 s, "540 of 600
beats" when under 95% of the beats expected were found, "3% clipped"
when over 1% of beats clip (amplitude and beat error), a beat rate set that differs from the one heard, and breaks
in listening in the stretch (such as the computer sleeping). Chips are in Title Case ("3% Clipped"). No chip says the lift angle is assumed:
when no calibre or lift angle is set, the hover of **Lift** on the
Calibre card, at every card size, says every amplitude is worked out
from the default 52°. The cards give their units short:
s/d and ms. On the beat error, a reading of an opened file whose Tick
and Tock were named by the beat count across a break says so ("sides
named by count", with the number of breaks in the hover). A masked
stretch in the averaging time reads "6.8 s masked". Once stopped, each figure's hover also gives the whole take in the
position the watch is in, settling left out, as `timegrapher session`
reads it (core `session::measure_masked`, the time in other positions
masked): the rate fitted over every beat (from 35 min heard, the time
the watch gained over the time heard), the amplitude and beat error
the median of the 2 s windows, each with its ±, and the 5th to 95th
percentile of the 10 s rates and of the 2 s amplitudes. Where the beat
error's sign differs either side of a cut (a break, a jump, a move or
its settling) in that stretch, it combines the sizes either side, as
`session` does, and says the "whole take is given as a size: its sign
differs either side of a cut". The whole take's hover also names the
breaks it is read across and, on an opened take whose Tick and Tock
were named by the beat count across them, says so, as `session` does.
Where the whole take has no amplitude because its sides read out of
range, the Amplitude hover says so, with the lift angle and the range
(#2875). No reading is graded. That the input's clock hasn't been measured is
said while listening in a chip on the Rate card, **Measuring Quartz
Correction** (see True Clock), and in the Rate's hover on a stopped or
opened take. When the beats found don't come at regular intervals (their
timing scatter is 2% of a beat or more, `beats::watch_heard`, as
`analyze` uses), the cards show no figures, only **No regular beat found
(timing scatter 8.6 ms, 5.2% of a beat)**, or, where the scatter is half a beat
or more (no line through beats numbered at one period leaves that much, so
the beats were miscounted), **No regular beat found (the beats found are too
scattered to time)**. Where the beats were regular but no run of them
between pauses lasted 10 s, they show **No regular beat found (the beats
were regular, but no run of them lasted the 10 s a reading needs)**
(core's `measure::too_short`, #2257). On Auto, where listening never
locked on and the rate was only guessed, a scatter of 0.35% of a beat or
more shows **No regular beat found (the beat rate was only guessed, and
the beats found are too uneven to tell from noise)** (core's
`NoWatchReason::RateGuessed`, #3894). With no beat rate and beats found,
the hover ends with what helps, whichever the reason: "If a watch is
running, set its beat rate, or bring the microphone closer." (#4143).
When nothing in the take has
had a regular beat after its first few seconds, the strip shows the
sounds that might be beats as faint dots, under the line **No regular
beat found yet. The faint dots are sounds that might be beats.** Once
stopped or opened, the line starts **No regular beat was found anywhere
in this take** (#2777). Nothing
is measured from them; the readings and charts appear once a regular
beat is found. With nothing heard at all, one card says so in the
strip's place. With beats heard but no faint dots to draw, that card
gives the no-regular-beat sentence, with its reason's hover as on the
cards: while listening it
says the readings and charts appear once a regular beat is found, or,
where the watch is heard at another beat rate than the one set, to set that
rate on the Calibre card or check that the right watch is picked (#3743); once
stopped or opened, that no regular beat was found anywhere in the
take (#2119).

**Long takes.** Listening carries on while the window is hidden behind
other windows, minimised, or with the screen locked or switched off: the
sound is saved and read as it comes in, on a thread of its own, so the
window shows everything heard as soon as it is back. The exception is
Save, Save Again or Save As copying the take: meanwhile the sound waits
in memory, and is saved and read once that is done. With **Keep Awake** on (in Settings, under
General; it is on unless switched off), the app asks the computer not to go to sleep on its own while it listens or runs a test plan;
the screen can still lock and switch off as usual. Off, its caption reads "Off: the computer can sleep while listening, except in a Power Reserve Test." If the system refuses while the app asks (Keep Awake on, or a Power Reserve Test running), the caption says so in its place. When the sound's own timestamps jump by
more than 5 seconds (as when the computer sleeps: a laptop's lid closed,
Sleep chosen from a menu, or Keep Awake off), the app leaves the jump out
of the take as a break, keeps listening, and a
message gives the length of the jump. When the computer falls behind
reading the input for a moment (a glitch the input carries on after), the take is not
stopped: the moment is left out as a break, so no reading reaches across it,
and a message says so. The saved take lists the sound lost there, measured
from when the sound arrived in the second either side; under half a
millisecond is listed as none. Time lost with it that shows in the
timestamps is still found as above. Windows also reports a glitch when a
microphone's clock runs a little fast of the computer's and a block of sound
(10 ms) has built up: that block comes early with no sound missing, so it is
no break and nothing is said. On Linux the app asks the input for
sound in reads of 0.1 s, and keeps two in hand, so a computer
busy elsewhere for up to 0.1 s loses none. On Windows it asks for 0.1 s of
sound to be kept in hand, and to take it in ahead of its other work; if
Windows refuses that, it listens on all the same. A shorter hole (a dropout in the
sound, or a knock that costs part of a beat) shows in the beats. It is a
jump when the first beat heard after it is more than a quarter of a beat
off the count, when it follows a stretch too quiet to follow, or when the
timing of both sides steps by more than 4 ms, and by about the same, as a
whole recording's reading finds one. The watch can make that step itself,
its beats falling behind with no sound lost, and it counts as a break
all the same. A step is found ten or more beats
after it, and the chart points read since are dropped; after a silent hole
one can show up to 4 s after the sound returns, even when no beat was
lost, as the silence leaves the 4 s of sound the beats are found in. No
reading or amplitude window reaches across a jump. Tick and Tock are then
told apart by their sound, the first 16 good beats of each side after the
jump against up to 32 before, so they keep their names; a whole
recording's reading makes the same check on the same beats. Until they are,
the beat error, each side's amplitude and the Tick Tock sound are left
out, and so they are in a stretch between two jumps too close together to
check. When the two sounds are too alike to tell, or fewer than 16 good
beats a side were heard before the jump, the sides follow the count, as in
a whole recording and at the start of every session. A hole that costs
close to an odd number of beats can leave no step to see, and then Tick
and Tock swap unseen: within 4 ms more than the beat error of it, or three
times the beat error if that is more (4.5 ms at a 0.5 ms beat error, 9 ms
at 3 ms), as in a whole recording, or anywhere within a quarter of a beat
of it when the beats just after the hole are too ragged to show the step.
The same check follows a change of position. The app's log notes every ten
minutes that listening is still going.

**Test Plan.** The Test Plan pane (#3062), hidden to begin with, first
under Tests in the icon bar and the View menu (its icon dominoes), runs
several tests in turn, on a station's stand or by hand. Its
toolbar has **Plan** (the plans kept on this computer, app-wide, in
`plans.json` beside the settings, then **Edit Plans…**, which opens
Settings › Test Plans), and **New Test**, which sets the plan up on a clear
Bench and starts nothing (**Cancel Test** in its place until it starts),
then its "?". The body is the plan's title line ("Morning Check · 5
steps") and a row per step, its kind and setting, its state at the right
at 2560 and 1000 points wide and under the settings line below 1000:
"Done 10:41 · 1:12:30", "12:05 of 2:00:00", "After step 3", "Due 24 h
after winding" ("After step 2, 24 h or more after winding" where the steps
before it last longer, #3429), "Never starts: the plan ends when the watch stops", "Not
run", with ✓ in place of its number for a step done and the number on a
blue disc for the one under way; before the start
it says "New Test sets the plan up on a clear Bench.", then, once it is set
up, "Wind the watch fully, put it in the clamp, then Start Plan on the
Listen card.", or, while Start Plan is greyed, why, after a warning mark, in
the words of its hover ("Pick the watch in Watches first: a plan keeps each
step's take with it."; #3530), or, while another test runs, "Another test is
running on this station. Once it ends, New Test sets the plan up." (#3431). A step waiting on its Until says so under its row, with
**Continue** for Until Continue (also on the status bar); a position that
gives no amplitude is named, "no amplitude read in CR yet" (#4689). While the plan
waits to start a step, its station's stand is listed every 2 s
(`stand::pairing::LIST_EVERY_S`, which opens no port), and one unplugged is
said under the plan's title, after a warning mark, and on the status bar:
"Station 1's stand isn't connected. Step 2 needs it." It goes once the
stand is plugged in again (#3863). So is its microphone, "Station 1's
microphone isn't connected. Step 2 needs it.", looked for every 5 min and,
once gone, every 10 s
(`stand::pairing::MIC_LIST_EVERY_S`, `MIC_GONE_LIST_EVERY_S`, #4245). Plans are made
and changed in **Settings › Test Plans** (`app/plan_cards.rs`): a card per
plan, 700 points wide, up to three across and centred (one card takes
the width below that), then a **New Plan** tile.
A card has the plan's name (changed in place, refused if another plan has
it), **Duplicate** and **Delete** (asking first), two lines per step
(its number, kind and setting, with ↑, ↓ and × at the right, × greyed on
a plan's only step; then, under the kind, a Cycle's Until and its number
or note, then Settle and Each Position, on one line at every width) and
**Add Step**; every change is kept at once. Steps: **Positions Test** at
**Full Wind** or **24 Hours After** (due 24 h after Start Plan; a plan with
one and no Full Wind Positions Test before it is kept but can't start);
**Dynamic Poise** (its eight stops); **Cycle** (#3272), its positions
(any of the ten) and its Until, from core's `plan::until`: for a time (80 h
at most, as long as a Power Reserve Test runs, #3632), until hours
after winding (either typed as hours or as a length, "30 min", or picked
from the box's ⏷, as Settle and Each Position are, #4686), until it is under an amplitude ("until the verticals
average" when it visits a vertical), until it has fallen some degrees from
full wind (70° to begin with), until Steady, until it stops, or until
Continue (with a note shown while it waits). After
Until It Stops no step starts before the next Full Wind pause; and
**Pause** (#4789, core's `plan::pause`): the plan waits, listening to
nothing and recording nothing, until **Resume**, showing a message of 200
characters at most (`NOTE_MAX`). It is set to **Once**, or, before a Cycle
through two or more positions, to **Before Each Position**, which runs as a
pause and a one-position Cycle for each (`Plan::laid_out`; no pause first
where the plan would begin with it), so the card says "Runs as 11 steps"
and the pane lists all 11. With **Full Wind** ticked its Resume is the
watch's new wind: every step counts from, and reads visits since, the
latest wind before it (`Run::wound_for`), and a step the watch stopped in
goes on to the next such pause, the steps between "Skipped: the watch
stopped". The pause shows on a sheet (what to do, "Resume starts step 3:
Dial Down for 24 h.", "Paused for 3 h 12 min. Nothing is recorded until
Resume.", **Later**, which Esc is too, and **Resume**, which Return never
presses), on the pane and on the status bar, each with Resume; the window
asks for attention once when it isn't in front. A Cycle, of one position too, runs as the
Power Reserve Test does, its stand's servos read back in each position. Each
step keeps its own Settle and Each Position and runs with them (core's
`plan::Step`). A Cycle in one position shows neither: it is read in 5 min
stretches after a 20 s settle (`plan::HELD_STRETCH_S`, #3706), which
`Run::new` writes into the run's copy of the step, and a run made earlier
keeps the times in its file. A Cycle and a Full Wind Positions
Test each keep their own positions, picked on the plan's card with the one
picker (below, beside New Test; #3705), and never read the Positions
Test's or the Power Reserve pane's; a 24 Hours After step runs those of
the Full Wind step before it, its card saying "The positions of step 1". A
plan kept before #3705, whose Full Wind steps and "Positions Test's list"
Cycles followed the pane, is given the positions the pane holds the first
time it is opened, and written back (`PlanStore::open_at`). A plan kept
before #3272 loads its Hold a Position steps as
a Cycle of that position and its Run Down steps as a Cycle until it stops,
and a step kept with no Settle or Each Position takes the app's. **Start Plan**
on the Listen card starts the plan set up, the watch counting as fully
wound then; it is greyed, its hover saying why, with no stand picked for
the station where a step has to turn the watch (`plan::pause::needs_stand`:
none does where each step holds one position and a pause comes wherever it
changes; the watch is then put in each by hand), a 24 Hours After step with nothing to pair with, a Cycle
kept at Current Position Only before #3705 (core's `plan::needs_positions`,
hover "Step 2 needs its positions: choose them in Settings, Test Plans"),
a Cycle until fallen with no step
sure to visit its position within 2 h of the wind (core's
`plan::needs_reference`, hover "Needs a visit in DU within 2 h of the
wind: …"), a
stand that isn't set up (core's
`stand::turn::Turner::unready`, the check `Turner::open` makes; hover
`plan::words::STAND_NOT_SET_UP`), or
no watch picked. Each step runs as core's `plan::next` says: a test
through the bench's guided test, its stand turning the watch; a Cycle, one
held in a single position among them, as a Power Reserve Test
(#3525); a 24 Hours After step waiting for its time. A change made during
the wait and not saved (a lift angle set on the last take, masks on a take
opened from the Watches folder) is saved before the next step starts, with
no question, as nobody may be there; one to the plan's own take that can't
be saved stops the plan and stays on the Bench. One to another take that
can't be saved is let go, and the status bar says why as the step starts
(#4133). Masks on a recording that
is no take in the Watches folder aren't saved, and nothing is written
beside it (#3915). Each step
keeps its own take in the watch the plan was started on, even where
another watch's take was opened during a wait (#3642), its session file
naming the run; with that watch not in the Watches folder any more, the
plan stops, saying so. The
listening thread follows the plan too, so a step starts and ends when
due with the window hidden (#3424). A plan stops, saying why, when a
step's input or recording fails, a Cycle ends at the Power Reserve
Test's time limit with its Until not met (#3421), a Cycle hears no beat in the
10 min after its stand arrives, or by the time its time is up with a minute
or more listened to (core's `Heard::unheard`, #4687), or a Positions Test or
Dynamic Poise heard no regular beat in any position (#3870), its takes
kept. It stops too, saying so, when a step's take couldn't be saved
(#3960). Each step after the first take listens at the beat rate set for the
plan's step before it (on Auto, on Auto again), or one picked on that step's
take since, though the watch was given another (#4243). The
run file in the watch's folder notes when each step began and ended
and which take it kept. A Cycle's Power Reserve Test keeps the true time
from the run's wind to its first beat, the stand's first turn and any
E-STOP in it included (#3853; `power_reserve::Results::wind_s`,
left out of the file at 0), and its power reserve, title and library line
count from the wind (`Results::reserve_s`), the pane saying so
(`Results::measured`; #3272). **Stop Plan…** asks "Stop the Test Plan?", Keep
Measuring the default (Keep Waiting while no take is being made); stopping
keeps every step's take and starts no more. From its start to its end,
between its steps too, the Position card shows where the plan has the
watch and is greyed, and so is New Test in every test's pane, each hover
saying why. The plan runs only while the
app is open: Quit, or closing the window, asks Stop Plan…'s question
first, on the plan's station, and closes once the plan is stopped, also
when the stop can't be written to the watch's folder (#3664). A paused
plan isn't asked about: it stays paused in its run's file, with its station
and the visits its rules can still need (`plan::pause::Kept`), and the next
launch has it paused still, the one exception to what follows (#4789). **After a cut** (#3198: no Resume): at launch the app ends
every run it stopped in, as Stop Plan would have (core
`plan::interrupted`: the step under way, ending or due; when it stopped,
the latest time the run notes or the end of the sound of a take of the
run, which records into its folder in the watch as it goes, never the
launch; and the step's take, which is kept). The run then opens as saved:
its Takes list row says "Stopped · 2 of 5 steps done", and the row's
hover gives the step it reached as "Stopped 03:00 · 41:00". A copy that only reads the library
(another copy holds its lock) ends none; the next launch that holds the
lock does. A copy that takes the library over ends none either: the
other may only have turned to another folder, and still run the plan.

**Open Run-Down** (#3272 step 3, #3437, Hugh 199, Hugh 213, Norm 246): under an
ended run's rows, where two or more of its Cycle steps on one wind have a take
(`plan::run_down::offered`), hover `run_down::OPEN_RUN_DOWN_HINT`. **Open** on the run's row in Watches does the
same from the run's file in the watch's folder, so a run opens after another
plan or a new launch too. Only Cycles are read (`plan::run_down::read_steps`), those of the
latest wind with two or more, the others named as left out,
never a Positions Test or a Dynamic Poise. It opens in a tab of its own, named for the plan, as a
take does (#4685); a run already open is read again in the tab it has. It writes a Cycle's results
still waiting for the disk first, and opens nothing while they can't be written
or while a take of the run is being saved.
It reads the takes off the window's thread (`plan::run_down::read`: each opened
whole as every surface opens a take, its visits from its results or, for a
Cycle in one position cut before they were written, from its session file),
bringing the Power Reserve pane into view, which says `run_down::reading`
("Reading the run-down of Morning Check…") and nothing else until the read
ends. The pane then shows the caption (`run_down::caption`: the true seconds
from the wind, `run_down::run_s`, the last Cycle's own power reserve where it
has one, worded by `power_reserve::run_text`) and each Cycle's hours placed at
their hours since the wind (`placed_hours`, by `hours_since_wind`; a take with
no wind given is left out), the exact time from the wind in the
take's results used before the session file's tenth of an hour (#3747); the
caption there adding what those hours are the mean of
(`run_down::hours_caption`: "· Mean of 6 positions"), rows named "20.3–21.3 h"
and gaps between takes left as gaps. Where the Cycles differ in it, each row
says its own instead, "20.3–21.3 h · DU" or "20.3–21.3 h · 6 positions"
(`Placed::label`, #3748). Once the run is read the Isochronism pane comes into
view, its row grown to show its plot as an opened run's take grows it; until then it says
the same reading line. It shows the run's own caption, which counts the takes read,
then, as the Power Reserve pane does, any step not read: its take no longer in
the watch's folder, a take with its folder's name whose session file doesn't
name this run and this step (`plan_run`), such as another watch's begun in the
same minute and moved here since (#3932), or a Cycle through several positions cut before its results
were written, whose session file names only the first (`RunDown::unread`); then
any step at another beat rate (`RunDown::other_rate`); then each position's
curve over the takes joined, each on its own clock with every seam a cut
(`joined::join_parts`), read at the run's last Cycle's rate, with no walk. It
stays until its tab is closed.

**Positions Test.** The Positions Test pane, a hidden tab beside the Tick
Tock Profile to begin with (its icon is a die showing six, one face for
each position), leads through the six (or ten) positions in the app's order: Dial Up,
Dial Down, Crown Down, Crown Left, Crown Up, Crown Right. Its toolbar
has **New Test**, which sets a test up on a clear Bench and starts
nothing (sound not saved is asked about first, and a Quick Listen still
listening stops once asked; while a watch's take listens, New Test is
greyed in every test's pane, its hover saying why, #3730): the pane shows, the Position card reads Dial
Up, where the test begins (with a stand on the station it goes on saying
where the stand is, which Start Test turns, #3446), and the status bar says "Positions Test ·
… · Ready" (the Listen card says Ready beside Start Test, or in its hover where it is narrow; New Test in any test pane shows the readings if View has them hidden, so Start Test is in view). **Start Test** on the Listen card then starts it;
**Cancel Test**, in New Test's place, leaves the Bench as it was, the
Position card back where it was; so does Throw Away on the test's take (with a stand, the card stays where the stand has the watch, #3447). Beside New Test, a **Positions** picker, its button the count, picks the
test's positions (#3705): a button for each usual set (**Dial Up/Down**,
**4 Verticals**, **6 Positions**, **10 Positions**), then a tick box for
each of the ten, in the Position Names chosen, and under them "In this
order: …". The order is fixed (core's `plan::picks::ORDER`: the
horizontals, then the uprights 45° apart round the dial), a tick takes effect at once, a click outside closes it, and the
last one ticked is greyed ("At least one position stays picked"). It is
kept in the settings (`test_positions`), greyed while a test runs and for
a 24-hour half, which runs its full-wind test's positions. Every figure of
the test is over the positions picked: the largest difference says how
many ("Largest Difference over 2 stops"), and one that needs positions not
picked has no row or line: Horizontal needs both dial positions, Vertical
the four of the six, and vertical less horizontal, Im and Ie all six (Im
and Ie in both tests; Norm 262 on #3705). A take of a test of positions
picked, not the six or the ten, opens on its own table as the test kept
it, as a 24-hour half does. The charts list each group's positions in the
order of the table beside them: the test's own, or the card's for This
Take. Before #3705 a list of the user's own, My List, could hold tilt and rotation angles typed for a stand: such a take
still opens and reports as it did, each typed stop a row and a lane of its
own, never one of the named positions even on one's angles, in no
horizontal or vertical figure, kept as `Wrist Out (tilt 30°, rotation
90°)`; the 24-hour half of such a test can't be run ("This test has typed
angles, which are no longer measured"). For a
watch, **Wind** picks **Full Wind** (just after winding) or **24 Hours
After**, set against a full-wind test picked each time in **Compare
With**: it lists the watch's own full-wind tests from 12 to 36 hours ago,
newest first, each with when it began and what it measured ("6
positions", or "Dial Up only" for a test stopped early), and **From a
File…** below them loads saved results instead. Start Test is greyed
out, its hover saying why, until one is picked. With no watch, **Load
Full Wind…** loads the full-wind half from a file. Then **Settle** and **Each Position** (the seconds the watch
settles after each turn and is then measured: 20 s and 60 s unless set
otherwise, kept between runs, 5 to 600 s and 20 to 3600 s; each is a
field to type in with a menu of common times beside it, 10, 20, 30 and
60 s for Settle and 30 s to 5 min for Each Position, which only the
guided test uses), and **Save
as CSV…**, **Save as Text…**, **Copy** and, after a test just after winding, **Save
Results for 24 Hours…**. The pane can be shown with nothing listened
to yet.
Start Test starts listening and brings the pane to the front. While it
runs the status bar reads, for instance, "Positions Test · Dial Down
(DD), 2 of 6".
A banner at the top of the pane, held there while the charts and the table
scroll under it (#2153, #2180) unless the window is too short to show some
of them below it, names the position and shows a progress
bar while the watch settles and is measured. A small drawing at its left
shows the watch as it should be seen: the dial or, for Dial Down, the case
back, the hour at the top written over it, and the crown on its side. While
the test waits to be turned, the drawing shows the next position with an
arrow for the move (over, up, or round the way it turns). Each face, hour,
crown side and move is core's `pose::pose` and `pose::turn`, the same for
the Dynamic Poise test's eight stops. The banner then says which position
to turn the watch to; press the button naming it (**Start CL
Measurement**) once it is there. **Restart DD Measurement**, naming the
position just measured (or the one under way), settles and measures it
again, after a knock for instance; **Pause** holds the test, leaving out
what the position measured so far, and **Resume** settles and measures it
again from the start. **Stop Test…** on the Listen card asks first, with
**Keep Measuring** the default: **Stop Test** ends the test and stops
listening, keeping the positions measured so far in its table (a position
measured while the watch waits to be turned keeps its row) and the take as
at any Stop. Once the sixth position is measured and read, the test ends
by itself the same way. The banner then stays, titled "Positions Test
done", with **Restart CR Measurement** for the last position for as long
as the take can carry on listening: listening carries on in the same
take, the last position's measured stretch and the time since the test
ended are marked Not Used, and that position settles and is measured
again, the test then ending by itself as before. A new take, a take
opened, or anything else that ends the session takes the banner away,
and so does a test plan for as long as it runs, its waits included (#4246).
The Dynamic Poise Test does the same; the Complication Test does not.
Each banner button keeps its own place, as wide as
the widest it holds, so none moves as the test moves on. Only
the measured seconds in each position count. From the moment the test
starts, the strip, its track and the charts mark the test's
phases, Dial Up included, each in its own grey: **Before Test** over the
sound before the test began (left plain, with a line where the test
begins), **Settling** over each settle (a light shade), each position's
measured stretch (the darkest shade, named by the position), and **Not
Used for Positions Test** (hatched) over the time after a measurement
while the watch is being turned, over a measurement given up for a
restart or a pause, over the pause itself, and over the part of a
position measured when the test was stopped. Beats outside the measured
stretches are drawn faintly. The marks stay after the test until a new
test or a new session. Each position is a stretch of the one session, as
any change of position is, so the strip and charts mark them and a saved
session keeps them for `timegrapher session`.

**The table for every take.** With no guided test, the pane shows a
table for the take on show or under way, filling in as the Current
Position card is pressed, so a free take becomes a partial or full
positions test:

- **Columns:** Position, Duration, Rate (magenta), Amplitude (violet) and
  Beat Error (amber), each figure with its ± after it where core gives
  one ("+2.1 ± 0.3", as the table under a test writes it).
- **Duration** is the time marked in the position, less the Settle at
  the start of each stretch and less masked time.
- **A run turned through positions on a stand** (a Power Reserve Test, or
  a test plan's Cycle step) reads each position over its own visits, each
  from the end of its Settle to the next turn's start, as its record keeps
  them (core `power_reserve::cycle::measured_in`, #3414), since its session
  names only the first position. So do Compare With and the take opened
  again. What the E-STOP holds adds nothing, live too, and a run ended
  while held ends its visit where the hold began. While it runs, the row
  the stand holds the watch in is the one lit and, at each visit, the one
  counting its Settle down.
- **A take whose session file lists its whole folder and files in it too**
  is read to its end as one position where they all give the same one, here
  and in Compare With, and gives those figures in its row in Watches (core
  `take_context::listed_positions`, #4621, #4629).
- **The opening stretch,** before the first move, has no Settle cut from
  its start. If the take then moves on and that stretch lasted no longer
  than the Settle, it is the watch being handled: nothing of it is read,
  the take's Watches row doesn't list it, and the take saves it reading
  nothing, as `timegrapher session` reads it (core `take::handled`, #1980).
- **Readings** show once a position has 10 s. Under that it reads
  "Under 10 s"; a position never marked reads "Not marked". A position
  whose every stretch ended within its Settle (moved on, or the take
  stopped, before it settled; the handled opening stretch too) reads
  "Ended in Settle", its name's hover saying where it was marked and
  ended; on the strip that whole stretch is a settle band, live as
  reopened, whose hover says "Dial Up (DU) ended in Settle, 13 s: not
  read" (core `take::ENDED_IN_SETTLE`, #2159).
- **The position settling** while you listen, after a move, says the
  Settle counting down in its Duration cell, "Settling, 25 s" (core
  `measure::Wait::Settling`, its hover the cards' sentence), from the
  same count the Rate, Amplitude and Beat Error cards show, and then its
  time climbing. Until the next table read gives it time it keeps
  "Settling, 1 s", never "Not marked". A position already read keeps its
  figures; only its Duration counts down. A 45° stop is listed from its
  mark. Stopped or opened there is no countdown, and a guided test's row
  keeps its own "Settling…" (#2966). While the stand still turns, or is held
  by the E-STOP, the row shows the whole Settle and its hover says the
  settle isn't counted yet (core `measure::SETTLE_NOT_COUNTED`, #3975).
- **A run turned through positions on a stand** settles after each turn as
  a move does, the first turn from Start Test too (#3484, #3720): from the
  turn's start to the end of the Settle the
  cards say "Settling, 5 s", the strip has its Settling band, and no
  reading or trend point uses those beats or reaches back across them
  (core `power_reserve::cycle::settlings`). After a turn that failed they
  settle once more, then read on. The take keeps that stretch, or that of
  a turn the run was stopped in, as `cycle.lost_s` in `power-reserve.json`;
  its end can lie past the end of the take.
  While the stand asks, before that first turn, whether it matches its
  drawing, the cards and the strip say "Position Not Known" instead.
- **Info**, pinned at the toolbar's right, opens a panel with those two
  rules, what Duration leaves out and when a position shows readings
  (#1528). A test's own table has no Duration, so with one on show the
  panel leaves that out; for an opened take it gives the settling that
  take was read with, as the Settle field does (#4369). It stays open or shut across launches.
- Under the tables is one line, the next thing to do: with nothing yet,
  "New Test leads you through the six positions."; with full-wind
  results loaded, what the next test does with them; after a full-wind
  test, how to start the test 24 hours after winding. The steps are in
  the pane's "?".
- **Average** and **Largest Difference** follow once two positions
  have readings: the average rate, amplitude and beat error over the
  positions read (with "n of 6" in Duration), then the highest of each
  less the lowest.
- **Under the table,** the lines the table under a test gives (#2917),
  from the same core values over the six: the largest beat error with
  its ± and position (core `StateIndices::beat_error_max_words`),
  vertical less horizontal for rate and amplitude (DVH), and core's note
  on any row the Beat Error figures leave out
  (`StateIndices::beat_error_note`). The 45° stops are in none of them.
  Then a line for each condition found in a position's sound, a 45°
  stop's too, as under a test's table: why a rate or a whole row is
  blank, for example (core `text_report::conditions`, #4603).
- The figures are core `session::take_tables`'s: each position's
  stretches read together, the time between them left out as a mask is.
  While listening the table is read again every second, in the
  background, the last table staying on show until the next is ready.
  Its 10 s windows are fitted once, as they are heard, and kept
  (`session::KeptFits`, #4759). The Dynamic Poise pane reads the same
  table.

**The position worked on now** (#2967). While a guided test's step
settles or is measured, or, in a free take, while listening, that
position's row is washed in the positions teal at 10%, in place of its
stripe: in this table, the table under a test and the Dynamic Poise
table. Its name is lit to match, solid teal with dark text: the lane
code on the Positions Test charts, the hour name on the Dial and the
hour label on the Plot. Nothing is washed on an opened take, when not
listening, or between steps. A hovered row keeps its grey outline.

Under the banner, the table fills in as each position is measured, read
with core `session::measure` as `session` does (rate on the input's
measured clock when there is one): each position by name ("Crown Up
(CU, 3H)"), its rate, its rate less the mean of the positions measured,
its amplitude and its beat error (a size); the rate, amplitude and beat
error each with its ± after it, "+2.1 ± 0.3": one standard error, core's
for the reading (`session::FigureSes`), rounded up at the figure's place,
the same ± the Dynamic Poise picture draws. A figure core gives no ± (too
few values to read the noise from, #1576; a beat error from the drop)
stands alone. The charts beside the table draw each position's ± as a bar
through its dot, and their axis holds the bars (#2085). The position under way says
it is settling, then "Measuring…" until it has 10 s, then shows its
figures so far, in the accent colour, read again every second as This
Take is. Then an Average row, each of its figures where at least two
positions give that figure (core `stop::table::average_row`, #3598; the
CSV and the text report go by it too), a Largest Difference row (rate, D;
amplitude; beat error), the largest beat error with its ± and the
position it was read in ("Largest beat error: 0.57 ± 0.01 ms in Crown
Right (CR, 12H).", core `StateIndices::beat_error_max_words`: the ± is
that position's figure's, the mean of its readings; none for a saved
24 hour half, which keeps no ±), vertical less horizontal for rate and
amplitude (DVH), all from core `session::indices`, the values
`session` gives (a position read twice is averaged first), and a plain line for each condition found in a
position's sound: no regular beat (with its timing scatter), clipping,
under 10 s of beats, a set beat rate the watch isn't heard at (#2906), a
beat error given as a size because its sign
differs either side of a cut, or Tick and Tock named by the beat count
across a break rather than by their sound. After the sixth, **Finish**
reads the six together and stops listening, as Stop does. The figures are `session`'s for the same
stretches. A position's row is read once live's beats are final to the end
of its stretch (core `LiveAnalyzer::settled_s`), and every row read so far
is read again once live's template built again from the first chunk takes
over (`LiveAnalyzer::template_switch_s`), so Stop and the test's own end
give the figures the rows already show (#2510). **Save as
CSV…** saves the watch's name, its calibre, beat rate and lift angle,
when the test began and its settling and measuring times, then the
table, the averages, the largest differences and those lines, as a CSV file a
spreadsheet opens; **Copy** puts the same on the clipboard with tabs
between the columns. Both are written by core `csv_report::positions`,
the one writer `timegrapher session` uses for `positions-report.csv`
(#2851). On Auto off every standard rate, its Beat Rate line gives the
rate heard, "Auto, 17571 bph heard", as Save as Text… does (#3882). Units
are in brackets in every head (`Beat Rate (bph)`,
`Rate (s/d)`). Each Rate, Amplitude and Beat Error has a Standard Error
column after it: the text the table writes after its "±", at the
figure's place and rounded up (core `figure_text::pm_text`), empty where
the table shows no ± and on the Average, Largest Difference and From
Average cells. Under the table come the vertical less horizontal
figures, the largest beat error line and the notes, one to a line. Where a
temperature was given, a last column has it for each position and a note gives
the take's, and that it was typed in where it was, as one line under the pane's table does (#739). The
file is named as Save as Text… names its own, with `.csv` ("Test Watch
Positions Test 2026-12-02 17.26.csv", the time its take began, #3908), and is UTF-8 opening with a
byte-order mark, so Excel reads `°` and an accented watch name; Copy's
text has no mark. **Save as Text…** saves the plain-text report core
`text_report::positions` writes, the one `timegrapher session` writes as
`positions-report.txt`: the watch, the Date (the take's start, from its
name, or the test's own start before the take is saved), calibre, beat
rate (on Auto off every standard rate, the rate heard: "Auto, 17571 bph
heard", core `set_rate::off_standard_text`), lift angle (left out only when it is the default and the calibre's
name already gives it, as "Rolex 3235 (53°)"), settling and
measuring times and the software, then the table lined up in columns, the
vertical less horizontal figures and the notes, wrapped at 72 columns. It
gives no verdict and no pass or fail: the
figures are for the watchmaker to judge. With no test on the Bench, the
three write the take's **This Take** table the same way (#1660): a take
opened from Watches has no test of its own, so they leave out when a
test began and its settling and measuring times, and list the rows in
the table's own order, the card's. An opened Positions Test's take is
headed **This Test** and has the test's own table, read again from its
sound: the rows in the test's order, From Average, a beat error read
from the drop greyed, and why a position has no figures (#2348, #2835,
#2844); the three write it in that order. On an opened 24 hour half they write
its saved results as the pane shows them (#1706): the watch, beat rate,
lift angle, start and times the results keep, the table, and the
full-wind test against it. They are greyed with
"Nothing measured yet" only while the pane's table has no readings.

**Full wind against 24 hours.** After a test run just after winding,
**Save Results for 24 Hours…** saves its results, and saving the session
keeps the same results as `positions-test.json` in its folder. 24 hours
after winding, with the watch neither wound nor worn since, pick that
test in Compare With (or, from a file, **From a File…** there, or **Load
Full Wind…** with no watch; a take picked there is read at its
own beat rate, never the Bench's, and at the lift on show where it is of
the same watch, kept in its folder or named for it; a take of another
watch keeps its own lift, core `library::beside_settings`, #2879; read
again once that lift, the watch on show or one of your calibres changes, or
the take is saved with other masks or settings, #2915, #4505): the
pane shows those results as
a Full Wind table with when that test began, the watch and the calibre,
its rows in the order the next test runs them (under another table, in
that table's order), and **Remove** sets them aside. Start Test then runs the six again
against them, and the banner names the hours since the full-wind test
began. As it goes, the pane adds a Full Wind Against N Hours table: each
position's rate and amplitude at full wind and now, and the change, then
the largest change in rate with crown right left out (Im, as NIHS 93-10
takes it) and the size of the change in the mean rate (Ie), all from
core `session::comparison`. Each change is the difference of the two
figures as printed, and is given where
the two compare by the rule two tests' report goes by (`session::test_changes`,
above, #4878), else blank with the reason under the table; Im and Ie are
blank too where a rate they are over has no change. The sound cards are those
the two takes' `session.json` names, and results an older build kept, which don't
say whether their rates are corrected, give no rate change. Its CSV and Copy add the full-wind test's start, the hours
since and that table, its text report adds the table under "Against the
Full-Wind Test", and the session file marks its stretches with
`wind_h`, the hours since full wind. Saving the session keeps this
test's results as `positions-test.json` too, with `wind_h` and `against`
(below), so the take opens on This Test, N h After Full Wind, the
Full Wind Against N Hours table and the Full Wind table again (with no
Remove, as nothing is loaded), built from the saved figures alone, and Watches lists it as a Positions Test (#1347). Moved to a watch
with another lift angle, beat rate or escapement, or saved with other masks (#4223) or
a change of position dragged (#4273), or closed before its saved take was
analysed again (`listened: true`, #4490), its own figures are worked out again
from the take first, the pane saying "Reading the take…" (#3696), a
position with under 10 s left having none; the
full-wind test's stay as they were, unless another build's engine read them.

**After an update.** Results another build's engine read (`engine`, below)
are read again by this one when the take is opened, listed in Watches or
set against a new test, so they agree with the Rate card, the report and
`session` (#4859). `positions-test.json` stays as the test wrote it. A half
and its full-wind test are read again together: that test is found by when
it began, among the takes beside the half's, and read as its own take is
read now. Where it can't be, both stay as kept, and a line under Full Wind
Against N Hours says "These figures are as the test kept them: the full-wind
test's take can't be read again." Results also stay as kept where their
sound can't be read or a file the take lists is gone. Where the two tests on
show were read by different builds, as with results loaded from a file on its
own, a line there says "The two tests were read by different versions of the
app, so part of a change can be the app's."

**After another clock correction.** The same goes where the clock correction
stored for the input a test was recorded on is another than it was read with,
or there is none any more (#4872), unless the take's own USB lines or a clock
log that measures the card set its rate. A half whose rate doesn't rest on a
stored correction stands as it is, and the other is read again alone. A take
set against in Compare With is then read again too.

Compare With
never offers such a file, and Load Full Wind… refuses one. A full-wind test
picked in Compare With, loaded from its take's folder, or paired by a
plan's 24 Hours After step is likewise read again first where its take is
read otherwise now than its results were, and again when that changes
before Start Test (#4224); a plan's step starts meanwhile and
goes on against the new figures.

`positions-test.json` (format `timegrapher.positions-test/1`; later
versions add keys) holds `format`, `began_utc` and `began_unix` (when the
test began), `watch` and `calibre` (as set then, or empty), `bph` and
`lift_angle_deg` (the beat rate and lift angle it was read at, `bph`
null when not known), `settle_s` and `measure_s` (the test's settling and
measuring in each position, seconds), and `positions`: one entry per
position in the order measured, with `position` (DU, DD, CD, CL, CU or
CR, as in `session.toml`), `rate_s_per_day`, `amplitude_deg` and
`beat_error_ms` (a size), each null when not measured, and `stand_notes`
only on a reading a motorised stand flagged (#3053): the faults, as
[`session.json` keeps them](sessions.md), with no stretch. Core's words for
them show under the saved table and under the Full Wind table of a test
set against it. `masked` holds the masks the reading was made with, as
`session.toml` lists them, only where there were any (#4223).
`engine` is the version and core source hash of the build that read the
figures (`1.3.0+3fa2b9c1`); a file from before #4859 has none.
A position's `correction` is there only where its rate could rest on a stored
clock correction: `{"ppm": 12.5}`, as it was when the position was read, or
`{"ppm": null}` with none stored (#4872). Its `clock_corrected` says whether
the rate was corrected for the sound card's clock at all, by a clock log, USB
lines or a stored correction; absent where that isn't known.
Files saved before
`bph`, `lift_angle_deg`, `settle_s` and `measure_s` were kept still load.
A 24 hours after test's file adds `wind_h` (the hours since the
full-wind test began, to a tenth) and `against` (the full-wind test's
results it was set against, in this same form); a full-wind test's file
has neither. `listened: true` is there only when the figures are the ones
heard while listening, not the saved take's (below): they can be from
before the settings saved beside them, so the app reads the test again
from the take when it is opened, listed in Watches or picked in Compare
With (#4490).

**A test's saved take.** When a finished guided test's take is saved
(not a take recording into its folder as it goes), the app analyses the
test again from that saved sound in the background, through the same
core path as `timegrapher session` (#1958). When it is done, the test's
table shows those figures, its results files are written into the
take again, each file whole, wherever the take is by then, and the status
bar says "Analysed the saved take again: the test's figures are
updated." A Save Again while it runs starts it over on what that save
wrote. While it runs, a plain line at the top of the test's pane, where
the banner was, outside the table's scrolling, says "Analysing the saved
take: these figures may change."; if it fails, the table keeps
the listening's figures and that line says "These are the figures heard while listening: the saved take couldn't be
analysed again (why). Opened again, the take may read
differently.", and `positions-test.json` says `listened: true`. After Save
Analysis Only it is read again the same way, from the analysis kept, and
its results are written into that folder; a full save after that reads it
from the sound (#2070).
A position masked down to under 10 s has no figures there, as `session`
leaves it out; the others have the saved take's (#4209). A line under
the table says why, in `session`'s words ("5 s measured after settling,
10 s needed"), also once the take is opened again (#4235), and so do
**Copy** and the saved files (#4323). Those of an opened take with no
saved results name each position left out the same way (#4514). Save and
Copy wait while an opened test's take is analysed, as the lines come from it.
A lift angle, mask, beat rate or calibre with another escapement set
after that has the table read from the saved take the same way, one
reading at a time, with the same line meanwhile; the take's files keep
what was saved until the next save (#4166). Where that take can't be read,
as when its folder has gone, the line says the figures are those heard
while listening, as above, or, after another beat rate or escapement,
"These figures are from before the beat rate or escapement was changed:
the saved take couldn't be analysed again (why)."; the next save reads it
again (#4196). A beat rate or
escapement set before the take is saved counts once it is (#4188). While the
saved take is read, the pane's Save and Copy buttons are greyed, saying
"Analysing the saved take: wait for its figures".
A test stopped before any position was measured has nothing to read
again: whatever comes of the read, that line says "The test was stopped
before any position was measured." ("The test was stopped before
anything was measured." for a Complication Test; #2147).
Opened again, a Positions Test's or Dynamic Poise Test's take shows the
same line over the same empty table, though its session file lists the
position the watch lay in, until a position is painted on it (#3756,
#3762); `timegrapher session` reads its sound and says the same first
([sessions.md](sessions.md#a-test-that-measured-nothing)).

The take also keeps the test's marks in `test-marks.json` (format
`timegrapher.test-marks/1`; #1957): `format`, `test` (`positions`,
`dynamic_poise` or `complication`), `marks` (each `start_s`, `end_s`, in
seconds of the saved sound, and `mark`: `before_test`, `settling` or
`not_used`) and `measured` (the `[start_s, end_s]` stretches the test
measured). Opened again, the strip shows Before Test, Settling and the
test's own Not Used words where the test put them, and the gaps
`session.toml` leaves between its entries read as settling only where the
test settled. A change of position dragged since takes the turn and settling
after it with it, so nothing `session.toml` reads is left out; the file
stays as the test wrote it (#4326). A take without the file opens as before.

A take opened is read to where `session.toml` ends its last position, as
`timegrapher session` reads it: the sound after that is in no position, so
the track names none there and no reading takes it in (#2975).

**Dynamic Poise.** The Dynamic Poise pane (#1474), a hidden tab beside
the Positions Test to begin with, runs the same guided test through the
eight upright stops, 45° apart, from 9H at the top: 9H, 3H, 1H30, 7H30,
6H, 12H, 10H30 and 4H30, half way round, then 45° on, and so on (core
`Position::POISE_RUN`, #4359), by hand and on a stand alike. Round the
dial in turn, a rate that wanders slowly over the test read as a
once-round wave; with opposite stops one straight after the other, it
cancels.
**New Test** in its toolbar, or **Dynamic Poise Test** under New Take in
the Watches view, sets it up at 9H and turns the Current Position card to
10, where it stays until switched back (with a stand on the station the
card's position stays where the stand is until Start Test); Start Test on the Listen card
starts it. Cancel Test, or the test's take thrown away, puts the card
back to the position and the 6 or 10 it had before New Test; with a stand,
to the position the stand has the watch in now (#3447). The toolbar has **View** first (**Plot**, **Dial** and **Balance**, each
lit or not, those lit side by side where there is room, kept between runs), then New Test, then, with a watch picked in Watches, **Wind** and **Compare With** (below), then Settle and Each Position, the Positions Test's own
(an opened test's take shows its own times, as words, #3905),
then **Copy** and Export…, with **Info** at the right. The banner works as
the Positions Test's, naming each stop by the hour at the top ("Done:
Crown Down (9H, 1 of 8)", "Turn the watch half way round, to Crown Up (3H) at the top",
**Start 3H Measurement**, then "Turn the watch 45°, to 1:30 Up (1H30) at the top"); while the first stop settles and measures it
adds the amplitude so far, with a word when it is near 219.5°. The status bar
reads, for instance, "Dynamic Poise Test · … · 3H, 2 of 8", and the
strip marks the time **Not Used for Dynamic Poise Test**. The table lists
the eight round the dial from 9H (core `Position::UPRIGHT`), not in the
order they run, each named by the hour ("Crown Down
(9H)", core `Position::label`), with Rate, From Average, Amplitude and
Beat Error, each but From Average with its ± as the Positions Test's
table writes it, then an Average row; there is no Largest Difference, which is the six
positions' figure. With no test on the Bench the table of the take's own
stops shows from the first upright stop marked, with a Duration column;
each stop with no reading says, as This Take does, the Settle counting
down while it settles, "Ended in Settle", its time and "Under 10 s", or
"Not marked" (#2966). A Dynamic Poise Test's take, opened, shows the table
its test ended with: a stop the test never reached is blank, and each figure
and ± is `timegrapher session`'s (#3775). Beside it, or under it on a narrow pane, each rate is
drawn at its hour with its ± (one standard error) in magenta, on a line
from 12H to 12H with a mark every 45°, or round a watch face, further out
when faster, and the average as a dotted ring,
named "Average" with its rate, where the stops go evenly round the dial:
elsewhere it isn't the middle of the wave (#2126). Once five stops are in, core's `poise::fit` draws the once-round wave in grey
with a line to its fastest hour, and the line over the picture is its
`short_text`, with, near 219.5°, a grey chip saying why the heavy spot is
not stated: the stop nearest 219.5° among those within reach of it, and its
amplitude ("At 6H the amplitude is 234°, near 219.5°, …"), never the take's
whole range (#1960). Core's words are shown with a true minus sign. Where the
stops' rates have no ±, because together they hold fewer rate readings than
a ± needs, Info says so in a sentence of its own, with the count and the
time measured at each position that would give one ("The 8 positions hold
20 rate readings, and a ± needs 30, which 50 s measured at each position
would give."); where a position holds fewer than its own least, it names
the fewest too ("… as few as 2 at one position. A ± needs 3 at each
position and 30 in all, which 50 s …"). A ± takes its noise from its
own recording alone, in every table and in the whole take's reading, so a
folder of separate recordings opened here has the ±s `timegrapher session`
gives it (core's `in_own_recordings`, #4139): a recording is what a session
entry's `file` names, and a take cut into sound files, its entries naming the
folder, is one. Stops in recordings of their own don't fill a ±'s readings
together, so there Info names the length a stop alone needs ("The shortest recording holds 22 of the 30 rate
readings a ± needs, which 5:05 measured at each position would give, or
50 s at each in one take.", #2963). The heavy spot is a row under the headline,
core's `heavy_spot_row` ("Heavy spot", "6H at the top, 180 ± 12°", in Hour
Down "12 Down, 0 ± 12°", the degrees counted to the hour at the bottom, or
"Not stated"), with any trial's **Trial** row under it: the headline, the
grey chip and these rows start at one left edge, the headline's top level
with the table header's text, in every view (Hugh 129's spec on #2967).
Under them one caption line, each caption centred over its picture: the
Dial's key ("Further out = faster, s/d") and the Balance's "Seen from the
back"; the Plot keeps its key in itself, over the wave's slowest hour, clear of
the wave (#3908). Side by side, and one over the
other on a narrow pane, the Dial's case and the Balance's are drawn at one
size, the smaller each would fit, so with 12H at the top the two 12H names share a line. Before a fit the headline reads "Fitted
once 5 positions are measured". The Dial turns as the watch sits in
the stand with its dial facing you (#1993): while an upright stop is
measured, in a test or a free take, the whole case, its lugs, crown and
hour names' places, the points, rings and wave turn so that stop's hour is
at the top (core `Position::top_deg`; the case by `Case::turned`), easing
there over 0.3 s the short way round, only when the stop changes. The
words stay upright. Lying flat it stays at the stop last read; on a take
stopped or opened, it turns to the upright stop last read of the readings
shown, taken in the order the stops were heard, so a last stop measured
under 10 s past its settle is passed over (core
`poise_picture::rest_top_deg_heard`; the MCP view's `top_deg` is core's
`rest_top_deg`, the same rule on readings in turn; both test "read" with
`poise_picture::read_for_rest`). A new take on
the Bench, or a clear Bench, with none read turns it to 12H at the top; a
right-click on the dial offers Turn to 12H at the Top. In Hour Down,
which names each stop by the hour at the bottom, the case turns the same
way, but each stop's point and name are drawn at the hour that names it,
half a turn from its hour at the top, so the stop being measured is lit at
the bottom: at 3 Down the case has 9 o'clock up and 3 Down is lit beside the 3
o'clock, at the bottom (#3014; core `poise_picture::dial_from_top_in`). The
wave, the fastest line and the hover follow the points; the View hover
says "at the bottom", and the menu offers Turn to 6 Down (core
`poise_picture::dial_back_in`). The Plot is not turned. Turned, the Dial's case is drawn smaller only where the turned case
would not fit the shared size, with room for the lit name, at the top, or at the bottom in Hour Down. A
ring's number keeps a gap from each hour's name and from the numbers
placed before it. **Info** shows `text`, the fit in full
with its twice-round terms, the heavy spot or why it is not stated and
its caveats, core's note on the amplitudes that show the heavy spot,
then the table's notes and the key to its grey beat errors. Copy writes the watch, the table in the pane's order,
that sentence and the table's notes (#4580). **Save as Text…**, greyed until a position is
measured, saves the plain-text report core `text_report::poise` writes,
the one `timegrapher session` writes for a Dynamic Poise take: the watch
and how it was read, the table in the pane's order, the fit in full and
the notes. For a take opened again it is the report of the upright
stops the pane shows, with no Settle or Each Position, as for the
Positions Test. A Dynamic Poise test keeps no results for 24 hours after.

**Wind and Compare With** (#2672). With a watch picked in Watches, the
toolbar has **Wind** (**Full Wind** or **Let Down**) and **Compare With**,
both fixed while a test runs. At Full Wind, Start Test sets the watch's
wind to now, as the Positions Test's full-wind step does; at Let Down the
Listen card's wind is left as it is. In every test, a take keeps the wind
it began with: the watch's, set since on another station, in Watches or by
the command line, is only the next take's (#4187). A Quick Listen with no
wind takes its watch's when it is saved into one. Compare With lists **None**, then the
watch's Dynamic Poise takes at the other wind, newest first, any age, each
read in the background as its own table reads it, at its own beat rate,
never the Bench's, and at the lift of the take on show where it is of the
same watch (core `library::beside_settings`, #2879), and again once that
lift, the watch on show, the take's session file or its wind changes (#4028), and labelled by core's
`poise_picture::test_labels` ("2026-11-29 10.02 · 8 positions · 258–268°",
stepping down to the name, then the time, where the toolbar is narrow);
a take kept before Wind was kept is listed at either. Under a separator,
**From a File…** picks any Dynamic Poise take's folder. The take keeps its
Wind and the test it was set against in `poise-test.json` (below), so it
opens again with the comparison. With a test set against, core's
`poise_compare::compare_pair` sets the two side by side, the fuller as the
full wind side whichever was picked, and the pane draws both: the table
has a column group for each, headed by its amplitude range, low on the
left, with Rate and Amplitude and one Average row (From Average and Beat Error
stay in Info and Copy); over the picture one line per wave, its key (a
filled point and solid line for the lower amplitude, a hollow point and
dashed line for the higher) and core's `PoiseFit::wave_line`; over the
pictures, not on them (two waves leave no corner clear), in the heavy
spot's rows' place and on their edge, core's two rows, `Comparison::heavy_rows`: **Heavy spot**
("12H at the top, 6 ± 2°", or "Not stated") and **Two Amplitudes** ("one
heavy spot fits both waves", "one heavy spot does not fit both waves", or
"can't compare: " and why); the plot and
the dial draw both at one scale (`poise_picture::scale_of`), each wave
with its own dotted mean where its stops go evenly round, and without the
Fastest names, which the lines give; with two tests, each mean's name keeps off both waves' lines and
fastest lines too. Info's third paragraph is core's whole
`Comparison::text`, after this test's fit and the 219.5° note. Core
names each test by its hours since full wind where given, else the
Wind its mark gives, "full wind" or "let down", else "wind not given"
(`State::marked`).
Compare With leaves out a test read with no position measured.

**The balance seen from the back** (#2672). The Balance view draws the
balance at rest in core's case outline mirrored (`poise_case::case_from_back`),
crown at 9H as core's `poise_correction::crown_back_deg` puts it, "12H" at
the top, captioned "Seen from the back". Every place on it is core's
`back_view_deg` of a bearing: the heavy spot's **Heavy** (filled) and
**Light** (hollow, opposite); with none named it draws neither, as the
Heavy spot row says it (Hugh 129 on #2967). In the pane's toolbar after
View, while Balance is on, for the watch of the take on show, else the
watch picked in Watches (nothing is under the drawing): **Balance**, the kind
(**Plain Rim**, **Screws**, **Screws with Washers**, **Nuts**, **Turning
Weights**; each with core's `Kind::hint` as its hover), the count (core's
`Kind::count_words`: **Screw Count**, **Nut Count** or **Weight Count**, 2
to 24, evenly spaced when set; a kind with other parts starts at core's
`Kind::first_count`: 16 screws, 4 nuts, 8 weights) for a kind with parts on
the rim, and **Record Trial…** (words, no icon). Folded into "…" on a
narrow pane, they keep those names. Nuts (Rolex Microstella) and Turning Weights
(Patek Philippe Gyromax) are Norm 92's ruling on #2704. Screws, nuts and
weights are drawn on the rim, numbered by core's `Balance::numbers`
(clockwise from 12H seen from the back), and dragged to their places; those
core's `heavy_screws` names are filled. On Screws and Screws with Washers a
right-click on a screw opens its menu, headed with the screw's number
("Screw 6"), whose **Timing Screw** marks it a timing (meantime) screw
(#2704 item 3): it is drawn as a square, never filled, its hover "Timing
Screw: a correction never uses it.", and core never uses it for a
correction (`Balance::poising`); at least two poising screws are kept. No
trial is made at a place nearer a timing screw than every poising screw
(core `Balance::timing_at`, when recorded and when read), and in Record
Trial… a click there does nothing. Kind and screws are kept in the watch's
`watch.toml` as `[balance]`: `kind` (`plain_rim`, `screws`,
`screws_with_washers`, `nuts`, `turning_weights`), `screws_back_deg` (each
screw's, nut's or weight's place, degrees clockwise from 12H seen from the
back; left out on a plain rim) and `timing_screws` (the timing screws'
indices in `screws_back_deg`, from 0; left out when none). A build before
this one reads a `nuts` or `turning_weights` balance as none, and reads a
screwed balance with its timing screws as poising screws. A watch
without it reads as before. One this build can't read (a kind added later,
a wrong type, a count or place out of range) is read as no balance, hides
nothing else, and is written back as it was until a balance is set. Builds
before this one drop `[balance]` when they save the watch. A watch with no
`[balance]` it can read, whose calibre's row gives a sourced balance
(`balance` in the calibre table, #2704), starts from that kind and count, evenly spaced from 12H (core
`poise_balance::of_watch`); the kind's hover then names the calibre. Nothing
is written until the user changes the kind, the count or a place: then the
whole balance is kept as the watch's `[balance]`, which wins from then on.
Where a balance's screws sit is a fact about one watch, never the
calibre's. **Record Trial…** is greyed, its
hover saying why, until a kept Dynamic Poise take of a picked watch with a
heavy spot named is on show and nothing is listening. Its dialog shows the
drawing again: a click sets **Where** (snapped to the nearest poising screw
within reach; it opens at the heavy spot), **What** offers the kind's acts
(Removed; Turned In, Turned Out; Washer Added, Washer Removed; Moved In,
Moved Out on nuts; Slot Turned Out, Slot Turned In on turning weights, each
a half turn of one weight, with core's `Act::hint` as its hover; a part
turn is never a trial), and
**Record** writes `poise-trial.json` into the take (below). The next
Dynamic Poise test of that watch, kept or on the Bench, is set against the
newest trial kept with an older Dynamic Poise take (core
`poise_balance::trial_tests`), from the stops measured so far while it runs,
but for "Stop here", which waits for its end (core
`Outcome::said_part_way`, #3903): core's `poise_correction::correct` on the
test the trial followed, the first test after it, and the test on show
where it is later still, each kept test read at its own beat rate, never
the Bench's, and at the lift of the test on show, so both tests' amplitudes
rest on one lift (core `library::beside_settings`, #2879). A share is drawn on the balance as recorded then:
on a rim a wedge at the place with its level, on screws, nuts and weights
an arrow (out where the trial added at its place: a screw or nut out, a
weight's slot turned in; else in) or +/− (washers) on each one core's split
names, with its level (core's
`Level::words`, from the share's low end); the facts row adds core's
`short_text`, and Info opens with core's `text`. Every other answer is in the
facts row too, as core's short form ("Still needed: none clear of the noise",
"Still needed: trial not seen", "Still needed: can't say"), its sentence in
the drawing's hover and Info. Where the newest trial kept can't be read, there
is no answer and the app says "The trial kept with … can't be read", never
setting the test against an older trial. A change to anything the answer
rests on takes it away until it is worked out again (#3427): either test's
wind, masks, positions or figures and their ±, the trial, the lift on show,
the user's calibres. A trial file put back or mended is found the same way
(#3495). A test whose upright positions span more than one state
of wind gives no answer, and the app says why, as the CLI does (core
`poise_balance::take_winds_mixed`). A kept test's watch is its take's:
a take in Unsorted, or outside the Watches folder, has none, and Record Trial…
is greyed; nor can it be pressed while the Watches folder is read-only (another
copy of the app, Move Watches). The Balance view's on or off is kept in the
settings as `poise_balance_view`, beside `poise_views` (Plot and Dial), so an
older build reads them.

**Complication.** The Complication pane (#1576), a hidden tab beside the
Positions Test to begin with, runs the same guided test in one position,
the one on the Current Position card, with a complication such as a
chronograph off, then on, then off again. **New Test** in its toolbar, or
**Complication Test** under New Take in the Watches view, sets it up
without moving the card; Start Test on the Listen card starts it. Stop
Test… asks with the stretches kept by name ("The 2 stretches measured so
far (Off, On) are kept."), adding, before the last Off, "On less Off is
worked out only once the last Off is measured." The
toolbar has New Test, then Settle and **Each Stretch**, the same two
values every guided test shares (a change in one pane changes all; on an
opened test's take Each Stretch is how long its own were read, less
masked time, #4419), then
**Copy** and Export…, with **Info** at the right. The banner names each
stretch ("Complication Off (1 of 3)") and between them says "Turn the
complication on", with **Start On Measurement**; the strip marks the time
**Not Used for Complication Test**. The table has a row for each stretch,
Off, On and Off, with Amplitude first, then Rate and Beat Error, then
**On less Off** with its ±: core's `complication::change`, the On stretch
less the two Offs joined in a straight line at its middle (with evenly
spaced stretches, their mean), so a steady run-down drops out. The middles
are on true time, a pause counted (#4391), and of the sound each figure is
read from, so a mask on one side of a stretch counts too (#4408). The beat errors, in the rows and
in On less Off, are all from the unlock, or all from the drop where a
stretch lacks the unlock's (#4392). Beside it,
or over it on a narrow pane, three plots share one time axis in min:s,
Amplitude, Rate and Beat Error: each stretch at its middle with its ±,
the Offs joined dashed, a ring where On would sit with the complication
off and a bracket from it to On. A track over them names each stretch,
lighter while it settles. Each plot's title gives core's finding, such
as "Amplitude · 20 ± 1° lower with the complication on"; a change is
named only when it is more than twice its ± from zero and doesn't round
to 0 (#4436), else it reads "no clear change". A figure with no ± yet (the rate's needs about five
minutes of take) gets no verdict: "Rate · −10.0 s/d, no ± yet (too few
readings)". Hovering a point gives its figure. **Info** shows core's
note on the method and the ±, in short paragraphs. The key under the
plots drops whole parts, last first, where the pane is narrow; over the
table, the plots keep a fixed height so the table shows under them.
Copy writes the watch, when the test began, its settling and measuring
times, the position, the table and the findings; from an opened take the
three times are the take's own, left out where it doesn't say (#3904).
A take of a test stopped early opens with the rows it measured (#4181).

**A stand turns the watch.** With a stand picked for the station and set
up (Set Up a stand, below), Start Test on a Positions Test or a Dynamic
Poise doesn't wait for the watch to be turned by hand (#3030, `app/stand_turn.rs`):
the stand turns it to the first position before the test begins, and on
to the next once each is measured, the step panel saying "The stand is
turning the watch to …. It settles there, then is measured.". Each move
ends with its servos' torque off; into Dial Up or Dial Down the stand
rotates first, then tilts, and leaving them tilts back first; a servo
within 1° of where it is to go isn't driven. Both servos are read as each
measurement starts and ends, and a reading either moved more than 1°
during, left its limits during, or couldn't be read back after, gets
core's note under the test's table (in Info for the Dynamic Poise). The
fault, its position and its stretch are kept with the take, in
`stand_notes` in its `session.json` and on its row in
`positions-test.json` (#3053, #3191), and worded when shown: opened again,
the take shows the note under This Take, under a saved 24 hour half's
table or that of a test of positions picked, and, for an upright position, in the Dynamic Poise's Info;
the take's hover in Watches has it; and a test set against it (24 Hours
After, Compare With a file or a take) shows it under the Full Wind table,
on the position its sound is in now. Stop Test, the test's end, quitting or a
failure stops a move where the stand is, torque off. When the stand
can't turn the watch (not set up, a stop
outside its limits, its controller gone, a reading refused because a
servo isn't at the position), nothing more moves and the test stops (#3146):
before a position is measured whole, its take is thrown away with no
question and the status bar says "The Positions Test stopped before it
began" (or "The Dynamic Poise Test …") over "The stand couldn't turn the
watch: {why}.", or "The Positions Test stopped" over it where part of a
position was measured (#3357); after, it ends as Stop Test ends it, the positions measured
keeping their rows, and says "The Positions Test stopped" over the same
second line. Listening that stops under the test stops it the same way,
the input's own error kept on the status bar. Under a plan the plan
stops, saying why. Under a plan nobody is asked (#3855): each position
waits for its read-back, and one either servo ends, or starts, more than 2°
from is given up whole, the stand turned back to it and settled, and it is
measured again, once. The plan step's row says "Turned back to measure
{position} again: the stand moved during it", kept in the run's
`left_out`. A second slip before a position has held, a servo that can't be
read, or a turn that fails stops the plan, that position with no figure. The Complication Test stays in one position and
doesn't move the stand.

**Confirm once** (plan #3198 step 3, `app/stand_turn.rs`, core
`stand::turn::Turner::confirmed`). Before a stand turns the watch for the
first time since the app started or last lost track of it, for a test, a
Run Down or a plan's step, a sheet over the window asks "Does
{station}'s stand match its drawing?" over the rigid drawing of the stand
where its two servos read (drag to turn the view), then "• The stand is
where the drawing shows it.", "• The silver tube and the cradle are
locked.", "• The lead from the rotation servo to the tilt servo runs
free." and "It might not ask again before the app restarts, so keep the
silver tube and the cradle locked, even while you change the watch."
**Yes, It Matches** turns it; the answer carries across tests and plans
until the app restarts or loses track of the stand: its controller isn't
found as it opens, a reply is lost, a move doesn't arrive, or a reading
can't start at the position. A refusal made before anything moves (a
stop beyond its limits) keeps it. **No, Open Set Up** turns nothing,
stops what was to turn it as a failure would, saying "you said it
doesn't match its drawing", and opens Settings › Stations, then Set Up…
at Match once the station has stopped listening. If Set Up is refused
for any other reason (the controller unplugged, say), it doesn't open
later by itself.

**Power Reserve.** The Power Reserve pane, a hidden tab beside the
Positions Test to begin with (its icon a fuel gauge near empty), runs the
watch down from full wind to stop in one position, the one on the
Current Position card. Its toolbar says which ("Runs in Dial Up (DU), set
on the Current Position card"; it has no position setting of its own; its
words, its hovers and its "?" name the card by its caption, the Position
card where it is captioned Position),
then holds **Keep Sound** or **Analysis Only**, and **New Test**, which sets
the test up on a clear Bench and starts nothing (**Cancel Test** in its
place then leaves the Bench as it was); **Start Test** on the Listen card
starts it. Opening the pane leaves the rows' heights as they were, and once a run has charts it keeps room for its first chart at a readable height, the rest scrolling under it, taken from the panes with room to spare; a run that ends, an opened run's take and the first whole hour each grow the pane to show the charts and the table, up to half the room and never into another pane's least. Before a test it
is one line, "New Test sets a run up on a clear Bench." (the steps are in its "?"), whose hover gives how much space is
free where the take will be kept against the most an 80 h run writes (the
sample rate times the bytes a sample times 3,600 a hour: 0.35 GB at 48 kHz,
16-bit), with a warning line under it when that is short. Start Test starts a new session in the card's position as it
stands; while it runs the computer is kept awake whatever Keep Awake is set to (if the system refuses, Keep Awake's caption says so), the position can't change (the card's other positions are greyed,
their hover saying why), and **Stop Test…** on the Listen card asks
first, Keep Measuring the default, giving the run it keeps, to the last beat
heard, then ends the test, keeping that run. With no beat heard at the test's
beat rate there is no run, and the question, the ended test's title ("No run ·
Stopped by hand") and the Info panel say so (#4561). The run ends at the last beat heard before 10 minutes with none
(a beat heard is one matching the beat's sound with a quality over 0.4,
in a run of at least eight such beats each within one and a half beats of
the last, or, where one side is silent, each two beats after the last to
within 2% of a beat, so a lone click is not the watch; #4134). While it
listens, a run whose beats keep no time for 10 minutes, their timing
scatter 2% of a beat or more in every 10 s, is noise, as a microphone's own
clicks after the watch stopped, and the test ends at the last beat that
kept time (core `power_reserve`'s `in_time`, #4738): only where the watch
kept time in half or more of the 10 minutes before. Sound louder than while the
watch last kept time, as a fan over it makes, may hide the watch, so while it
lasts neither a silence nor beats out of time count towards the 10 minutes, for
Stop With No Beat too (#4750). Louder is 1.25 times the floor of the sound
between the beats (core `LiveAnalyzer::floors`), measured against the last 10
minutes up to then. A stop found after 30 s or more of it ends the test as
`stopped_under_noise`: "Power reserve at least 41 h 12 min in DU. No beat heard
since 17 Nov 22:42, but noise may have hidden the watch for 13 min 00 s." Beats
heard in such noise can be the noise's own, so the run then ends at the last
beat that kept time, or at a later one of a run heard outside the noise (core
`power_reserve::Heard::clear_s`, #4776). Its title says "No beat heard, with
noise", and while it listens the Info panel says how much time isn't counted.
Beats that come back sooner
join the run, and each silence of 30 s or more inside it is counted as a
stop on the way, unless the watch ran on through it: where, in every 30 s of
it, a quarter or more of the beats due were found, good or not, each two of
the watch's own beats after another to within 2 ms, the watch was still
ticking, as when its sound has changed near its end (core
`power_reserve`'s `ran_on`, #4604). Nor is it one when less than 30 s of it
lies outside noise that may have hidden the watch, as told while the test
listened (#4777).
Silence is counted over sound listened to: seconds the
app lost (the computer asleep, an input stall) are none of it (core
`power_reserve::Heard::lost`, #3729). A run still going at 80 h ends there. While it runs the
pane shows one line, the run time from the first beat heard and how the
beats stand, with the count of stops on the way, and under it the hours so
far as at the end: about once a minute the hour in progress is measured
again and the table gains a row as each hour starts, the hour in progress
read like a finished run's last: a part hour is labelled as a range whose end
is in tenths of an hour, "2–2.4 h", never 2.0 or the next whole hour (Hugh on
#1086), and its hover gives its exact length ("A part hour: 26:28 past 2 h");
the charts gain a point as each hour is whole and show from the first whole
hour, ended or not; a run with none shows its table alone, the pane keeping
room for its rows. A figure no hour has (no amplitude read) draws no chart
(#1961). **Hide Outliers**, a switch after the toolbar's Rate, Amplitude,
Beat Error and Temperature, on to begin with and kept in Settings, scales each chart to the
run (#4520, core `power_reserve::chart_scale`): its axis is that of the hours
joined to the body of the run by the rule the Distributions pane uses (core
`dsp::joined_range`), each measure on its own. Hours off that scale are
marked at the chart's edge, a bar across each stretch of them side by side
with one arrow pointing out, grey where the hour is grey, and the chart's
title row counts them at its right end ("Off the scale: 4 h"); pointing at one
gives its figure as for any hour, and the table, Copy and Save as CSV… keep
them all. A rate that slides away in small steps stays on the scale. Off,
every hour is on the scale; with no hour far off the rest in a chart shown,
the switch is greyed. At the end its title
line says the run and how it ended, in short, such as "Ran 41 h 12 min · No
beat heard" (with "· Restarted 2 times" when the beats came back on the way),
on a second line where the pane is too narrow for it (one line while the test
runs, so nothing under it moves),
the run time in true time (through the input's clock as measured
while listening, else its stored correction). The Info panel gives the run in
full, with its position and when the last beat was heard ("No beat heard since
17 Nov 22:42"), and where its take is kept ("Kept in Pepsi"), as Hugh placed
them (#1528). Then, scrolling in the rest
of the pane, the rate and amplitude against hours since the first beat, and a table
of each hour (the last as long as is left): its rate, median amplitude
and beat error from the unlock (from the drop in an hour where the unlock
isn't found), each measured as `timegrapher session`
measures a stretch (core `session::measure_masked`), and how much of it
its whole 10 s readings cover (core `clean`). The table starts at the
charts' plot edge, their value labels alone in the margin to its left, is
no wider than the plots (scrolling sideways when it would be), and gives
the units in its titles: Rate (s/d), Amplitude (°), Beat Error (ms),
**BE Angle** (°), Temp. (°C) where any was logged, and Read (%), the figures right-aligned and written by
core `figure_text`. BE Angle (#1576) is the hour's beat error as an angle
of the balance's swing, amplitude × π × bph/7200 × beat error (core
`be_angle`, `Hour::be_angle`): it stays the same as the amplitude falls,
where the ms grow, and rests on the lift angle through the amplitude. It
keeps as many significant figures as the fewest of its beat error and
amplitude (0.46 ms at 302° is 1.7°, 0.47 ms at 129° is 0.76°), is grey
where either is, and a dash where there is no amplitude.
Scrolled down, the titles stay at the pane's top. A beat error from the
drop, or with no source recorded, is drawn dimmed, with the key "Grey
beat errors: from the drop, or source not recorded." in the Info panel
(and in the Beat Error title's hover), and every beat error's hover names
its source (core `session::beat_error_source_label`). Each title's hover
shows over its whole cell, name and unit.
**Temperature** (#739, core `power_reserve::warmth`) is the fourth chart,
under the beat error, a step an hour in the secondary-text grey, and the
table's Temp. column: the mean of the rows logged in the hour, each counting
the same, given to a tenth where nine tenths of the hour's `span_s` was
logged, one 10 s row allowed for its ends (`temperature::log::HOUR_SHARE`).
Time the take was paused counts as not logged, and a mask takes nothing
away. Otherwise the table has a dash and the chart a gap. Its axis covers at
least 2 °C, and it is never scaled by Hide Outliers. Where no hour
has a figure there is no chart and no column, and the toolbar's Temperature
is greyed.
Hours kept in `power-reserve.json` before it have none until they are read
again.
**Save as CSV…** and **Copy** give the watch, the run and the table, with
a "Beat error from" column (unlock or drop; empty when not recorded, as
for a figure not measured), a "BE Angle (deg)" column and, where any was
logged, a "Temperature (°C)" column. The take
is kept in the picked watch's history, named by its local start time and
"Power Reserve", with
`power-reserve.json` beside the standard files; with Analysis Only its
sound is read as it comes and never written, and the take is kept as its
analysis alone, written when the test ends and kept on the disk in parts
every 10 minutes meanwhile ([sessions.md](sessions.md#parts-kept-while-a-take-is-recorded)).
On Auto, its sound is read at the beat rate the Bench holds until a watch
is heard in it, and at that rate from then on (#4048). A mask or a setting
changed once the test is stopped goes into its session files with Save
Again; its analysis stays as it was kept (#4047).
One the app stopped in is called unsaved until it is in Watches, and its
Info panel says its beats and readings are kept without sound (#3617). The Watches view lists it as "Power Reserve 46 h 12 min", adding
how it ended when the watch didn't stop it ("Stopped by hand while the
watch still ran", "Ended by its test plan while the watch still ran", "Reached the 80 h limit while the watch still ran",
or, with no beat heard for the last 30 s or more it listened, "Stopped by hand, with no beat
heard for the last 9 min 10 s", and so for each; one kept before the app
noted that silence says only "Stopped by hand", but for one v1.2.1 kept, which
gets it from its take's `session.json` where no sound was lost),
and, like a Positions Test's take, without its last window's figures,
which don't stand for the test.
Every pane reads the take as any other.

**Run-down in several positions** (#3062, pick 2A). With a stand on the
station, the toolbar's "Runs in …" line becomes the Positions Test's
**Positions** picker (#3705), with "Current Position Only (DU)" (today's
run, the default, naming the card's position) above its sets. Its button
names the set picked, up to four positions, or how many ("7 Positions").
Without a stand the line stays as above. The pick is kept in the settings
(none for Current Position Only; one a build can't read is Current
Position Only); one kept before #3705 as the Positions Test's list opens
as the positions that list held.
Core turns the choice into positions in one place
(`plan::RunDownPositions::positions`). With a cycle picked, Start Test
has the stand turn the watch to the first position before the run
begins: no beat counts until it is there, and the take notes that first
position. Before New Test's run begins, the pane's line says "Wind fully,
then press Start Test: the stand turns the watch to Crown Left (CL, 6H)
first, and the run begins there." in place of setting the card. Each
visit is then the one Settle and the Positions Test's Each Position; a
turn due to the position already held is skipped, the list going on to
the next (Norm 193); what comes next is core's (`power_reserve::cycle::Cycle::next`,
Norm 175 Q4): a due turn starts only while the watch is heard (its last
beat, up to the second the beats are final to, no more than one and a half
beats old), after 30 s of silence the position is held, and the run ends
by the rule above. Sound the app lost is not measured: a visit runs later
by what it lost after its Settle, and in a Cycle of one position an Each
Position stretch that lost any, or that the E-STOP held part of (#3408), isn't whole (Norm 262 on #3729). The stand's torque is off from the end of each move.
While it runs the Current Position card shows where the stand last held
the watch, its hover "The stand turns the watch for this Power Reserve
Test: Stop Test to change the positions.". Until the first turn ends the
Info panel says "Waiting for the stand to turn the watch to Dial Up (DU):
the run begins there."; then it says where the run is and "The stand
turns the watch through DU, DD, CD, CL, CU, CR, 1 min in each after a 20 s
settle.", each position in the user's Position Names (Hour Down: "DU, DD,
3 Down, 12 Down, 9 Down, 6 Down"). Its record, `cycle` in `power-reserve.json`, keeps every
visit, the position of each pause and of the stop, in `hidden` (`from_s`,
`to_s`, left out with none) the silences noise covers and, in a run stopped
under noise, the time from its last beat to the noise's (#4777), and in a visit
left out `left_out`, `moved` or `not_read` (#3415, absent in one that counts);
once ended, the
Info panel says "The stand turned the watch, 1 min in each position after
a 20 s settle. The watch stopped in Crown Left (CL, 6H)." (the last sentence
where the record names a stop position), or, held in one position, "The
stand held the watch in one position.", and `position` lists every
position visited.
Its figures are read over whole rounds (#3430, Norm 263; core
`power_reserve::rounds`), so the positions that happen to fall in an hour
never move its figures: a round is consecutive whole visits
(`plan::until::spans`) until every different position has one, and its rate,
amplitude and beat error are each the mean of the positions' means, with that
mean's ±. A visit cut by a pause or a silence noise covers, a lost turn or the
end, or measured for less than its Each Position (#3408), drops the round under
way.
Where one pass of the positions takes an hour or more by the Cycle's settings
(its visits × (Settle + Each Position), the turns not counted; core
`rounds::by_round`, #4637), each whole round is a row and a bar of its own over
the time it covers, "2.1–4.2 h", from the end of the visit before it to the end
of its last, so rounds that follow each other meet. Time no whole round covers
(after a pause, or at the run's end) is one row, "6.4–7.8 h · part round", all
dashes and no bar, its hover "Only part of a round, so no mean of 6 positions.";
while the run goes on the round under way is that row. The Info panel (with Save
as CSV… and Copy) says "Each row is one whole round, the mean of 6 positions. A
part round has no figure.".
Shorter rounds keep a row an hour: a round belongs to the hour that holds its
middle, and the panel says "Each hour is the mean of 6 positions, read over whole
rounds. An hour with no whole round has no figure."; that hour's hover is "No
whole round falls in this hour.". Either way Read is how much of the row's time
the visits read cover, and a dash, never 0%, where the row has no figure; the
line breaks there. A whole round with a position that couldn't be read keeps its
row, all dashes, its hover "A position couldn't be read, so no mean of 6
positions.". The title line ends "· Mean of 6 positions". While it runs a row
is measured again until a round has closed past it. The record marks such hours `hours_read`
`whole_rounds`; a cycled run kept without that mark, or one of long rounds kept
by the hour (before #4637), never has its kept
hours shown: opened, its hours are read again from the take's beats in the
background and nothing is written into it, the pane saying "The hours kept with this
run mix its positions, so they are left out.", or "The hours kept with this run
don't follow its rounds, so they are left out.", until they come.
The lift angle or the masks changed after a run ends move its table with the
cards, and a beat rate or an escapement set for the take just stopped has the
run read again at it, its length too (#4058); its take's record follows when
the change is saved. A run found at a beat rate already saved goes into its
take at once, on the settings the take was saved with, whatever else has been
changed since. Until it is there, whatever would let the take go (Quit, New
Session, another take, closing its tab) waits first: "Reading the Run…"
carries on by itself once it is, or at once with **Don't Wait**, asking then
about any other change, and Save Analysis Only is put off. A quit that can't
ask, as Cmd+Q on a Mac, waits for it too, the window standing still (#4087).
Another beat rate set meanwhile and not saved keeps no run out of the take:
letting that change go (Quit Without Saving, say) reads the take at the rate it
was saved with first, waiting the same way (#4498).
An opened run's table follows a lift angle or a mask
only on show.
A stand that can't turn the watch to the first position
stops the test before it begins: "The Power Reserve Test stopped before
it began" over "The stand couldn't turn the watch: {why}.", and its 0 s
take is thrown away with no question. Both servos are read as a visit's
Settle ends and again as the visit ends, before anything moves the stand;
one more than 2° from where the position holds it, or not read, leaves the
visit out (core `Cycle::leave_out`, Norm 262 on #3415): no reading, hour,
chart or Until takes it, a pause or stop in it has no position, and the
run's time and sound stay. After one slip the stand turns on to the next
position, and the status bar says "Left out a Dial Down visit: the stand
moved during it. The run goes on."; a plan keeps it on the step's row. In
a cycle of one position each Each Position is read so, and a slip leaves
out the time since the last good read. A stand that fails twice in a row,
can't be read or is outside its limits has failed part way (core
`Turner::carries_on`); where no turn failed, "The stand moved during a
visit: {why}." or "The stand couldn't be read: {why}." takes the place of
"The stand couldn't turn the watch: {why}." below (core
`cycle::visit_fault_text`). In a plan's Cycle whose Until isn't the watch
stopping, that stops the plan. Any other run
goes on, turned no more, and says on the
status bar "The stand stopped turning the watch" over "The stand couldn't
turn the watch: {why}. The run goes on with the watch where the stand
left it, in no named position."; the card's hover becomes "The stand
stopped part way from that position, so the watch is in no named
position now: Stop Test to end the run.", the Info panel says the run is
in "no named position, where the stand stopped turning it", and the
record names no position from there. Use Positions with the six in their
order is the "6 Positions" button. The turns are kept in the run's record, not as moves
in the take's session. While the run goes on, that record is written so
far beside the take's sound (at each turn, and once a minute as the hours are read),
so a take left by a crash or a power cut opens with each visit under its
own position, its hours up to the last minute kept, and the run
`recording_failed`, "at least" as long as heard (#3483). Until the run
ends, the file says the same to anything else that reads it, such as
`timegrapher watches`: what a crash at that moment would leave. A slip in
the visit a crash ended goes unnoticed: the stand is never read back after
it. The
Paper Strip's position band follows the
visits, a band per visit and none over a turn or a visit left out. A plan's Run Down step runs the same way with the
step's own choice.

A take opened whole that isn't a Power Reserve Test, in one position, with
six hours or more from its first beat heard to its last (core
`power_reserve::from_long_take`), fills the pane the same way: the stop
found as a test finds it (a stretch masked by hand counts as no silence,
#4379), else "The take ended while the watch still
ran", or "The take ended, with no beat heard for the last 4 min 05 s", then the same charts and table. So does a take still listening,
once it passes six hours in one position, as the Positions Test pane
fills while listening: its run so far is read in the background once a
minute of take, "Still listening, no stop found yet" in place of
the take's end (core `Results::still_listening`), and once more where
listening stops; a second position clears it. Its wind at the start is not known,
so its run is never called a power reserve (nor is there one where no hour
of it holds a regular beat): the Info panel's sentence
reads "Ran 40 h 12 min in … from the take's start" ("Ran at least…" when
the take ended first), adding "Read from a long take, not a Power Reserve
Test", the pane shows the grey chip "From a long take, not a Power
Reserve Test" under its title, and Save as
CSV and Copy name the row "Ran from the take's start" (core
`power_reserve::sentence` and `Results::ran`).
Nothing is written into the take, which stays an ordinary take in the
Watches view, and the pane is not brought forward. `timegrapher session`
gives the same run in `power_reserve`, with `source` `long_take`.

`power-reserve.json` (`schema` `power-reserve/1`) holds `started_utc`,
`position`, `sound_kept`, `ending` (`stopped`, `stopped_under_noise`
("at least" as long as heard, with `noise_s`, the seconds of noise that may
have hidden the watch since the last beat), `by_hand`, `plan_ended`
(its test plan ended the step, or stopped on its own), `take_ended` (a
recording ran out), `limit`,
`stop_not_confirmed` (a stop the live check found that the saved reading
doesn't show, core `power_reserve::confirmed`), or `recording_failed`,
`input_failed` or `turn_back_failed` (the stand couldn't turn the watch back
after Set Up), each of the last four "at least" as long as heard),
`first_beat_s` and `last_beat_s` (audio seconds of the take), `run_s`
(true seconds from the first to the last), `silent_s` (seconds listened to
after the last beat; left out where not known), `pauses[]` (`from_s`, `to_s`:
the silences of 30 s or more inside the run that the watch didn't run on
through, time under noise that may have hidden it not counted), `times` (below) and
`hours[]`: `hour` (0,
1, 2, ...), `span_s` (true seconds, 3,600 but for the last),
`rate_s_per_day`, `amplitude_deg`, `beat_error_ms` (signed, from the
unlock) and `read_s` (seconds of whole 10 s readings), each value null
when not read, and `temperature_c`, the mean logged in the hour (°C, to a
tenth), left out where too little was logged (#739). In a run turned through positions each also has `mean_of`
(`positions`, and `rounds`, how many whole rounds it is the mean of: 0 in a part
round or an hour with none, where `read_s` says nothing). A run shown by round
(#4637) has a row a round in `hours[]`: `start_s`, true seconds from the first
beat to where the row starts, `span_s` its length, and `hour` the whole hour it
starts in, so two rows can share one. `read_at` is the `lift_deg`,
`escapement` and `masked` stretches (seconds of the take, left out for none)
the hours were read at: a take moved to a watch with another, or saved with
other masks in its run since,
opens without them, then has them read again as it is now, and nothing written
into it; moved back, or the masks as they were, its file's stand (#4289,
#4342). A file kept before it named its masks is taken to have had none. With a sound file gone from the
take's start or middle, they can't be read again, for a lift angle or a mask
changed either: the pane shows none and says why, and those the file keeps
show again once the change is undone (#4254). For a file kept before it said,
it is what the take's `session.json` gives, the lift angle last set on the
test: hours whose lift angle was changed after the test in v1.2.1 or before
can still be at the first one. The hours are on the clock the Rate card is on: once
the test has stopped and its take's own clock is read, they are read again on
it and written into the take, and into a copy of it being saved elsewhere
then (#4586). Hours a file keeps from before that, with an
hour's `clock_unknown` caveat, are read again on the take's clock when it is
opened, where it has one, and nothing written into it; with a sound file gone
as above they stay as they are (#4534). An hour's `no_watch` caveat at a rate only guessed is kept
as `"rate_guessed": true` with no `reason`, so that v1.2.1 can read the
file (#4115), and one where only every second beat was heard as
`"every_second_beat": true` (#4355). For the same reason the file keeps four other values as the
nearest one v1.2.1 knows, with their own name beside it (#4368):
`plan_ended` as `"plan_ended": true, "ending": "take_ended"`,
`turn_back_failed` as `"turn_back_failed": true, "ending": "stop_not_confirmed"`,
`stopped_under_noise` in the same way,
and an hour's caveat `unlock_too_faint` as `"unlock_too_faint": true` in a
`reading_windows` for the amplitude with `windows_used` 0. `--json` gives them
all as themselves. A cycled run's also holds `hours_read`, `whole_rounds`: each
row of `hours` is the mean of its positions over whole rounds (above).
Every time in it, a cycle's visits' too, is in seconds of the take's own
sound, which leaves out sound the app lost, and `times`, `sound`, says so
(#3735). Files kept before that have no `times`. A cycled run in one ran on
through lost sound: opening the take, `session` and the Watches view move
its times by the breaks `session.json` lists, drop a pause that was lost
sound, and write nothing into the take (core `power_reserve::Times`). Where
its visits can't be placed the results are refused, in words:
`session.json` can't be read, lists a break with no place or no length, or
lists breaks under 0.5 s that come to more than the Settle. The Watches
view lists such a take as Power Reserve, with dashes for its figures and no
position, and its hover says why. Opened, a take whose results are refused
or can't be read says so in the status bar and names no position on the
Current Position card or the strip; This Take, the Distributions, the
steadiness tests and the whole take's figures are left out, and the reading
cards give the moment's figures alone (#3757). With no
`session.json`, which the app always writes, they are read as they stand.
A run in one position with no `times` is read as it stands too: its first
and last beat and its pauses may run on through lost sound, and none of its
figures rests on them. In any file without `times`, a stop where sound was
lost at or after the last beat, with under 10 minutes heard after it, reads
as `stop_not_confirmed`.

**Isochronism.** A tab beside the Steadiness panes, from the same run of tests: the
rate by amplitude in 2° steps (the median rate as a dot, with bars over the
middle half; no curve is fitted since 13 Nov, #1510). **View** in its
toolbar picks this **Curve** or the **Walk** (#741), when core has one:
the rate against the amplitude for each
merged stretch of time, each dot coloured by hours since the take's start
(the time colour map, with a key), joined in time order by a trail that
shades from each dot's colour to the next's and breaks
where core says a stretch was left out or the take broke; a ring marks the
start, a large dot the end with its hour, and a ring each 12 h (24 h on a
take over 96 h) with its hour beside it; each dot's hover
is core's. Each axis is named with its unit over the numbers, and the plot
is never taller than 1.1 times its width. Both views span the same amplitudes, so a degree stays put
when the view changes. No words sit on the plot (#1507): a title line
above either view gives the slope with its ± and the amplitudes it spans
("Rate · −0.17 ± 0.02 s/d per degree, 119° to 173°"); a facts box in the
emptiest top corner gives the median rate at the lowest and the highest
step, and in the Walk, last, where the amplitude stops being read while
the rate goes on ("No amplitude after 63 h"); a key row under the plot
names the dots ("Median rate in each 2° of amplitude (28)") or keeps the
Walk's colour key; a dot's hover gives its step's median, middle half and
readings. The **i** in the toolbar opens the finding in full, how the
slope and its ± are read (errors in variables, Fuller 1987) and, in the
Walk, where the rate goes on with no amplitude. The view
setting is kept between runs. The curve
needs the amplitude to fall
through at least three 2° steps, which a run-down over some hours gives
(a long run-down is one way; any take over a wide range of amplitude
does).
**By position** (#3062): a Power Reserve run cycled through positions on
a stand, running or opened, is read one position at a time (core
`steadiness::isochronism_by_position`): each position's curve from its
own readings after each Settle, never joined to another's, and its walk
with one dot for each visit. Both views draw every position on one plot
over one amplitude axis, each in a colour and a marker of its own, its
bins' bars or its visits joined in order in that colour; the title line
says "Rate · one curve for each position" (or "one walk for each
position, a dot for each visit"); there is no facts box and no figure
that compares the positions. A key row under the plot names each
position in your Position Names, or says it has "no curve yet" or "no
walk yet", and in the Walk, as the single walk's does, what a faded dot
is ("Thin: under 60% read") and how many dots fall off the plot; a dot's
hover starts with its
position; **i** gives each position's visits and its slope or why it has
no curve. The run's visits come from its kept results, else its cycle so
far; an answer read before the run's results were opened is read again
once they are.
A note on what it needs is behind the **?** in its toolbar. Until there are 5 minutes of beats in one position, the
Steadiness and Isochronism tabs say so, with how much of the watch has
been heard so far, never the silence or the stand's noise ("none heard so
far" while no reading hears a watch, and no count while no reading yet
covers a whole Average Over of it), and the tests start once that count
reaches 5 minutes. They read only the stretches a watch was heard in:
each stretch no reading hears one in is left out and cut at both ends,
as a mask is, "Tested over" counts the beats heard, and they run again
only once another minute of beats is heard, so silence after an answer
reads nothing again. What counts as heard rests on the Average Over, so
a new Average Over reads them again. During a Positions Test they say
that the test never stays that long in one position. Steadiness scrolls
with a bar always showing when the pane is too short for every row.

**True Clock.** While it listens, the app times the microphone's clock
against the computer's. After 20 minutes of listening (70 on Windows, #4769), once the timing is
known to half a ppm, the station's card in Settings › Stations
(#3240) shows the error it timed (with how much has been heard
until then) with a **Keep** button if no error is kept for that input yet, or if the one kept
is more than 2 ppm from it; then the line also gives how far apart they
are and the day the kept one was measured, since an input reached by a
shared name (the system default, say) may be another sound card. A busy
computer delivers sound less evenly, so the offer can come later. The
timing is only right when the computer's clock is kept by internet time
(NTP). With no error kept for the input, and once the first 30 s of sound
gave no USB lines that correct the clock, a chip beside the Rate card's
title says **Measuring Quartz Correction**, with or without a watch
(#3916). Its click gives how much of the 20 minutes (70 on Windows, #4769) has been heard, and
why USB lines that were read are not used, or that they are being checked. Once timed it says **Quartz
Correction Ready**, and its click gives the error, what it does to every
rate and a **Keep** button, the same Keep as the station's card. In less
room the chip says the share heard (**30%**), then **Keep**. On the
narrowest card it is at the end of the trend row, a bare warning mark while
timing and **Keep** in the trend's place after. Beside another limit it is
counted with it. It never shows with an error kept, or on a stopped or
opened take. When the microphone's own clock error has been kept (by **Keep**,
`timegrapher clock measure --save`, or `clock from-log --save` after a
take with a clock log; see `clock` in [the agent
interface](agent-interface.md#clock)), the station's card shows it, with
the day it was kept. A sound card's crystal runs a steady 10 to 50 ppm off,
which moves every rate read on it by 1 to 4 s/d. While listening, the
readings, the big figure included, are put on the clock the take would be
read on if it were saved and opened again (#1721): the kept error, which
the USB microphone's lines take over from once they are read; the Rate
figure's hover says which. With neither, the big figure stays on the
card's clock, as tg reads it. The kept error is looked up when a microphone session starts: the one kept for the input's endpoint, else one kept by its name alone, unless another input listed has that name (then none, and Settings says why; see clock in the agent interface). A take opened from disk whose session file names a clock
log (every take the app keeps has `clock.csv`) is read on that log
instead, fitted as `timegrapher session` fits it: the Positions Test
tables, the readings worked out over the whole take, the Rate figure and
the Charts are all corrected for that take's own sound card, so one take
has one rate and it is what the command line reads. A take just stopped
is read on its log the same way (#2151, #3895). The Rate's hover
says first that the figure is on the take's clock log, and by how many ppm. A log
of under 10 entries (those of the first 3 s and the last one don't count, #4851), or one measuring the clock to a standard error over
20 ppm, corrects nothing, nor does a short one made on Windows that can't
rule that correction out (#4769): the take is read on the correction its session
file gives, else the one kept for its input, as while listening (#3623),
or as heard when there is none, and the Rate's hover
says what the log measured and why it isn't applied. Where the
recording carries USB lines, they set the rate instead, log or not, as
`timegrapher series` reads it: the log then places only the take's
breaks, and the Rate's hover says first that the figure is on the take's USB lines,
by how many ppm, and what the log measured. Where that log is good enough
to correct on its own and the two measure the card more than 5 ppm apart
(and more than twice the log's standard error), the status bar's right
side warns of it, for instance "USB lines and clock log 100 ppm apart…",
and a click gives both figures; the rate stays on the USB lines. Lines
that read the card more than 100 ppm off set the rate only where the
card's timing against the computer's clock is within 5 ppm of them
(#3920): live, as timed from 4 minutes of listening on and each minute
after, and on an opened take, by its clock log. That timing must run 3
minutes or more, over 10 entries or more, with a standard error of at
most 2.5 ppm. Until then the Rate's hover says the app is checking; where
the two don't agree, or there is no log, the lines are not used, and it
says why. The lines are read from the
first ten minutes of the take's sound after it opens, and the figures
and charts follow once they are. In the Watches view, a take's Rate is
corrected the same way. A log
that can't be read is named in the line shown on opening, and the take
is read as heard. A take whose session file names no clock log is read
on its USB lines, else on the correction kept for the input it was
recorded on, as `timegrapher session` reads it, and the Rate's hover
names which; with neither, it shows no True Clock. **Settings** › Stations
shows each station's microphone's kept clock on its card, and the others under the cards (#3240): each its own row (its error in ppm
and in s/d, the day it was measured, how, and over how long), with
**Forget** beside it. A station with none says "No clock kept yet. It is timed while this station listens."; when the only clock kept for its name can't be told to be its own, its card says why it isn't used instead. Where kept clocks share an input's name, each row names its input as the microphone menu does, or by its id when it isn't listed (on Linux by its USB port where two share the id), and one kept by name alone is marked "(by name)". Forget first asks, naming the input, its error and
the day it was measured, since getting it back takes 20 minutes or more of
listening (70 on Windows); then it removes it from the same `clocks.json` that
`timegrapher clock list` and `clock forget` read, so the command line and
the MCP server forget it too; rates from that input are then read on its
own clock again, and True Clock goes from the hover, until it is timed and kept
afresh. Do this after changing the microphone or sound card behind an
input's name.

**Clipping.** Whenever a beat in the readings has a clipped sample in
its sound, counted as `timegrapher analyze` counts them, the status bar
says so once, for the Amplitude and Beat Error it limits, in a chip,
**3% Clipped**, its hover saying why it matters. Clipping flattens the loudest part of each tick, which
moves the drop and so the amplitude and the beat error; the rate is
unaffected. Beats cut flat below full scale count too, where the loudest stop at one
level, up and down alike: a sound card with its microphone boost too high can cut them before
Input Level turns them down. The chip follows the readings: it shows while the beats
being averaged clip and goes when they no longer do. The peak meter, in
Settings under Stations, says "clipping" on any sample at full scale at once; the
chip counts the beats in the readings. Even a watch driven several times
past full scale is still read, with the chip, rather than taken for
silence: when most of the beats found clip, the flattened peaks no
longer count against the signal.

**Panes.** Below the readings, to begin with, are the paper strip (with
Rate Line and Parallel Guides on) and under it the tick tock profile,
with the Scope as a tab behind it. Every other pane, the Watches view
included, starts hidden, and its icon at the top or the View menu shows
it: the charts of rate, amplitude and beat error over the session, the
distributions, the Steadiness views, Isochronism, the Positions Test and
Power Reserve. Charts and Distributions open as tabs behind the profile,
so showing them never takes room from the strip. No pane on show is laid
out shorter than 140 pt (240 pt wide side by side). Charts is kept tall
enough for its toolbar and every chart turned on, and Distributions for
its toolbar and one plot, at a readable height (about 60 pt of plot for a
distribution): the room comes
from the panes with some to spare, and a window too small for them all
keeps the Paper Strip's least first (its lane, 100 pt of dots and its
time axis) and shares the rest in proportion. A plot pane left too short
to read keeps its tab and toolbar and says so in one line in its place
("Periods not shown: no room. Drag the divider up or make the window
taller."). A
layout saved by an earlier version of the app is set aside once for this
starting one. Drag a pane by its tab
to put it beside, above or below another, or onto another's tab to stack
them. Let go within 40 pt of the panes' left, right or bottom edge, at any place
along it, it takes that whole side (#4803, `app/edge_dock.rs`): a third of the panes'
width, or of their height at the bottom, or less where the others need the room,
never under its least while the window has room for them all, outside any pane already there, and marked just where it
will land; over a tab row there it joins the row instead. Drag
the gaps between panes to resize them; sizes set by a drag stand
(though no drag takes the Paper Strip under its least), and are kept
with the layout, until a pane in that row or column is
shown or hidden. The selected tab takes
the card's colour, joined to the card below it. The × on a tab hides
that pane (the status line names where the View menu lists it, under
Analysis for an analysis pane, until it shows again on any station), and the icons and the View menu hide or show each pane
and the readings across the top; a hidden pane comes back where it was,
and changing the strip's direction keeps the choice. **Reset Panes**
(in the View menu) puts the panes back as they start, with the readings
shown. Periodicity views will join
them.

**Tucked panes** (#4802, `app/tucked.rs`). The **–** beside a tab's ×
tucks its pane away as a tab on the window's nearest edge, left, right
or bottom (the bottom for a pane across the whole width); so does its tab
let go past the panes at that edge, marked as it is dragged there (just
inside, it takes that side among the others), and an edge's tab can be dragged to
another edge. The edge's tabs, 28 pt deep, partly in the window's
margin, show each pane's icon and name, at a side turned a quarter; where
the edge is too short for the names they show icons, the name in the
hover. The pointer resting on a tab for 0.3 s
brings its pane out over the others, which don't move or change size; it
goes back 0.4 s after the pointer leaves both, but not while a button is
down, a menu is open or a field in it is typed in. A click on the tab holds the pane
out until the tab is clicked again. One is out at a time. Esc doesn't
close it: it is the E-STOP's alone. Its inner edge dragged sizes it, from
40% of the panes' width at a side and 45% of their height at the bottom,
never under a pane's least size nor over all the others, and the pin at its top right puts it back
among the panes where it was. A tucked pane counts as shown: its icon stays
lit and its View item ticked, and either hides its tab and brings it back. It is
drawn, and so worked out, only while it is out; a test goes on
without it. Start Test, New Test and a test's take opened hold a tucked pane out where
they would bring it to the front; a plan going on to its next step
leaves it tucked. Each station keeps its own tucked panes and their
sizes with its layout (`panes_tucked`), Reset Panes leaves Notes alone tucked,
on the right as at the first start, and an older build finds the panes hidden.

**Notes** (#4832, `app/notes_pane.rs`). The note on the take: one box for the
words, and its photos in a row under it. It starts tucked on the right edge,
in a layout from an older version too. Its toolbar has **Add Photos…** and
the **?**. Photos (the formats a watch's take) can be dropped on the
window too while the pane is drawn; a click opens one, and a right click has
Open, Show in Finder and Delete… (Remove for one not copied yet, which leaves
the person's file). Photos picked go to the take **Add Photos…** was pressed
for, where it is by then if it was saved or moved while the dialog was open;
if it was deleted, the status bar says they weren't added (#4863).

There is no Save. The words are written a second after typing stops, and at once
when the box loses the keys, at Stop, as another tab shows and as the app
closes. They are the `notes` of the take's `session.toml`; the photos are
copied into `photos/` in its folder (core `take_note`). Beside sound not
saved yet the words are in `note/note.txt`, and Save, Keep in a Watch and a
crash's Unsaved Take Found bring both along. Written before Listen, they wait
in the window and go with the take that starts next; a new take's box is
empty. While the take can't be written (it is being saved, read, copied, or
having its sound removed) the words wait and are written after; a write that
fails says "Couldn't save the take's note: …" and is tried again;
quitting before it is written asks first. The box is
greyed out, with the reason, on a recording that is no take (a sound file
opened by itself) and on a read-only copy.

The questions before unsaved sound goes name the note and photos with it, and
a Quick Listen that has either asks as any other take does. A note with no
take at all is asked about at Quit, at closing its tab and at opening a
recording over it. A note never changes how the take is read.

**Tick Tock Profile.** The typical sound of the ticks (blue) and of
the tocks (deep orange) over the averaging time (Average Over, up to 60 s, so
it describes the same beats as the readings; a longer time gives a
steadier shape, and after lengthening it the beat count fills in as beats
arrive), from the drop's side of the beat back
through the unlock, with a shaded band where the middle 80% of beats fall
and the marks the engine read, named outside the plot: a line from the
top is an edge, a ring on the curve is a sound. The edges (Unlock, Drop and
Peak, where amplitude and the unlock-based beat error come from) are solid
grey lines coming down from their names in bold above the plot, each
stopping just short of the trace, with a short white bar across the trace
where it meets it. The three sounds (Unlock Sound, Impulse
Sound and Drop Sound, where the engine tells them apart) are hollow grey
rings on the trace where each sound has risen halfway up its own climb, each with a
dotted leader straight down past the plot to its name in grey italics
below it. Names never sit inside the plot: where two would come closer
than 12 points (more than a word space, so two names never read as one
phrase), the later one moves one row further out and its line runs on to it, and
where that row is taken too it slides along with a short angled leader.
A name changes row only once an overlap starts or ends by 2 points, so
names don't hop as the sound drifts. Where an edge and a sound meet the trace together, the bar sits inside
the ring. On a short plot the bars and rings are smaller, and one that
would cross an edge's name drawn in the plot is left off. A name drawn in the plot sits on whichever side of its line the trace stays below it, never over another edge's line (where it would read as that edge's name), and is left to its line's hover when no side is clear. Each name sits on a box of the pane's colour, so another mark's
line passing behind it doesn't run through its letters. Hovering a line, a ring or a name
gives its name and time. The edges and the sounds are two different
measurements of the same averaged sound, not single beats, so they sit
near but not exactly on each other. A profile worked out from the recording leaves out the
beats inside a mask (#3373). It waits in the cards' words while they show no
figure, but still draws where they say "Too Few Beats in a Row": lining up
the sounds of the beats needs no rate (#3690). A sound is missing when it can't be
told apart from its neighbour (a soft unlock merged into the impulse,
say). The Unlock Sound and Impulse Sound are found from the Unlock, so
where a side has no Unlock, it has neither. A lever's side has none
where its Unlock to Drop is more than 15% off both the other side's and what
the readings just before it gave that side: it was read on another sound
(#3395). A watch whose two sides always differ keeps both. Each plot carries its side's facts in its top-left corner, over
the quiet lead-in before the unlock: Beats, Unlock, Drop and Unlock to
Drop, a row each, the values with their units. The amplitude isn't
there: the Amplitude card reads the same moment, with its ±. The box is the
same on both plots, so Tick and Tock compare row against row, and it
sits under the band and the line, so a spike that runs into it still
shows. On a plot under 100 points tall it keeps Unlock to Drop alone,
and hovering it gives all four. There the box takes the top right
corner where the trace runs under the left and not the right; where the
trace runs under both corners it keeps fewer rows, Unlock to Drop last,
and none where even one would sit on the trace, so the picture comes first. A plot that would be under 100 points with its names outside
takes them in: the edges' names sit along its top on the plot's
background, one row, under the trace (Unlock starts right of its line
where the facts box has the corner, and a name that would crowd the one
before, usually Peak beside Drop, is left to its line's hover); the
sounds keep their dots, and hovering one names it. Stacked, the one
time axis is under Tock. With the strip moved back, the moment shown
is said on the strip; the facts box's hover starts with it ("at 10:00,
set by the Paper Strip."), as the Scope's Unlock and Drop marks' hovers
do. The noise floor is a flat
dashed line. The Tick tock
profile card switches the edges and the sounds on and off, switches
**dB Scale** (lit: decibels below the loudest point; off: linear)
and lays the tick above the tock (Stacked) or beside it (Beside). Tick and
tock share one vertical scale, so a quieter side shows smaller, and every
grid line is drawn alike.
Both plots show the same stretch of time. **Time From: Shared** (the default) draws
tick and tock on one clock: 0 ms is where a watch in beat would drop, and
each side sits half the beat error from it, so the two drop lines stand
the beat error from the drop apart and the two unlock lines the beat error
from the unlock. **Own Drop** measures each side from its own drop, so both
drops sit at 0 ms. The two beat errors differ when tick and tock take
different times from unlock to drop, the imbalance that also gives them
different amplitudes; the unlock figure is the one tg reports. Above each plot are the beat count, the marks in ms
from that side's own drop, the unlock-to-drop time and the amplitude they
give. Linear (the
default) shows the envelope as the engine measures it; dB shows the level
below each side's loudest point, so the quiet unlock shows more clearly. Stopped, once the take is read whole, the
pane works each moment out from the take's sound, as its file opened does
(#3374); until then it shows the sound the session kept nearest the end
(one every 2 s). For a recording analysed all at once it is worked out
from the file.
When the tick's and tock's marks disagree, or a mark sits mid-ramp, the readings
built on them are suspect.

**Scope.** The sound itself, beat by beat, like the scope view on a
Witschi (whose _Testing Methods for Mechanical Watches_, 2025, p. 23, gives the
same 20, 200 and 400 ms spans): what the engine heard, high-passed at 1 kHz, not an average. A
tab beside the Tick Tock Profile, set in its toolbar.
**Span 20 ms** shows the Tick and the Tock
in rows of their own, lined up on the drop, from 14 ms before it to 6 ms
after, with the profile's Unlock and Drop marks: solid lines, named in
a row above each row as on the Profile (inside its top on boxes, where a
row is short), with the time on the pointer. **5 ms** (3.5 ms before
the drop to 1.5 ms after) and **10 ms** (8 ms before to 2 ms after) show
the drop closer still, and **50 ms** (15 ms before to 35 ms after) the
sound and what rings on after it, all with the same marks. **One Beat**
(a drum and its sticks)
runs from 15 ms before one beat to 15 ms before the next, at the
watch's beat rate (125 ms at 28,800 bph, 200 ms at 18,000). **200 ms** shows one
row each from 20 ms before the beat to 180 ms after, so the next beat
shows too. **400 ms** shows every beat in one grey row, three or four
beats at once. **Beats** draws the latest 1, 4, 8 or 16 over each other,
the older ones fainter, so a beat that differs from the rest stands out.
Each row is scaled to its own loudest beat, so the Tick and Tock rows
compare in shape, not in size. While listening it shows the latest beats; stopped, or on a
recording, it shows the last beats, read from the recording. Only the few seconds around the beats are read, however long
the recording: a WAV seeks there and a FLAC is searched by its frame
headers (`span.rs`). No crosshair, as on the other sound plots.

**Paper Strip.** Its toolbar runs, left to right: Rate, Amplitude, Beat
Error and Temperature (Draw Over the Strip, below); Width and Length, each one field with
its presets under its ▾, then Fit; Centre and Auto-Centre; Rate Line and
Parallel Guides; the Mask tool (scissors) and the Position Brush;
Direction and Still Paper; and Export. One dot per beat, tick and tock in two colours. Across
the strip is how early or late each beat came against a perfect clock
beating exactly at the nominal beat rate (every 125 ms at 28,800 bph): a
beat before that clock's beat is early, after it late, drawn as Witschi's
Diagram view draws them, where a rising line is a watch that gains
(_Testing Methods for Mechanical Watches_, 2025, p. 18). Along it is time; both axes
are labelled, in ms across and in minutes and seconds along, and every
grid line is drawn alike. **Rate Line** (on by default) draws the Rate
reading as a thin solid magenta line over the beats it was fitted to, on top
of them, as tg does: if the dots follow it, the reading describes them
well. **Parallel Guides** (on by default) adds faint magenta lines at the same
slope across the whole strip, one per grid step, since the eye judges
whether lines are parallel far better than it judges a slope; dots that
bend away from the guides show the rate changing. The guides show with or
without the Rate Line. Under **Draw Over the Strip**, rate (magenta), amplitude
(violet, on by default) and beat error (amber) readings, in that order
as everywhere in the app, can be drawn
as lines against the same time, each on its own scale, whose ends are
written in its colour above the strip (beside it when the strip lies
across), as some versions of tg do for amplitude: a wobble in the rate
that comes with a dip in amplitude shows at a glance. The lines use
readings spaced a four-hundredth of the strip's length apart (about 4.5 s
on a 30-minute strip, never closer than half a second), or the
recording's own when those are no more than twice as far apart, and
break only where the readings do. The fourth, **Temperature** (on by
default, #739), is the temperature logged in the take (core
`temperature::log::Log::line`), in the neutral secondary-text grey on an axis
named "Temp." with "(°C)" under it, over at least 2 °C
(`temperature::LEAST_SPAN_C`). It breaks where nothing was logged. With
nothing logged the switch is greyed and the strip keeps the axis's room. The
log is in seconds of the take's sound; on a take still on the Bench, whose
strip counts its pauses too, it is put on the strip's time.
Running **across** (the default), time goes left to right with the newest
beats on the right, and early is up, with the strip above the charts.
Running **down**, as on tg, the newest beats are at the top, a watch on
rate draws a vertical line, a gaining watch leans right as it rises (/)
and a losing one leans left (\\). A direction already chosen and saved
stays as it was. The gap between the two lines is the beat error. A line
that runs off one edge comes back on the other, so the strip's width is
its zoom and its length sets how much history it shows. Type both (a width
of ±0.1 ms to ±60 s, typed in ms; a length such as `45`, `5 min`, `2h` or
`1:30:00`) or pick a common value from the ▾ inside each field: the widths
run from ±1 ms, for a good watch's beat error, through ±62.5 ms, half a
beat at 28,800 bph and the widest view in which tick and tock can't wrap
onto each other, up to ±60 s, so a long run-down take that drifts by many
seconds can be shown without wrapping; the lengths run from 10 s of beats
to three days, and up to 80 hours, a power reserve run's limit, can be
typed; the app keeps every beat of that long a take, where it used to
keep only the last day's. Where the beats are more
than 48 to a point along the strip, every nth tick and its tock are
drawn, as the rest would only lie under them.

**Still Paper**, the switch after Direction (a sheet with a trace that
runs off its right edge and carries on from the left, lit while on). Off, the paper slides along under the pen, the newest beats at its edge. While the app listens and no beat comes, the paper moves on all the same, as a printing timegrapher's does, and the strip says the cards' wait. Stopped, it ends where the cards' readings do: the watch's last beat, or the end of the sound when no watch was heard. On,
the paper stays put and the pen
sweeps along it, back to the start every Length, as a scope draws: a time
lies (t mod Length) / Length of the way along, laps starting at take time
0. The last lap stays ahead of the pen, wiped just in front of it by a
blank 4% of the strip (at least 8 points), so the strip shows the same
Length less that blank. Time labels are the take time of the ink under
them. Lines, bands, masks and the track are drawn a lap at a time, so none
runs across the wrap or the blank. Looking back, paused or on an opened
take the pen is at the strip's end, and dragging or the wheel moves it
through time the same way it moves moving paper. Fit is greyed while the
paper is still, with nothing to fit; zooming changes the Length about the
pen. The choice is kept between runs.

**Fit**, the switch beside Length (arrows out to two edges, lit while
on), shows the whole session so far along the strip, up to the take's end: its newest beat or reading, or, while no beat comes, the sound heard, the same
end the charts and Readings Over Time have (its last 80 hours when it is
longer):

- While it is on, the length keeps growing with the take as beats arrive.
- Zooming the strip's time (Cmd or Ctrl and the wheel, a pinch, or a
  length typed or picked) or looking back through it (the wheel,
  dragging, or a click on a chart) turns it off.
  Changing the width leaves it on.
- Opening a take turns it on and sets the width to the narrowest of the
  listed widths that holds all its beats without wrapping (leaving out
  one stray dot in a thousand at each end), so the whole take shows at
  once. Listen, or a new test, then brings back the width, length and
  Fit the strip had before. A width or length changed by hand meanwhile
  stays as set.

On the strip, the mouse wheel or a trackpad swipe either way (with Shift
too) moves along the session (live or not), as dragging along the
time axis does, and back at the newest edge it is live again. Cmd on the
Mac, or Ctrl elsewhere, and the wheel (or a pinch) changes the length, out
to no more than the take: live, the newest edge stays where it is; looking
back, the time under the pointer stays where it is; Alt (Option on a Mac) and the wheel changes the width. Dragging across slides the trace, and a double
click returns to the newest beats and centres them. **Auto-Centre** (a
pushpin on a dashed line, lit while on) keeps
the newest beats on the centre line all the time, so the older ones slide
away from it as the rate wanders; sliding the trace by hand turns it off.
**Centre** (two arrows meeting on a dashed line) centres once.

**Mask** (scissors: nothing is deleted, the beats stay, faint under hatching) leaves stretches out of the readings, such as a bump of the
stand in a long take: with it on, dragging along the strip over the beats
masks that stretch (one under half a second is left alone, as a slip of
the mouse), dragging a masked stretch's edge moves it (the pointer is a
cross over the strip and a two-way arrow within 8 points of an edge),
dragging with the right button still looks back through the session, and clicking a
masked stretch, or right-clicking one with Mask on or off, brings it
back; **Edit ▸ Remove All Masks…** brings them all back, after asking. Stretches that overlap, by
masking or by moving an edge, join into one and stay joined. Masked stretches are shaded on the strip and named on its track,
and the Mask tool's hover says how many there are and how long they add up to.
They are cut like a break in listening, at both ends: no reading reaches across one,
nothing is read inside one, a chart's line breaks there and comes back
once a whole averaging time has been heard after it, a beat in each 2
seconds of it (as at the start of a session and after a break; each
point on a line is the reading over the averaging time that ends there,
which is why the line is blank just after one), the steadiness tests
and their views leave out any 10-second reading (rate, amplitude or beat
error) that takes in either end of one, as they do one with a 2-second
stretch of no beats in it, and the charts, the whole-take figures, the
distributions (their 2-second stretches too), the steadiness tests and a
Positions Test leave their beats out; a Positions Test's positions are
read again when what is masked changes. A reading whose averaging time
takes in masked sound says how many seconds were masked, unless it is
under 0.05 s; the reading Report a Problem sends, and `timegrapher`'s
JSON, keep the caveat and its seconds even then.
A take saved from a session in the app keeps every masked stretch
(`masked` on each recording of its `session.toml`, in seconds of the
saved sound; see [sessions.md](sessions.md)), so `timegrapher session`
leaves them out too, and all of them come back masked when the saved
take is opened. Masks on a recording opened from disk are
kept when it is saved: a mask change marks it unsaved, and **Save** in
the File menu (Ctrl+S, Cmd+S on a Mac) writes them, and New Session, opening
another recording, a take of a watch, the Listen icon on the Listen card,
the Positions Test pane's Start Test, or quitting asks first when they've
changed; they stay on show until
listening starts. On a take it changes only `masked` on the session file's
entries for what was opened, written whole through a file beside it;
comments and everything else stay as they were. A lone file, or a folder
with no session file, gets a new `session.toml` with what saving a take
recorded here would write for the same settings (its one entry is the
whole folder), which makes its folder a take that the app and
`timegrapher session` open as one; opening the file itself then reads it
too. It is refused, saying why, when the folder holds other recordings, or
a session file that doesn't list what was opened. In a folder of several
sound files each mask goes to the file it is over, in that file's seconds,
and to an entry for the whole folder too, in the folder's (#4587).
A mask added over a file the session file doesn't list is refused, naming
it: so is one over a FLAC read in place of a listed WAV that is still there
too, as the two may be different recordings (#4575). Such a folder opens
without that WAV's position and masks, and says so (#4588). A mask the
session file already has over a file it doesn't list stays as it is until
it is brought back. Report a Problem sends
the masked stretches with its details. While Mask is on, dragging along
the strip masks instead of sliding the trace. Mask turns off, and nothing
is masked, when a new take, New Session or another recording starts.

**Position Brush** (the highlighter, the brush's position code in teal,
then ▾) marks a stretch of the strip as one position, on a live take or
one opened. A Positions Test's take, run or opened, sets its own
positions: the brush is greyed there, while a Power Reserve Test
runs, which keeps one position, and on a Power Reserve take whose results
can't be read (#3757).

- Pick a position from its menu, then drag along the strip. While
  dragging, a teal preview says the position and the times, such as
  "CD 4:30 to 5:30".
- A drag stops at the newest beat. A stretch painted up to the newest
  beat (within a second) leaves the watch in that position from then on;
  otherwise the position after the stretch carries on there.
- Painting is a correction after the fact, so it never starts a
  settling: an edge it makes starts at the fade. A change of position
  recorded (on the Current Position card, or by a Positions Test) that
  painting covers loses its settling; painting from inside a settling
  cuts it short there. Painting the position already recorded changes
  nothing.
- The positions recorded stay under the painting. A right click on a
  painted stretch in the track's lane takes that painting off and brings
  back what was recorded there, its changes and settling with it (the
  app has no Undo, so this is the way back). Hovering a painted stretch
  there says so.
- **Stop Painting** at the end of its menu puts the brush down.
  It and Mask turn each other off. It isn't offered during a Positions
  Test, which sets each position itself.
- Dragging a change of position along the track moves it, brush on or
  off, with its settling; it stops half a second short of the changes
  either side. A settling it is dragged into ends there, and is whole again
  once it is dragged back before the take is closed (#4378).
- What the brush paints is the take's position record, the one the
  Current Position card writes: the track, the charts' marks, the
  Positions Test table and saved takes all read it. Times are
  kept to a tenth of a second. A take saved with painting showing also
  lists the positions recorded under it, as `[[recorded]]` entries in
  its `session.toml` (each with its recording's `file` where the folder
  holds several, #3961), so Remove Painting works after it is opened again;
  readings, here and on the command line, take the positions shown.
- On a recording opened from disk it is saved as masks are: a change
  marks it unsaved, and **Save** writes one entry per stretch in place of
  the entries for what was opened, each keeping everything else the entry
  it came from said, such as its wind and notes (each later position
  starting after its settling, with `settle_s = 0`, as a saved take's
  do), and the positions recorded under any painting. What
  shows before Save shows when the take is opened again. An entry whose
  stretch wasn't painted is written as it was, and paint over two entries
  that say different things is a stretch from each, on the strip and in
  the readings as soon as it is painted, then in the file. It is
  refused where those entries list more than one file, or the folder holds
  a sound file they don't list (#4575).

**The track** runs along the top of the strip (down its right side when
the strip runs down):

- Each stretch in one position is teal, named at its start ("Crown Up
  (CU, 3H)"), or by its code where the name doesn't fit, or not at all.
- It is solid through the settling after each change recorded, then
  fades over 40 s and stays faint, so each change shows; a thin dark
  line marks each change. The solid band says **Settling** where it is
  64 pt wide or more, **STL** from 28 pt, **S** from 12 pt, and nothing
  narrower, in dark text on the teal; the position's name starts after
  it. Hovering the band always says "Settling" and how long. Changing
  **Settle** on the Positions Test pane redraws every band and the
  table, except those in a guided test already run: a test's stretches
  stay as it read them, and the new Settle is for the next test. On an
  opened take of a guided test, Settle is no field but the test's own
  time ("10 s", "8 to 10 s" where they differ, "—" where the take didn't
  keep it), so nothing there changes what the test measured (#2263); on
  any other opened take the field starts at the settling that take was
  read with, counted, as a new one is, from where the stand's masked turn
  ended (#3750); where every settling in it was cut short, at the Settle
  it was taken with (#3889). In a settling cut short by the next move or
  by Stop, the cards count to where it would have ended. A change painted with the Position Brush starts at the
  fade. The plot behind the beats takes the same at a sixth of the
  strength.
- Masked stretches are grey hatching over it, named "Masked", or
  "Position not known" over what was heard before the stand's position
  was known, for as long as the take is on the Bench it was heard on.
- Each name sits on a small plate of the card's colour, in the text
  colour, so it reads over solid teal, faded teal or hatching.
- During and after a Positions Test, the time before the test and the
  time it didn't use are left plain, with their names.
- **Tick** and **Tock** are in the corner left of it; each line drawn
  over the strip is named in its colour in the corner right of it, above
  its scale. When the strip runs down they stay above it.

**Charts.** Rate, amplitude (the average, from the ticks and from the tocks) and beat error (from the
unlock and from the drop) over the whole take, one chart above the other
in the one pane, each with its reading's name at its top left. The hare,
the swing and the seesaw in the pane's toolbar show or hide the Rate,
Amplitude and Beat Error charts; the charts shown share the pane's
height, and at least one stays on. With nothing to draw (before the
first reading, or while no reading hears a watch) the pane says so in one
line in place of empty scales (#2183): no watch heard, no reading yet
covering a whole Average Over of the watch (a shorter one charts it), or
no figure yet for the charts turned on. A reading alone, between gaps,
is a dot. A pane too short for every chart draws
the first ones at a readable height and names the rest at its foot ("Beat
Error not shown: no room"), though the pane is kept tall enough for all
it shows where the panes around it have room to spare; the Distributions pane names them in a grey
chip under its first plot's title, what to do in the chip's hover. Each
reading keeps its colour across
the app (rate magenta, amplitude violet, beat error amber), so a second line
of the same reading is told apart by its dashes: amplitude from the ticks
dashes violet over blue and from the tocks violet over deep orange, and beat
error from the drop is a fainter dashed amber; the key and the box at the
pointer draw them the same way. Where a chart shows more readings than eight to a
pixel, the lines and their marks are solid instead: Tick's blue and Tock's deep
orange, under the average. The Amplitude and Beat Error charts
each carry the key to their own lines at their top right. Each chart labels its vertical scale at two marks or more,
in small text, however short the chart; a long time at the right end of
the time axis is left out rather than cut in half. The charts always
cover the whole take: to look at a stretch of it, zoom or pan them, or
use the strip with its overlays and masks. The charts stacked in the pane
share one time axis, the take's, from its start to its end (or now, while
listening), so 0:00 sits in the same place on each, whatever its first
reading. Under the Paper Strip lying across, they also share its gutter
and its width, so with Fit on a time sits at the same place on the strip
and on every chart. Wherever the pointer is on the
strip or a chart, a thin line marks that moment on all of them, and on the
strip a label gives its time from the start to the hundredth of a second
(such as 1:23.45). With the pointer
anywhere over a chart, a vertical line marks that moment on every chart,
and each chart's lane, the strip above its plot, reads every line's value
there. Their time axes move together:
the mouse wheel, a swipe or dragging pans time, never past the take's
start or its latest reading, Cmd or Ctrl and the wheel (or a pinch) zooms it
around the pointer, down to two seconds, and zoomed out to the whole take it shows the whole
session again; the
vertical scale fits the lines on its own. A double click fits the whole
session again and, while listening, follows new beats as they come in.
The pane's **Fit** switch, in its toolbar as on the Paper Strip, is on
while the charts show the whole session; a pan or a zoom turns it off,
and turning it on does what a double click does. A chart's lane holds
its name at the left, then, while the pointer is over a chart, the time
(in the lane of the chart under the pointer) and each line's value in its
colour beside its mark, to the decimals its card writes it to, then its
lines' key at the right, which is left out first where the lane is
narrow. Nothing covers the lines or the time labels, and the values clear
when the pointer leaves; the pane's "?" lists the controls. Clicking a moment shows it on the strip and in the
readings. The scale holds every value in view, so no point is drawn
off the chart. Beat error is charted as a
size, as on its card. Changing the averaging time or the
lift angle works every point out again, back to the start of the session.

**Distributions.** How the values of rate, amplitude and beat error spread
over the whole session, leaving out any masked stretch (mask a stretch
to narrow what they cover), one plot above the other in the one pane,
hidden at first. The hare, the swing and the seesaw in its
toolbar show or hide each reading's plot; at least one stays on. An average gives one number; these
show whether a watch keeps to one state or moves between two, such as a
high and a low amplitude. Rate, amplitude and beat error count either
the readings (**Values: Readings**, the default, averaged over Average
Over as on the charts and the strip) or each 2 seconds of beats (**2 s**,
the finest the engine measures them, with more scatter; none reaches
across a break or into a masked stretch). Neither counts a stretch no
reading hears a watch in, nor a take that reads whole as no watch and has no
three readings together that hear one: in a long take of the stand's noise,
one can pass by chance (#4294). Steadiness and Isochronism read alike.
**Show: Probability** (the default) is a normal probability plot, the
probability paper of flood-frequency analysis: each value against its rank,
on a vertical scale spaced in standard deviations and labelled in percent
(Hazen plotting positions). Values from one steady state fall along the
dashed straight line, drawn through the median with a slope from the
interquartile range; two states draw two straighter stretches joined by a
bend, or an S across the line. **Cumulative** draws the share of values at
or below each value on a plain scale. Neither keeps the time order, so the
strip and the charts show when a change happens. The scale leaves out the
most extreme 0.5% at each end so stray readings can't squeeze the rest
together. Each plot's title names its reading, and the position counted
when the take has positions; a facts box in the plot's top left gives
the count, the median, the middle 80%, the values off the scale when
there are any and the peaks when there is more than one; where the values
run under both top corners, it goes to a bottom corner they leave clear.
When one plot's box leaves the top left, every plot's box goes with it to
a corner they all leave clear; if there is none, that box moves alone.
The beat error's source is a grey chip under its title, with its caveats
in the chip's hover. The
statistics are in `timegrapher_core::histogram`, so the CLI and reports can
share them.

**Steadiness.** How the rate, the amplitude and the beat error (from the
unlock) each change over the session, from the same tests as
`timegrapher series` (see [series.md](series.md)). Each view is a pane of
its own, so two can sit side by side; their icons sit together under
**Analysis** in the icon bar (and in an Analysis menu under View), and
they start as hidden tabs beside the Tick Tock Profile. Above the plots
is the toolbar and nothing else: each plot has its series' title, and the
plots take the rest of the pane. **Info**, an "i" in a circle fixed at the
right of the toolbar just left of the **?**, opens the Info panel down the
right of that pane alone (300 pt, or a third of the pane if less; over the plots,
from the pane's top right corner, in a pane under 600 pt wide): what the
view shows, then for each series shown, under its coloured title, the
sentence `series` writes, saying what was detected (a cycle, two levels, a
step, a trend, correlation between readings, or none of these), with no
verdict word or colour, and the statistics: what was tested ("Tested on 179
10 s readings"), median, standard deviation, the scatter from one reading
to the next, the lag-1 correlation and Ljung–Box p-value, and the trend
and period when found; then how much of the session was tested. Its words
wrap, scroll and can be selected to copy. It opens and closes only when
clicked; each pane keeps its own, kept between runs. In a pane narrower
than 600 pt it opens over the plots, from the top right.
**Rate**, **Amplitude** and **Beat Error**, in each pane's toolbar, choose
which series that pane shows; at least one stays on.

Known phase jumps and position boundaries remain cuts in the derived
Steadiness log, including when separate visits to one position are joined.
Desktop rate readings do not bridge those cuts; the overall fit still combines the
pieces using their existing beat weights. Joining also keeps amplitude sides
and signed beat errors aligned with the renumbered beats. This preserves
supplied context; it does not detect new jumps or change the statistical tests.
Amplitude-window eligibility across internal cuts is unchanged. Where the
beat error's sign differs either side of a cut, its readings are drawn as
sizes, positive, as the tests beside them read them.

The views:
**Readings Over Time** (the readings in time order, with the stretches of
constant level the change finder found and, for two states, the two
levels dashed; scaled to the readings with lone wild ones left out; a key
in the plot's top right corner, as Charts' key, says after a dot in the
series' colour what a dot is and how many are drawn: "10 s readings
(179)" for the rate, "2 s windows (880)" for the amplitude and beat
error, measured every 2 s; on the take's own clock it shares the strip's
gutter and time axis, from 0:00 to the take's end, so its times line up
with the strip's; with a position marked, its time is time in that
position, its stretches joined end to end, and its axis says so, "Time in
DD"),
**Periods** (the period search's score at each period on a logarithmic
axis, with the 1% false-alarm line dashed, the calibre's wheels' periods
marked, and the strongest component labelled; **dB
Scale** in its toolbar draws the scores in decibels below the tallest,
0 dB at the top down to −30 dB, so a small peak beside a tall one still
shows), **Cycle**
(the readings folded at the cycle the tests found or, with none found, at
the turn of the longest wheel that fits: every cycle as dots,
coloured by when it came on the time colour map, purple for the first to
yellow for the last, so slow wander shows as a run of colour; a box round the middle half
of each phase's readings, for a phase with at least four; the median shape
as a line; and a note giving the cycle's size, free of the line's noise,
beside the boxes' median height), **Autocorrelation** (with the ±1.96/√n band
dashed, the repeat marked and the Ljung–Box p-value), **Allan Deviation**
(log-log, against the dashed line independent readings follow, named
where it ends, with the averaging time of least scatter labelled, to the
second; times on fewer differences than core's `ALLAN_JUDGED_DIFFERENCES` (8) hollow, their
line faint, noted once "hollow: too few differences to judge" beside the
first. Each of the three sits on a plate in the nearest place that neither
line crosses, clear of the others, joined to its point by a short leader
that crosses no line; the dashed line's name stands by the line's end, or
further back along it where the end has no room; where no place is clear,
and for the hollow note on a short plot, it is its point's hover),
**CUSUM** (with the ±1.36 lines dashed and the largest excursion
labelled) and **FFT** (the plain amplitude spectrum of each series, like
Witschi's: the size of the sine wave at each period, log-log, in the
series' own units, the rate's as the swing peak to peak it makes in 10 s
rate readings, in s/d, from 20 s up, worked out from the beat timing's
spectrum (a timing sine of *a* ms at period *P* swings the rate by
2·*a*·2π/*P*·86.4 s/d, of which a 10 s reading, read from its
two halves, keeps (sin *x*/*x*)², *x* = π·10/(2·*P*)); **Timing** in its toolbar draws rate as the beat timing's own
spectrum, in ms, at every period; the wheels' periods are marked and the
tallest peak labelled: the highest point above both its neighbours, so a
spectrum still climbing at either end of its axis, as the rate's slow
wander builds up in the timing at the longest periods, labels its own
peak rather than the end, and none when it has no peak), **STFT Map** and
**Wavelet Map** (each series' size at each period, up on a log axis with
the longest at the top, and time of the session, across, from core's
time-frequency maps: the STFT from the amplitude spectrum of each 20
minutes of readings stepped 5 minutes, the rate's of the beat timing in
ms, and the wavelet map from a synchrosqueezed wavelet transform, with
each unbroken stretch read alone; coloured in viridis from dark purple
for the smallest size to yellow for the size 99.5% of the cells read stay
under and above; a cell nothing was read for, such as a window with a
reading missing or a stretch's ends the wavelet can't reach, is left
empty and shown as "not read" in the key under the map, which is titled
with what the colour measures and its unit (**Timing Swing (ms)** for the
rate's map, the timing's swing at each period, not a rate in s/d;
**Amplitude Swing (°)**; **Beat Error Swing (ms)**); the wheels' turns are
dotted across it and named a word to a line (**Fourth Wheel**, **Escape
Wheel**) in a narrow lane right of the map, each level with its line, sliding
apart where two would touch, with the full name and period on the
pointer; where the pane is too short for every name, some are left out, a
mesh's before a wheel's, and the pointer on the line still gives it; **dB Scale** in the toolbar
colours the sizes in decibels below the brightest, over the map's own
range up to 300 to 1, so the key reads from 0 dB down to at most about
−50 dB (a swing is a size, so twenty times its log), titled in dB, with
the size 0 dB stands for in the swing's unit at its top end; the pointer
over a cell shows its size with its unit, its period and its time, as
"Timing Swing 1.8 ms · period 12 s · at 3:20"; the two maps show **one map at a time**, Rate first, picked with the Rate, Amplitude and Beat Error icons joined into one three-part control, so the map has the pane, and they share the choice, so switching between them keeps the same map). In Periods and FFT each wheel's
period is a bold dotted line and half of it, twice a turn as an off-centre wheel
shows, a fainter dotted line marked ×2; where the calibre's tooth and leaf
counts give it, each pinion's mesh (the time one tooth of the wheel
driving it takes to engage, drive and leave, from core's
`Catalog::meshes`, #1472) is a faint, loosely dashed line named
"Fourth Pinion Mesh" under the plot, or one word to a line in the lane
beside a map, unless a wheel or a ×2 already marks that period. Its hover gives core's words: "Fourth Pinion
Mesh: 6.67 s, the time one tooth of the third wheel takes to pass through
the fourth pinion's leaves."; the grid behind is pale. The
wheels' lines are grey and dotted, and named, so they never
read as the grid or a reading. With no calibre picked, or none of its
wheels known, one minute and one hour are marked in grey instead, periods
alone named after no wheel. **Wheel Periods**, in the toolbars of
Periods, FFT, STFT Map and Wavelet Map, shows or hides these marks in
that pane only; it starts on. **Mesh**, beside it (#1764), shows or
hides the meshes in that pane only, and starts on too; with Wheel
Periods off each mesh is marked under its own name and no minute or hour
is marked. Each map's **dB Scale** is its own too. A marked point (the period found, the lag the readings repeat
at, the tallest peak) keeps its dot on the trace, and its note sits in
the nearest clear space the trace doesn't cross, above right first, on a
plate with a thin leader to the dot; it keeps its place until the trace
crosses it, and the plot keeps a row clear above its highest point so
there is always room. On a short plot, or with nowhere clear, the note is
the dot's hover. The tests need 5 minutes
of beats. They run over the whole session in the background, again every
minute while it grows; for a recording they cover the whole file once
it is opened. Rows stack and fill the pane when it is
tall enough, sit side by side when it is wide and short, and scroll
otherwise. A line at the top says in plain words what the view
shows. The plots don't pan or zoom, and only the two maps show values under the
pointer.

**Remembered settings.** The app keeps its views between runs: the strip's
direction, width and length and what is drawn over it, the profile's
layout, scale and Time From, the panes shown and their arrangement,
whether the Readings show, the distribution settings, the averaging time,
folded groups in the Watches view, the appearance, Keep Awake, Stop
With No Beat and its minutes, Listen When the App Opens, the command Run After Saving a Take runs, and whether the microphone has been set up, the last
microphone (used again when it is plugged in) and the window's size and
place. Nothing about the watch is kept: the lift angle, beat rate and
position start fresh, since the next watch on the pickup may differ.
**Reset Panes** puts the panes back as they started.
Going back to v1.2 keeps the settings v1.2 knows, on its starting panes,
and coming up again brings back the rest, with what was changed in v1.2
(#3800).
The settings are kept in `settings.json` in the timegrapher settings folder
(below), written beside itself and moved into place, so a save on a full
disk leaves the last ones whole; `app.ron`, the window library's own file,
which can be left cut short there, holds a second copy and the window's
size and place. `settings.json` is the one read, with what v1.2 changed in
`app.ron` over it where v1.2 ran last; `app.ron` is read where a full disk
took that and refused `settings.json`, or where `settings.json` could be
neither read nor moved aside as the app opened. A settings file that can't be read is kept beside it as
"settings unread" (or "app unread") and the time, never written over, as is
one the app couldn't open last time and now can, where the settings kept
since differ (#4292), and
**Your settings couldn't be read** says so as the app opens, before Set Up
the Microphone asks (#4001). They are written at Quit, about every 30 s
while the window is drawn, and at once when the Watches folder or the
stations change or Settings closes (#4036). While `settings.json` can't be
written, the status bar says **Settings Not Saved…**, and why once clicked,
until a save works (#4057).
Average Over, Settle, Each Position, the Current Position card's 6 | 10,
and the Positions Test's and the Power Reserve's positions are each tab's
own while the app runs. The settings keep one of each, the last set on any
tab, and a new tab and the next start begin with them (#4492).
With the app open twice, each copy saves only what was changed in it,
over what the other has saved since: of two changes to one setting, the
last saved wins, and nothing else goes. Each switch is a setting of its
own, also one microphone's whine filter or one pane's Info, and so is each
calibre in the short list; a bench's layout of panes is one setting. The
stations are kept one by one the same way, but where one was removed, both
copies added some, or both gave one microphone or stand to different
stations (#4507), the list saved last wins. Of the two map panes' Rate,
Amplitude and Beat Error, one choice, the last picked wins. A copy shows
what the other changed once it is opened again (#4027), and custom calibres
as its window is come back to, or, where a field is being typed in, as
its change is made (#4506).

**Log and crash records.** The app writes a log, `logs/timegrapher.log`, in
the timegrapher settings folder (`~/.config/timegrapher` on Linux,
`~/Library/Application Support/timegrapher` on macOS,
`%APPDATA%\timegrapher` on Windows; the folder that holds `clocks.json`),
where `timegrapher report` collects it: the version, the microphone
opened, level changes, beat lock gained and lost, position changes and
every message the app shows. It is kept under 1 MB, with the two files
before it. If the app panics it also writes `crash-<time>.txt` there with
the message, where it happened and the last 200 log lines, and the next
start shows **Crashed Last Time…** in the status bar, which opens
**Part of the app crashed last time. Make a report?** with **Make a Report…** (copies the record and opens a new GitHub
issue to paste it into), **Show the Record** and **Dismiss**. The record
shown and copied has the home folder, user name and computer's name taken
out (#3411), and the watches, folders and files it names (#3645,
[reports.md](reports.md)), as a report's logs do; the file keeps them, but
for the watches' names, which the app never writes. Nothing is sent
anywhere by the app itself.

**If the window can't open.** The window draws with OpenGL 2.0 or newer.
Where the graphics can't (a virtual machine or remote desktop without 3D
graphics, a missing graphics driver), the app tries again with wgpu, which
uses Direct3D 12 on Windows (including Windows' own software renderer),
Metal on macOS and Vulkan on Linux. The log records what the window drew
with. If neither opens a window, or the window closes before drawing
anything, the app says why in the log and, on Windows and macOS, in a
message box, and exits with an error. An error that ends the window after it
has drawn is reported the same way.

**User Guide.** **User Guide** in the Help menu opens the manual
([docs/user-guide](../user-guide/README.md)) in the browser. Each download
carries it as pages, and the app carries its own copy: inside the app on
macOS (Contents/Resources/Documentation), in the folder beside
`Open Timegrapher.exe` on Windows, and on Linux in the folder beside the AppImage,
else inside the AppImage. A build with no copy (one run from the source
tree) opens the manual on GitHub.

**Report a Problem.** **Report a Problem…** in the Help menu
makes the same zip as `timegrapher report` (see [reports.md](reports.md)) to
attach to a GitHub issue. Choose what kind of problem it is (Bug, Reading,
Setup or Idea) and say what happened. **Include the Sound** adds up to five
minutes of the sound, cut without changing a sample: the last five minutes of
a live session (the app keeps the session's sound as it goes), or five
minutes of the recording open, chosen with **Ends At**. Drag the handles on
the waveform to keep only the part that shows the problem, and **Play** it.
**Save Report…** is offered once you tick that you listened and the sound
holds nothing private, such as voices; ticking the CC0 box offers it to the
public test corpus. The zip holds the excerpt and `analyze --json` of it
(which `report --replay` runs again), the app's readings and settings in
`results/app.json`, the log and crash records from the last week and the
stored clock corrections, with the home folder, user name, host name and
the watches' names removed. Saving opens the zip's folder and the matching GitHub form; the app
sends nothing itself. While **Move Watches…** moves the folder a take is in,
the window reads none of its sound and says so where the waveform goes (a
waveform already shown stays); once the move ends, the window reads and saves
the take where it went (#2763, #2764).

**Appearance.** In Settings, under General: Auto follows the desktop's
light or dark setting; Light and Dark override it.

**Listing the inputs.** Listing the inputs opens none of them, as opening
one may silence another station's microphone (#4530), but the sound system can take seconds to answer. So the
app lists them only when a microphone menu opens, **Rescan** in it is
picked, Add Station is pressed, listening starts, or a station's card opens a USB microphone whose
name on Linux may be another's now (#4116); until then the menu names the microphone kept from
last time, or System Default. Analysing a recording never touches an
input. Once the microphone is set up, the app starts listening as it
opens (see Sessions, below), unless Listen When the App Opens is off.

**Level meter.** In Settings under Stations, and on the Set Up the
Microphone sheet, while listening to a microphone: a bar to
the loudest sample of the last half second, grey, over a grey band between
plain reference marks at −10 and −6 dBFS, and the peak in
dBFS beside it ("peak −14 dBFS", with ", clipping" while it clips).

**Status bar.** First what the strip shows: the take's name (Quick
Listen, New Take, or the name of the recording or saved take), its watch
(No watch for Quick Listen, No watch picked for a recording or saved
take with none) and its state
(Not Started, Listening, Stopped, Opening or Opened), such as "Quick
Listen · No watch · Listening", "New Take · Pepsi · Not Started", "Run-down of Morning Check · Opened" or
"w.wav · No watch picked · Opened". Then, while listening, the input;
the signal, "signal 12.4×" ("signal —" before there is one; it stays
through a settle, as it is the sound's own, #2007; rounded down to 0.1×,
as `doctor` shows it, #2358), how far the typical
beat's peak stands above the typical level between beats (noise alone
reads under 4×, and listening counts beats only from sound at 4× or
more, unless they clip, #2545). It measures
loudness, not the shape of the tick, so hum, knocks or a holder that
smears the sound aren't caught by it. Then how much sound the session
holds and whether it is saved, and the latest message. It repeats
nothing the cards show. On the right are its notices, one short word
each for what needs you: an error, behind a red failure icon; **Settings Not Saved…** while they
can't be; **Crashed Last Time…**
after a crash; **Unsaved Take Found…** for sound kept from an earlier
session; **Open Timegrapher 0.2.0 Available…**. A click opens the whole
message over the window with its buttons. Nothing ever appears above the
readings, so the window never moves under the pointer.

**Updates.** With **Check for Updates at Start** on (in Settings, under
General; on unless switched off), the app asks GitHub once at start, on a
background thread, whether a newer release is published
(`timegrapher_core::update::check`). If one is, the status bar says
**Open Timegrapher 0.2.0 Available…**, which opens **Download**, which opens the
release's page in the browser. Nothing installs itself. At start, a
failed check or an up-to-date version says nothing. **Check for
Updates…** in the Help menu makes the same check and always says what it
found: the notice, "up to date", or why it couldn't check ("no release has
been published yet"). The request carries no account or identifier.

## Settings

**The Settings window.** Edit > Settings… (Ctrl+, or Cmd+,) or the gear at
the end of the pane icons opens it over the app (#3240). It fills the
window as Set Up does, less the same room at its edges (`theme::inset`:
32 points from 1400 wide, 14 from 900, 10 below). Its header has
**Settings** at the left (left out below 900 wide), the five pages as one
segmented control in the middle, **General**, **Stations**,
**Calibres**, **Test Plans** and **Reports**, each with its icon from 900
wide, and the page's "?" and **Done** at the
right. Settings opens at the page left last; a page kept as Microphone or
Quartz Correction opens Stations, one kept as Watches Folder opens
General. Each page is in groups: a group's title (19 points) above a
rounded panel, its rows apart by hairlines, each row's name (15 points) at
the left with a one-line caption (13 points) under it and its control at
the right of the same row. A message about a setting (Keep Awake refused,
an input's level that can't be set, the microphone reporting its automatic
gain otherwise) takes that row's caption, with its warning mark. A caption
or message is shown whole, wrapping, never cut with "…" (#2965). A page
taller than the window scrolls inside it.
**Reports** (`app/report_cards.rs`, #1866) is a grid of cards at least 440
points wide: **Your Shop**, a card per report, then the **New Report** tile.
Your Shop has the logo (a PNG or JPEG, copied beside the settings; it must
be one the app can read), name, address, phone, email, website, footer text
and paper (Letter or A4, by the computer's region until one is picked):
printed on every page of every report, an empty one left out. A report's
card has its name (changed in place, refused if another report has it), how
many pages it makes, a small page drawn by core from the parts a report is
drawn from (`watch_report::example`, of an example watch), **Fields, Notes
and Photos** with what is ticked and **Choose…**, the switches **Table of
Positions** and **Differences Between Positions**, **Pages for Each Take**
(**None**, **Results** or **Everything**), **Duplicate**, and
**Delete Report…** (asking first; greyed on the last report). The reports it
starts with are Summary, with no such pages, Standard, with Results, and
Full, with Everything. Choose… lists
the fields every watch has, then the watch's **Notes** and
**Photos**, then the take's **Note** and **Photos**; a new report starts with Customer and
the take's Note ticked, and a field added to a watch later starts unticked.
What is ticked prints where it is filled in. A field removed from every
watch leaves the list, the card and the report, and has its tick again
once it is added back. A caveat on the readings
prints whatever is off: with the table off, the reason a position is
missing goes under About the Readings. With Results the take has a page
(core `watch_report/take_page.rs`) after the first: the averages, the rate of
each 10 s and the amplitude of each 2 s window its readings are taken from
(`session_doc::over_time`), on the take's time and broken at every gap, the
largest difference in rate within the horizontal and within the vertical
positions, and the table and the differences where the first page hasn't
them. A Power Reserve Test's page (core `watch_report/reserve_page.rs`) has the
run's length, the amplitude of its first hour and of the hour 24 h after the full wind, each
hour's rate and amplitude on the pane's scales with outliers hidden
(`power_reserve::chart_scale`) and its temperature (`power_reserve::warmth`),
then the run's words. A Complication Test's (core `watch_report/complication_page.rs`) has
On less Off for each figure (`complication::TakeResults`) and its finding in words,
the same two charts as any take with Off, On and Off named over them, and a table
of the stretches' figures (`complication::figures_of`). With Everything those
pages go on (core `watch_report/everything_page.rs`) with what
`session_doc::tested` finds in each position with 5 minutes of heard beats
(`joined::MIN_S`), its recordings read as one as `timegrapher series` reads
them: each series' sentence and its readings' median and spread, the rate at
each 2° of amplitude or why there is none, and the period search's cycles
with their wheels. A shorter position says how long it was heard. A run the
stand turned is tested whole, its isochronism in each position. The take's
sound is opened once more for it. Photos, the watch's and then the take's, come after everything. Every change is kept at once in
`reports.json` beside the settings, by the field's name, never its value;
one that can't be read is said so on the page, left as it was, and no
report is made until it can. What a newer version of the app has added to the
file stays in it, and a report with such a part says so under its name and
prints the rest.
**General** is in two columns from 1600 wide (Appearance and Position
Names at the left, wide enough for four Position Names tiles where the
right column keeps 600 points), one below, at most 1000 points wide and centred. **Appearance** is three tiles, **Auto**,
**Light** and **Dark**, each the app in miniature painted with that
theme's own colours (Auto split corner to corner, light over dark); a
click picks one, ringed in the accent colour. **Position Names** is four
tiles, each the Current Position card showing the watch crown up in that
naming ("Crown Up", "3 Up", "9 Down", "Pendant Up"), as many across as
fit with the card at its own width, never squeezed: four (at 2560 wide),
two (in the left column at 1600 wide) or one; saved takes keep their codes whichever is picked.
**Listening**, with
**Listen When the App Opens**, on unless switched off, **Keep
Awake**, and **Stop With No Beat** (#1934: a switch, on unless switched
off, and a minutes box, 10 unless set, from 10 to 60, dimmed while the
switch is off; core `power_reserve::NO_BEAT_STOP_MIN`). With it on, a take
listening to the microphone stops by itself, exactly as Stop does, once no
beat has been heard for that many minutes since the last
(`power_reserve::Heard::stopped_after`, the Power Reserve Test's own rule,
its beats read at one held rate), never before a first beat; the silence
stays at the end of the take, and the status bar says "Stopped listening.
No beat heard since 4 Dec 22:42." (`power_reserve::no_beat_stop_text`). A
file opened or played through, a take that runs a Positions, Poise or
Complication Test and a Power Reserve Test are never stopped this way;
the tests keep their own rules. A change applies at once, during a take
too; **Headphones**, with **Output** and **Volume** (one choice for the
app: only the station on show is heard, and switching tab moves the
hearing to the station now shown; on Linux an output on a USB sound card is
kept by its USB port, as a microphone is, #4170, and moved to another port
is found by its card's name, unless another card was listed with it that can
have that name); **Watches Folder** (below); **Fields on Every Watch**
(below); **More**,
with Check for Updates at Start and **Run After Saving a Take** (a command
of the user's own, empty unless set, run through the system's shell, `sh` or
`cmd`, each time a save of a take is written with listening stopped: a
Stop, Save…, Save As… or Save Again, not the saves of a take written into
its folder as it goes; the take's folder is its last argument, quoted, and
is in `TIMEGRAPHER_TAKE`; the app doesn't wait for it and logs what it
exits with, a failure included, only there, and it may outlive the app; on
Windows, read the folder from `%TIMEGRAPHER_TAKE%` where its name may hold
`%`, which `cmd` expands even in quotes). **Stations** (#1862, #3030; Microphone
before it held several, and a page kept as Microphone opens here): a
station is one microphone and the watch on it. A card for each station
(#3240), in a grid of as many columns as fit 440 points each, at most
three (three at 2560 wide, two at 1000, one at 800), then the **Add
Station** tile in the next free cell. A card's header is tinted in the
station's colour: its icon (a mic stand with servos once a servo stand
is paired, else a cradle mic; not a button, its hover says which), its
name to edit ("Station 1" until changed; empty, the station is called by
its number) with a pencil 6 points after its text, which selects the
whole name to type over and hides while the name is edited (a name too
long for the header ends in "…", whole in its hover), "Listening"
(its tab listens), "● Listening for Settings" (below) or "Not listening"
(the reason its microphone didn't open in the hover), its seven colour
dots (under the name on a card below 540 points wide), and a **headphones
button** (#3341), 32 points square, at the right end, centred on the title
bar (#3529). One card is **selected** (#3258): opening
Stations selects the card of the station whose tab is on show (on a
take's own tab, the first station's), and a click anywhere on a card,
its controls too, selects it. No card has an outline for it: the
selected card's headphones button is lit, white on the accent, while the
headphones are on ("You hear this station's microphone. Click to
stop.", a click stopping them, as the Listen card's headphones button
does); every other is in the text colour ("Click to hear this station's microphone in
the headphones.", a click selecting that card and turning the
headphones on); dim, "Choose this station's microphone first", on a
station with none. While Stations is open the headphones play the
selected card's microphone: its bench's sound while its station listens,
else its card's own listen. Nothing is recorded or kept. Done, or
another page, gives them back to the tab on show's microphone. Then its
parts, apart by hairlines:
**Microphone** (the menu across the card for every device, **Show Every
Input** and **Rescan** its last items, a name too long for it cut in the middle with "…" so its
end shows, whole in its hover and in the menu; a microphone another
station has is greyed, its hover naming that station, so one microphone
serves one station; a microphone a station keeps that the menu doesn't
offer is still named: by name and id when it is listed only under Show
Every Input, else "(not connected)" after it once the inputs are listed,
and never by its USB port: until then by the card in that port, or "The
Microphone Kept" with none in it (#4066), kept
while no other microphone is free (#3456); while another stands in for it,
the menu names that one, and the station's own is still kept, greyed for
the other stations, and used again when it is back (#4046);
a USB microphone on Linux goes by the port it was in when last listed,
even unplugged since, and never by a name its twin may have now (#4116);
its caption warns "Its own microphone isn't connected. This one stands in.",
or, for one kept by a name two may have, that it may be the wrong one, until
one is picked in the menu;
an input that won't open, or stops, says its cause in one line, as
core words it (`capture::error_cause`: "This microphone isn't
connected.", "This input is busy or missing.", "The computer fell behind reading this input.", "The sound
card refused this input.", …; else "Can't open the input." or "Input
stopped."), the whole message in its hover),
**Level** (below), **Stand** (a paired stand is
drawn at rest at the left of its row, 92 points, 150 in a card 700 wide or more) (#3030; directions, poses and angles in the words of
[stand-vocabulary.md](stand-vocabulary.md): a menu of the motorised stands found, **No Stand**
first, its hover saying which controller and bus IDs; a stand serves
one station, so a paired stand goes by its station (#3260, core
`stand::pairing::called`): the station's own is "This station's stand"
("This station's stand (not connected)" when its controller isn't
plugged in), one another station has is greyed and named by that
station ("Station 1's stand"), and only a stand no station has is
named "Stand A", "Stand B" in the order of their controllers and
servos; Set Up and its messages name the stand by its station too
("Station 1's stand is outside its limits."), and nothing renames a
stand; then **Set
Up…**, which opens the Set Up sheet for the station's stand (Set Up a
stand, below), greyed while it can't open, its hover saying why. Set Up… on a station that listens holds its stand as the E-STOP does
while the take goes on (#3348): the threads with its port open lend it
first; nothing heard from the click to the end of the settle after the
resume counts; as Set Up closes, the stand is opened afresh, turns back
to where the take is held, settles, and its test goes on, measuring the
position held part way again in full if Set Up changed the stand's
kept set-up (Norm 258). That holds for a Quick Listen
and a test in one position too, whose stand isn't open: it is
opened to turn back to the card's position before anything counts, and
if it can't get there, listening stops, with the test, and the
status bar says why (#3625). Where Set Up moved the stand and left it not
set up, only a test stops: a Quick Listen goes on masked, its position
"Not known" until a pick (#3657). A Set Up closed
having sent no servo a move and kept nothing turns nothing back: what
listens goes on, and the status bar says so where the stand isn't set up
or isn't connected. The caption
says "Not set up yet.", "Set up.", or "Not connected:" and
the controller and bus IDs. A station keeps
its stand by its controller's USB serial number, or its port where the
board reports none, and its two servos' bus IDs, so a board with a
serial number keeps its station
in another USB port), **Reduce USB Whine**, kept for that station's
microphone (greyed until one is chosen), its caption "Lowers a USB
stand's 1 kHz whine." and when it is heard and read in its hover, its
beat, live (#3247: the station's Tick profile in dB from its peak, to
−60 dB, read by core's live engine through Reduce USB Whine as it is
now, `station_scope::Scope::tick_db`; the card's width and a quarter of
it tall, so never under 96 points on a card at its least width; the unlock the engine
read on it marked as the Tick Tock Profile marks it, a thin line named
"Unlock"; none on a card with no microphone chosen; with no beat found,
a dashed box saying "Put a ticking watch on this microphone to see its
beat."; under the beat, room kept for two lines, one line in core's words
(`station_scope::whine_words`) that names the whine only where the filter
read it: switched off, "Its beat, live. A USB whine would show as ripples
before the unlock." ("… along the floor." with no unlock found); switched
on, "Finding the whine · 10 s" led by a ring that fills, counting down
over `whine::BLOCK_S` of sound, then "✓ Whine reduced. Its beat, live,
without it." or "No whine found on this input. Its beat, live.",
until the switch changes; turned off, the beat as it came shows at once,
read again from the last 8 s of sound), and **Clock** (below). **Listening
for Settings** (#3247): while the Stations page is open, each station
with a microphone chosen listens on it for its card: its Level and its
beat. Nothing else is opened, so an input no station has chosen, such as
a paired phone, is never listened to. A station whose tab listens shows
its tab's own sound, its whine switch changing the beat and the
headphones, not that take's readings; any other opens its microphone
with no take and keeps nothing. Leaving the page, closing Settings or
Find listening lets them go. **Heard**: when a station's microphone is
tapped (a block's peak 6 dB or more over the median of the last 2 s of
peaks, each the loudest of half a second, and −30 dBFS or louder; core
`station_scope::TapWatch`), its card gets a 3 point ring in the
station's colour, inside its edge (the only outline a card has) and a "Heard" tag beside its name, white on that
colour, for 1.5 s of sound, so tapping a microphone shows which station
it is. **Remove
Station**, at the bottom right while there are two stations or more,
forgets its name and microphone choice, closes its tab (asking first, as
above, where the tab is listening, runs a test plan or holds sound not
saved) and touches
nothing saved. A Power Reserve Test there with Analysis Only ends as Stop
Test ends it, its analysis kept in its watch or in Unsorted Takes, and where
that can't be written the station stays until it is (#3896): pressed again,
it says the analysis hasn't been saved, and **Save** tries that again. The **Add Station** tile adds a station named "Station N" by the first
number no station is shown as, on the first microphone listed that no station
has, none when every one is taken. On Linux the system default may be the
microphone another station has, so a station beside others is given it only
where no microphone is listed by name (#4370). With several stations, one
with no microphone picked doesn't listen: Listen is greyed, its hover
saying where to pick one (#4376). Under it,
**Find Stands** opens the pairing screen (Pairing stands, below). Until a
stand is found or a station keeps one, no Stand row shows. Each station listens in
its own bench's tab (see The screen), and every station's Microphone
caption is "The input the watch sits on.". Each station keeps its own name, microphone and whether
its microphone is set up (Set Up the Microphone, below); Automatic Gain,
Reduce USB Whine and the kept clocks stay kept by input, so they follow
a microphone to whichever station has it. On Linux the first two are kept by
its USB port (#4144), and go with a station's microphone to another. Settings kept before Stations
make Station 1 from the microphone and its set-up as kept, and the
first station is still written there for those builds; the list of
stations is written beside it unless there is one station alone, called
by its number and with no stand. A card's **Level** is its own
microphone's, whichever tab is on show: its meter, 16 points high from
−60 to 0 dBFS with the shaded band, and the latest peak at the right
("–" while the station isn't listening); then **Input Level** for that
station's microphone, read and set for that device, and **Automatic
Gain** with its warning where the input has it. A station with no tab
has its microphone's level read on its own. A card's **Clock** is its
microphone's kept clock as a row with Forget (see True Clock), or, while
it listens, the clock as it is timed, with Keep once offered. Under the
grid, "Kept clocks of 2 other microphones ›" opens the rows of clocks
kept for microphones no station has, each with Forget. **Calibres** (Manage Calibres, below). It
opens at the page it was last left on, kept with the app's settings across
restarts. **Done**, at the top right, or a click outside closes it. What belongs to
the take on show (its calibre, lift angle, beat rate, position and
Average Over) stays on the readings' cards, beside what it sets.

**Pairing stands.** The pairing screen (#3220) pairs each servo stand with
the microphone on it. The app lists the ports every 2 s, opening none, and
opens the screen for each controller no station keeps, and for a kept pair
whose microphone may be a twin's, until it is closed once. That holds across
starts (`stands_asked` in the settings; a board with no serial number is
known by its USB port), but a microphone's name found in another USB port is
asked about again. The pair stays in doubt on its station's card. For a
kept stand whose board may be a twin's it opens at each launch, and each
time a controller is plugged in, until the pair is checked. **Find
Stands**, in Settings › Stations, opens it at any time. It then opens each
controller and asks which servos answer, and lists the sound inputs every
2 s, both off the screen's thread, and moves nothing. Its title says
"Looking for stands…", "Stand to pair",
"2 stands to pair", "Every stand plugged in is paired", "Couldn't look for
every stand" (a controller's port couldn't be opened) or "No stand found",
with why for each controller that gave no stand. Closing it once it has
looked doesn't count for a controller whose port couldn't be opened: that
one is asked about again at the next start.

Each stand has a tile with its drawing and its state. With one stand and
one free microphone the two are paired on the tile at once, with no move.
Otherwise the screen asks "Find which microphone hears each stand?", and
**Find Pairs** turns each stand a few degrees and back four times, one
stand after another, while every free microphone listens: a station's that
has no stand and isn't timing a watch, that of a stand being checked, and
each one offered that no station has. A Quick Listen stops first; a watch's take goes on. In a
window 1400 points wide or more a strip shows each microphone's level. No
station starts to listen until Find Pairs ends. With none free, Find Pairs is greyed: "No
free microphone to listen on. Plug one in, or stop a watch's take."

Core decides (`stand::find`): the microphone that hears the moves loudest
by a clear margin, set from each microphone's own quiet. Each is heard for
4 s before the first move and 2 s after the last, never more
(`stand::find_run::QUIET_BEFORE_S`, `QUIET_AFTER_S`), so the margin comes
from the same quiet each time. The figures go to the log. A tile goes from
"Not paired yet." through "Waiting", "Wiggling…" and "Wiggled" to the
station and microphone that heard it, "Couldn't tell" (also when two
stands are heard loudest on one microphone), or why the stand or a
microphone failed. The last two offer **Wiggle Again** and **Pick by
Hand**, which keeps the stands heard and opens Settings › Stations. A
microphone that sends nothing is left out, and the tile says so. A stand
the app can't tell from a twin's is marked **Check**; where its station is
timing a watch it offers **Stop and Find**.

"1 of 2 paired" counts at the foot. **Pair Only** keeps each stand heard
with its station, and a microphone no station has gets a new one. **Pair
and Set Up** then runs Set Up for each new pair in turn. **Not Now**
closes the screen. The
E-STOP ends Find Pairs: "The E-STOP stopped Find Pairs."

**Set Up a stand.** Set Up… on a station's Stand row (#3030; every
direction, pose and angle in the words of
[stand-vocabulary.md](stand-vocabulary.md)) opens Set Up over the whole
window (#3219, Hugh 189's spec), inset 32 points, 14 at 1000 wide and 10
at 800. Its header says **Set Up** and the station's name, the steps
across the middle, **1 Which Motor · 2 Match · 3 Try It**, those done and the one under way in the accent, those to
come light grey ("Step 2 of 3" below 900 points wide), and **Close** at
the top right. Its thread opens the stand's controller at once and holds
it until Set Up closes, when the servos' torque goes off where the stand
is; every move is core's (`stand::setup`), the servos move only under
power, and no text asks anyone to turn a servo or the head by hand (Norm
201 on #3099). **Which Motor** moves one servo out and back, and again
every few seconds until a picture is picked: "This stand moved one motor
out and back. Which did it look like?" ("Now the other motor moved…" for
the second) over four drawings of the stand sharing the width (two rows
of two below 900 points), each swinging out and back over a second from
each move's start, the way it names (**Turned clockwise**, **Turned
anticlockwise**, **Clamp came toward you**, **Clamp went away from
you**). A tap gives that servo its role and direction; the second servo
then moves, with only its role's two pictures. Under them, **Nothing
Moved** (says to check the controller cable, the tilt cable and the
controller's power) and **Move It Again**. A stand with no answers of its own yet, on the same
bus IDs as one already set up, starts at Match with its motors copied, naming the station whose stand
it is ("Motors copied from Station 2.")
and **Ask me instead** to go back to Which Motor. **Match** draws the
reference stand at 6 Down (in the user's Position Names setting), to scale
from the dimensioned model on #3030, with the rotation-to-tilt lead in
one fixed green shape between its two ports (out of the top of the tilt
servo and arching over to the rotation servo's top and down its back, as
on the owner's stand, #3216), as big as the window lets it be beside a
side column 520 points wide at 1400 and over, 280 below (under 900, the
words go under the drawing). The view turns with a drag and back on a
double-click. The column says "Make your stand look like this", with
three points to look at (silver tube upright; dial toward you, 12 at the
top; tilt cable not wrapped round anything), the jog pad, and **It Looks
Like This**. Nothing is drawn on the drawing. Reaching Match on a stand
whose position the app knows (set up, said to match its drawing since the
app last lost track of it, and nothing kept in this Set Up yet), Set Up
first turns it to 6 Down by the move a test's turn makes (core
`SetUp::turn_to_drawing`, #3357): the column says "Turning to 6 Down…" and
**It Looks Like This** is greyed until it arrives, so a stand a take left
elsewhere isn't kept as its zeros there. During a take the turn is under
Set Up's hold, masked. Any other stand is matched by eye as before. The jog pad (#3308), the
same wherever Set Up jogs (Match, a stand outside its limits):
"Turn on its dial" with **Anticlockwise** and **Clockwise**, "Tilt the
clamp" with **Clamp Away From You** and **Clamp Toward You**, a **Step** picker `0.1° | 1° |
10°` (1° until one is picked; kept while the app runs), and "Tap to move a
step, hold to keep moving. Keys: ← → turn, ↑ ↓ tilt, Space stops." A tap moves the
step; a hold keeps moving at 10°/s until let go (← and → the rotation, ↑
and ↓ the tilt). What a tap asks for and the servo doesn't turn (a 0.1°
tap is about one count, and a servo can stop a count short) carries into
the next tap the same way and size, at most 1° (as a held tick); an overshoot from rounding to the count is paid back, up to half a count, so ten 0.1° taps turn
1° (Norm 253 on #3308 and #3319). Under the drawing: "For a
perfect match, lay a phone level on the cradle." It Looks Like This keeps
where both servos are as their 0°, recentres each so its encoder seam
lies where the reference limits want it (the rotation's at +191.25°,
11.25° past 12 down, the nearest poise stop; the tilt's at 180°), and moves back
to 0°. Stopped between its recentrings, a servo's seam can lie inside its
limits: the stand then isn't set up until Match has finished, so no plan
starts on it (#3571). Jogs never
cross a seam (one that would is refused and moves nothing, plan #3198),
so one reading of each servo gives its angle and no turn is counted.
**Try It** turns the stand to 4:30 down, tilts the clamp 45° toward you,
then brings it back to 6 Down, the drawing following the stand with a
caption for each move; then "Did your stand move the same way?": **Yes,
the Same Way** keeps the reference limits (rotation −163.75° to
+186.25°, tilt ±95°), puts each servo's seam in the middle of its gap
and closes Set Up, the station card saying "Set up." under its Stand
row; **No** turns the
servos' torque off and goes back to Which Motor. After the E-STOP, Set Up
starts no move by itself (Which Motor's next move, the turn to 6 Down,
Try It's moves) until the person moves the stand: a tap or hold, a
picture tapped, **Move It Again** or **It Looks Like This** (#3389). Until
then Which Motor reads "The E-STOP stopped the moves. Click Move It Again,
then watch the real stand from the front." (Hugh 211 on #3386). Each servo's limits
span less than a full turn, leaving a gap of at least 10°
(`MIN_GAP_DEG`), because the app reads one turn of the encoder.
Yes leaves the stand at 6 Down, so unless the station listens (then it
turns back) the Current Position card takes 6 Down (#3449).
A stand an earlier version taught position by position isn't set up
(#3436): Set Up matches it like any other. A stand set up before that now reads outside its limits
opens on that first: core's words naming the button that brings it
back, the jog rows, then "It is back between its limits." and **Go On
to Which Motor**. A stand knocked by hand past the end of its range, over its
encoder's seam, reads as if it had gone the other way round, and the next
turn would wind its lead a turn further. Core keeps where each servo was
until the app quits, unplugged meanwhile or not; one that now reads nearer
over the seam than along its counts turns nothing until the person has
turned the stand to 6 Down by hand, where a wound lead shows, and says
there, as the next test starts, that it matches its drawing; Match in Set
Up does as well (#3659, core `controller::past_seam`). Close, or Settings closing, ends Set Up and keeps what
was done; the stands' settings file is written as each step is answered.

**The Watches folder.** The watches and their takes are kept in one
folder, `Timegrapher Data` in the home folder unless another is chosen:
`library.toml` at the top, with the list of the fields every watch has,
then a folder for each watch holding its
details (`watch.toml`), its `photos/` and its `takes/`, and `Unsorted/`,
whose `takes/` holds the Quick Listen takes kept with Save in the File
menu until each is filed;
each take a standard take folder named by when it started (`2026-10-20
14.32`; a recording added as a take has its one position in words after
it, `2026-10-20 14.32 Dial Up`).
`timegrapher watches list` and `show` read it from the command line,
without changing it ([agent-interface.md](agent-interface.md#watches)),
and `timegrapher record --watch NAME` records a test into a watch's
takes while the app doesn't have the Watches folder open
([agent-interface.md](agent-interface.md#record)). A watch's folder copied
by hand is a watch of its own, with its own page, takes and changes, called
as the first is until it is given another name (#4260). Nothing in
it records where it is, so it can be moved, synced or copied whole; a
take with sound files missing is listed as incomplete and never changed.
Settings' **Watches Folder** group, on General (#3240), shows where it is and how many watches and
takes it holds and their size (a "—" while a take is recorded into it,
its hover saying why, #2039), with **Show in Finder** (Explorer on
Windows, File Manager on Linux), **Move Watches…** (into a folder picked,
asking first; refused while a take in it is recorded, saved, copied in,
played, or read or waiting to be read for the Watches list, while a
report is saved into it or from a take in it (#2754), or while
saved takes are kept as FLAC, with why shown under the button until the
cause has passed, #2640, #2644, #2645; a move that fails says why there
too, until another of these buttons is pressed or Settings is opened
again, #3908; while it moves, the Watches list
reads no more takes; onto another disk it is copied, each file with its
modification time, checked and only then removed, and a link or a
special file such as a named pipe in it stops the copy, leaving the
folder as it was; while it moves, closing the window or File > Quit
waits: a small window shows how far the move is, and the app closes by
itself once it is done (#4660); on macOS Cmd+Q and Quit in the app menu
or the Dock do not wait, and on any system neither does logging out,
shutting down or ending the app from outside; a move cut short that way
leaves the Watches folder whole where it was, or whole at the new place once
its copy was finished, which Choose Another… then finds; a copy cut
short leaves its files at the new place without a `library.toml`, which
is not a Watches folder and can be deleted),
**Choose Another…** (a Watches folder elsewhere, or an empty folder
for a new one, made there at once; nothing is moved) and, once another is chosen, **Use the
Default**. A folder chosen that isn't there, its drive not connected, is
said in the Watches list and in Settings; no new one is made in its
place, and it is looked for again on coming back to the window, on
Quick Listen and when a watch or a take is added (#4261). Listen on a
watch whose drive has just gone goes on, and saves the take once the
drive is back; once the app has seen that it is gone, Listen is refused
until it is back. Only one copy of the app at a time can change your watches: a
second copy opens them to read only and says so in Settings, until the
first closes or turns to another folder and it takes them over, and the folder can't be moved while
another copy has it open. A take
heard on a watch in that second copy isn't saved into it: the status bar
says why as Listen starts, and so does the hover on "Not saved" (#3844). The Watches view adds watches to it and saves takes into them.

**The fields every watch has** (#4833). Settings' **Fields on Every
Watch** group, under Watches Folder, is the one list of them, kept in
`library.toml` (`fields`, and `removed_fields`), so it goes with the
watches (core `library::Library::fields`, `add_field`, `remove_field`).
Each is a chip with a **×**, and **Add Field** offers Make, Model,
Reference, Serial Number, Year, Purchased, Purchase Price, Owner,
Customer, Job Number, Received, Returned and Service History, those in
the list left out, then **Your Own…**, whose name is typed. No two have
the same name, whatever their capitals: one already there is refused,
and why is said under its box. Removing a field takes its box
off every watch, and the field out of the search and List Shows; what was filled in for it stays in
each watch's `watch.toml`, and comes back once a field of that name is
added again. A folder with no list, an earlier version's, has Customer,
Job Number and Serial Number, then every other field filled in on any of
its watches; so has any field filled in later that is neither in the list
nor removed, as from the command line's `--field`. Earlier versions open
the folder as before.

- **Input.** The microphone, chosen in Settings under Stations or on
  the Set Up the Microphone sheet, or a WAV or FLAC file
  opened from the File menu. On Linux the menu offers each microphone once:
  **System default (via PipeWire)**, which is whatever input the
  desktop's sound settings choose and works alongside other programs, and
  each card's direct device, marked "(direct)", which goes straight to
  the card but can't open while the desktop sound server holds it. With a
  USB timegrapher microphone set as the desktop's input, choose the system
  default. Two microphones alike have the same name: each line then adds
  the card's name on Linux and, on macOS and Windows, the part of its id
  that is its own, such as "(14200000)", on a Mac the USB port it is in or
  its serial number (#4176). **Show every input** lists everything the system offers, with
  ids, as `timegrapher devices` does (the switch is in Settings under
  Microphone). With more than one station a microphone menu that offers
  the system default says it may be one of these microphones. If the input can't be opened, fails in another way than below,
  or sends no sound in its first 3 s, the app stops and says why above the
  readings, rather than showing an empty strip. An input that has sent
  sound and falls silent for 3 s is opened again, then every 10 s while
  it stays silent, and the take goes on with the time lost as a break. The
  status bar says "No sound is arriving from this input. The take carries
  on, and ends if none comes for 10 min.", which it then does (#4530).
  One that is unplugged, or that Windows takes away as Remote Desktop
  connects, is opened again the same way, at once: the two send the same
  error. The status bar says "This microphone was unplugged, or the
  computer took it away. The take carries on, and ends if it isn't back in
  10 min." (#4788). However soon the sound is back, the time lost is a
  break, and the log says so: "Station 1: sound is coming from the input
  again". With two stations waiting at once, each one's own tab
  gives its own message (#4791). Only the same input is opened again, so no other watch
  comes into the take: on Linux, System default only while the sound server
  says it is still the same one. The status bar shows the
  sample rate and bit depth the input opened at. Where the desktop passes
  dropped files on (X11, Windows, macOS; not yet Wayland), dropping a file
  or a folder on the window opens it in a tab of its own. The app asks the device for 48 kHz in as few
  channels as it offers, mixed to mono, and takes 16-bit samples when the
  device has them.
- **Input level.** In Settings under Stations: the microphone's gain and a peak meter
  with marks at the −10 dBFS target and the −6 dBFS limit. On Linux, for
  the system default the level is the sound server's input volume
  (`wpctl`, or `pactl` on PulseAudio), which the server writes back onto
  the microphone each time it opens it, so setting the card's own control
  there would not last. For a direct device it is the volume
  PipeWire keeps for that card (`pw-dump`, `pw-cli`), where that volume is the card's
  own gain: PipeWire writes it back onto the card whenever something is
  plugged into or out of the computer's sound sockets, even during a
  direct recording (#4519). Without PipeWire, or on a card with no such
  volume, it is the card's capture control (`amixer`). On a card with two
  inputs, each with a gain of its own, it is that of the one opened (#4529);
  where PipeWire's list doesn't tell which that is, the card's capture control. The change is made when you let go of the slider.
  On a Mac or Windows the system sets the level: **Open Sound Settings…**
  opens the system's sound input settings (Sound > Input on a Mac, Sound
  on Windows), with the Peak meter here to watch as you change it. The
  same code (`timegrapher_core::mixer`) gives `timegrapher doctor` its
  proposals.
- **Hearing the microphone** (#2236). The headphones icon, last on the
  Listen card, plays the microphone as it comes, mono on every
  channel and before any filter, so a watchmaker can listen for a knock or
  a rub. It shows while the sound is the microphone's (Quick Listen, a
  watch's take or a test), never on a recording opened. A click turns it
  on or off; on, it is drawn picked. It is off each time the app starts,
  stays as set from one take to the next, and is never turned on by
  itself. Its hover names the output and the volume; while off it warns
  that speakers near the microphone are heard too, and while on with no
  microphone listening (before Listen, after Stop) it says the sound is
  heard once listening starts. Settings > General > **Headphones**:
  **Output**, the system's own, then the others
  offered by the Microphone menu's rule (`capture::output_choices`, the
  same as `capture::choices`): on Linux the system default, named as the
  Microphone menu names it (`System default (via PulseAudio)`), and each
  card's direct device, none of ALSA's plugins; elsewhere every output,
  the default marked `(default)`. The hover and the menu name an output
  by one rule; one picked and since unplugged by its id. **Volume**, 0 to 100% of the
  microphone's own level, 40% until set; both kept with the app's
  settings. The readings, the take and the saved sound don't change.
  Core holds the sound path (`timegrapher_core::hearing`,
  `capture::hear`): at most 0.2 s of sound waits between microphone and
  output, the oldest let go first. An output that can't open says why on
  the status line, and the icon goes off.
- **Reduce USB Whine** (#3015). In Settings, on each station's card,
  a switch captioned "Lowers a USB stand's 1 kHz whine.": reads the sound through the USB whine canceller
  (`timegrapher_core::whine`, `usb_whine = "v2"`), which takes out steady
  lines at 1 kHz and its multiples on the USB frame clock, as some USB
  stands add. Off by default and kept for each input: by its device id, and
  on Linux by its USB port, as a station's microphone is, whatever its card
  is called (#4144).
  Headphones hear the change once the take's reading has found the lines,
  faded over 20 ms (`timegrapher_core::hearing`), through lines that
  follow the ones it found; with the switch off at Listen the reading
  still looks for them (`LiveAnalyzer::finding_whine`), reading nothing
  through them, so the switch can be compared on and off mid-take. The take's readings use the switch as it stood
  when Listen started, for the whole take: it is written into
  `session.toml` as `usb_whine`, and a take opened again is read through
  it. Changed while a station listens, the caption on its card says in
  its place "This take is read without it. Stop, then Listen, to read
  with it.", or the reverse, until the two agree again (#3230). Clipping, the peak meter and the USB clock read the sound as it
  came.
- **Automatic Gain.** In Settings, on the station's card (its caption
  "Keep this off for steady readings.", the whole warning in its hover),
  for an input whose
  own automatic gain the app can reach: the sound card's mixer switch on
  Linux, on a Mac a USB microphone's switch, set over USB
  (`timegrapher_core::mixer::usb_agc`) since macOS shows no such setting,
  and on Windows the input's own switch through the system
  (`timegrapher_core::mixer::endpoint_agc`, the AGC tickbox the Sound
  Control Panel shows on some inputs).
  Off by default and kept for each input. Each time the app opens the
  input it sets the switch to match, since a stand turns it back on each
  time it is plugged in, and it reads it back: where the microphone
  reports otherwise, the row's caption says so in place of the warning to
  keep it off. On a Mac the switch is that of the microphone plugged in
  where the input's id says (`UsbAgc::is_input`), or else the only one of
  its name, and no other microphone's is changed; where two have the name
  and the id tells neither, two have one serial number, or the input isn't
  listed, it is left alone and the station says so (#4168). The switch is hidden for an input
  without one, such as a built-in microphone.
- **Calibre.** Not Set, a calibre from the list (`timegrapher_core::calibres`,
  some 4,500 of them, each with its sources), or one of your own.
  - **The menu.** On the Calibre card with no watch picked, and in the
    New Watch form. A **Search every calibre** box at its top, empty and
    ready to type into at each open, lists every calibre matching a name,
    another name or the maker (the first 200, with how many more). It
    works as every search menu does (design guide, Search menus):
    - A click in the box never closes the menu.
    - ↑/↓ move the highlight from the first match, and Enter picks it.
      With the box empty the highlight starts on the current calibre, or
      on nothing when it isn't listed, so Enter straight after opening
      never changes it.
    - A ⊗ or Backspace clears the search; a click outside closes the
      menu, never the New Watch form behind it.
    - Tab stays in the menu. Empty, the menu offers Not
    Set, then **Recent**, the **Short List** by maker and **Custom** (your
    own calibres). The list keeps one height while you search, and
    scrolls between the search field and **Manage Calibres…**, which stays at the menu's foot and opens
    Settings at Calibres, and as a button under it. Recent is the 6
    calibres the app was last set to, by a pick in the menu, a watch or
    take opened, or a take saved: the latest first, none twice, never
    expiring, and kept across restarts.
  - **Manage Calibres.** The Calibres category of Settings, which
    Manage Calibres… opens. Under the heading, one search field over the
    table ("Search Makers and Calibres": what you type in the maker or the
    calibre together, or one of the calibre's other names), the count of
    calibres shown beside it ("4,537 calibres"), and at the right **New
    Custom Calibre…**, which adds a calibre the list doesn't have, shown
    and selected whatever the filters hide. Then every
    calibre in a table on the left and, level with it on the right,
    the one selected in full (see **The details** below). Opened
    from the Calibre menu while a beat rate is known (set on the Calibre
    card, found from the beats, or the watch's in its form), the table
    starts with the Beat Rate funnel at that rate and says so above it
    ("Showing 28800 bph, the rate found from the beats"), with **Show
    All** beside it; the Beat Rate funnel's Clear Filter clears it too. Opened from the gear,
    or with no rate known, nothing is filtered.
    - **Columns.** **Maker**, **Calibre**, **Beat Rate (bph)**, **Lift
      Angle (°)** and the short list, a narrow column headed by a star with a star on
      each row, filled for a calibre on the short list and an outline for
      one off it. Clicking a heading sorts on it, a second click reverses
      it; it starts by maker. Rows are 28 points. The units are in the
      headings, and the numbers are right-aligned under the end of theirs.
      A value the list doesn't give is a dim "—" (its filter lists it as
      "Not Given") and sorts after every value.
    - **Custom calibres.** Your own calibres show under the maker
      **Custom**, in the accent colour, always at the top of the table
      whatever the sort, and the Maker funnel filters them as any maker.
    - **Filters.** Each heading has a ▾ just after its name that opens
      its filter, as a spreadsheet's column filter does; while a column's
      filter is on, its ▾ is a funnel in the accent colour. Its menu sorts on the column (A to
      Z and Z to A; smallest or largest first for numbers; starred first or
      last for the short list), clears that column's filter, and lists the
      column's values with a tickbox each, **(Select All)** at the top and
      a search over them. The list keeps its height while you search. In
      Maker and Calibre the search also finds a calibre by one of its
      other names, or its maker under any of the maker's names ("dd 3235",
      "sw200", "seagull st19"). With a search typed, Select All reads
      **(Select All Search Results)** and picks just the values the search
      lists, as a spreadsheet's does. The star column's funnel with only
      Starred ticked shows just the short list. The
      ticks apply on **OK** or Enter. **Cancel**, or a click outside,
      leaves the filter as it was, and OK needs at least one value
      ticked. With a search typed, OK keeps only the ticked values the
      search lists. Its search works as the Calibre menu's: a click in it keeps the
      menu open, a ⊗ clears it, and Tab stays in the menu. It lists the values the other
      filters let through; the funnels combine, so a row shows only when
      every column's value is ticked, and the search over the table
      narrows them too.
    - **The details.** The calibre selected, in a card level with the
      table: its name alone (every fact in the row stays in the row; other
      names it goes by under it), then for a custom calibre its name,
      maker, beat rate, lift angle and escapement (Swiss lever, co-axial,
      pin lever or detent; Swiss lever until another is picked, #2387);
      each box is kept on Return or clicking away (#2518), and a name the list already has stays as it was, saying
      so under the box (#2481); then the **Wheels** group, a row
      for each wheel's time for one turn, a caption under the group saying
      so:
      - The six every lever movement has (balance, escape, fourth, third
        and centre wheels, and the barrel) come first, then any other the
        list names.
      - The hint on each wheel says where its figure comes from.
      - A wheel nobody has given reads a dim "Not Known": type its period
        and it is kept for that calibre, its caption "Custom", with
        **Clear** to go back.
      - **Add a Wheel…**, the group's last row, opens a row to type
        another wheel's name and period, with **Add** (or Return) to add
        it once both are filled in, and **Cancel** to forget the row.
        The row belongs to the calibre it was opened on: another calibre
        selected shows its own **Add a Wheel…**, and the row is there
        again when the first is selected (#2380).
      - A custom calibre's balance that its beat rate gives says "From
        the beat rate, 28800 bph" in its hint, with no "Custom" caption
        and no **Clear**. A balance period typed in that the rate doesn't
        give is "Custom", and **Clear** puts the rate's period back (#2381).
      - **Teeth and Leaves**, under the Wheels group and closed until its
        title is clicked: a row for each of the escape, fourth, third and
        centre wheels and the barrel, with a **Teeth** box for the wheel's
        teeth and a **Leaves** box for the leaves of the pinion on the same
        arbor (the barrel has no pinion). The beat rate is the calibre's.
        From the counts each wheel's period follows (core `train::solve`):
        the escape wheel turns in its teeth × two beats, and each wheel out
        in the next one in's period × its teeth ÷ that one's pinion leaves,
        starting from the beat rate or from a period given, whichever is
        nearer. A period the counts give fills a blank in Wheels, captioned
        "From Teeth", its hint giving the arithmetic; **Clear** does not
        apply to it, so change a count instead. Where a period given and
        the counts read otherwise, the given one stays and the caption says
        what the teeth give ("Teeth give 55.556 s"). A wheel the counts
        can't reach stays "Not Known", its hint naming the count missing.
        A wheel left blank whose two sides give it different periods (a
        count or a typed period is wrong), or whose one side starts at a
        typed period its own teeth disagree with, stays "Not Known" too,
        captioned "Neighbours disagree", its hint giving what each side
        gives.
        The counts are kept for the calibre and go with **Share with the
        Project…**.
      - Then the **Sources** group, its title saying how the figures are
        known ("Sources · Published List"): a row for each source, its
        name the link (the address only on hover) and under it what the
        source says, then the list's notes.
      - At the foot, **Share with the Project…** and, for a custom
        calibre, **Delete Calibre…**, which asks first.
      - A custom calibre renamed stays the calibre of every watch of it:
        each watch's file gets the new name, and its tooth and leaf counts
        go with it. Deleted, its watches have no calibre, and keep as
        their own the lift angle and beat rate it last gave (core
        `Library::follow_calibre`, #3556). Where it is a co-axial, each
        take of it in the Watches folder keeps that in its session file, as
        a take saved since #4263 does from the start, so its figures stay. A
        watch that can't be written is named in the status bar, with why,
        and so is one, or Unsorted Takes, with a take that can't.
    - **A narrow window.** When the table and the details don't both fit,
      the table takes the whole width, and choosing a calibre shows its
      details in its place with **‹ All Calibres** to go back.
  - **The short list.** It starts as the list's common and modern
    calibres. In Manage Calibres clicking the star in a calibre's row puts
    it on the short list or takes it off; filter the table with the funnels
    first to work through one maker, or the clones. **Reset the Short
    List**, in the star column's funnel menu, goes back to
    the one the app comes with. The short list and the recent picks are
    kept with the app's settings. When the list renames a calibre (the
    "vph" names became "bph"), the short list, the recent picks and a take
    saved under the old name all use the new one.
  - **What a pick does.** It fills in the calibre's lift angle, where the
    list gives one, and names the cycles Steadiness finds after its own
    wheels. If the watch beats at another rate than the calibre, a line
    under the menu says so. With none picked and the lift angle left at
    52°, a line says the amplitude is worked out from that default.
  - **Escapements.** A co-axial calibre is measured in beta (#2313).
    Its menu line ends "Co-axial (beta)" ("Omega 8500 · 38° · Co-axial
    (beta)"), and its lift angle shows on the card and is set just as a
    lever's is. Its hovers and `timegrapher calibres` say how its takes
    are read (the beat error is the unlock's alone; the amplitude is an
    estimate). The Positions table, the saved CSV of a test and
    `timegrapher session` say once, under the figures, that the amplitude
    is an estimate, in the Amplitude card's words (#4226); the Power
    Reserve and Complication panes say it in their Info (#4286). A pin lever or detent calibre is not measured yet: "Not
    supported yet" stands in its menu line, in the table's Lift Angle
    column and on the card in place of Lift, and its hover says
    Open Timegrapher measures Swiss lever escapements only (#1872, #2331).
  - **Your additions.** Wheel periods, tooth and leaf counts and custom calibres are kept in
    `calibres.json` in the settings folder (core `calibre_store`), which
    the command line and the MCP server read too. Calibres typed in under
    earlier versions move there the first time the app starts; their original
    settings copy is kept until the catalogue has actually been saved.
    If the catalogue cannot be read (including invalid JSON or an unsupported
    layout), Manage Calibres shows a persistent warning, even with no calibre
    selected. Built-in calibres remain available, but catalogue edits in that
    app instance stay in memory and cannot overwrite the unreadable file.
    Repair or move the file, then restart before making changes to keep; the
    app does not silently reload it or merge temporary edits. An ordinary save
    error also leaves edits in memory and preserves pending legacy settings
    until a later save succeeds. With the app open twice, each save reads the
    file again and changes only what was changed in that copy, so a calibre
    added in the other stays (#4027), and so do a lift typed in one copy and
    a beat rate typed in the other for one calibre. A change to a calibre the
    other copy has renamed or deleted since isn't kept, nor is the calibre
    made again: the warning line says so until a change is kept, and the list
    shows what the file holds (#4506). What the other copy changed is taken
    by the tabs set to that calibre too, once this copy has read it: its lift
    angle, unless the take's session file gives its own or it was picked by
    hand, its beat rate where the tab has no take, and its wheels (#4592).
    These protections do not add numerical
    validation to the catalogue.
  - **Share with the Project….** It opens a GitHub issue in the browser,
    filled in with what you added to the calibre (periods and tooth and
    leaf counts), to look over and send.
    Nothing is sent from the app.
  - **A custom calibre.** It starts with no wheels: a custom calibre is
    often obscure or vintage, so nothing is assumed. Typing its beat rate
    fills in the balance's period, two beats (7200 ÷ bph seconds: 0.25 s
    at 28,800 bph), and a new beat rate changes it, unless a period typed
    by hand is there. Emptying the Beat Rate or Lift Angle box, or typing
    0, clears it; the balance worked out from the rate goes with it, and
    a period typed by hand stays.
  - **What isn't kept.** The pick itself, like the lift angle, is about
    the watch on the stand and isn't kept. Not Set names cycles after the
    wheels most calibres at the beat rate share.
- **Beat rate.** On the Calibre card: Auto (guessed from the first seconds) or any standard rate
  from 12,000 to 72,000 bph. Changing it starts the readings again; with
  a take open, the take is read again at the new rate, keeping the
  settings and masks as they are.
- **Lift angle.** **Lift**, on the Calibre card: 52° by default. Type the calibre's angle and press Enter,
  or pick a common one. Amplitude is worked out again at once, history
  included.
- **Position.** On the Current Position card's picker, or Cmd + arrows (Ctrl + arrows): DU, DD, CU, CD, CL, CR, with the Swiss laboratory names
  beside the crown positions, the hour that points up: Crown Up (CU, 3H),
  Crown Down (CD, 9H), Crown Left (CL, 6H) and Crown Right (CR, 12H).
  The Positions Test's table names them the same way. A new position is a new
  measurement, so changing it while listening starts a new
  stretch, noted in the saved recording. The strip keeps its beats and
  marks each stretch on its track (see **The track** under Paper
  Strip); the Rate, Amplitude and Beat Error charts mark them too,
  shading every other one, over the session or the strip's length. The readings don't reach back
  past the change, the tick and tock profile starts again, and the
  distributions and Steadiness take only the stretches in the position the
  watch is in now: dial up for 5 minutes, dial down for 10, then dial up
  again tests the two dial-up stretches together and leaves the dial-down
  one out. The first seconds in a new position are settling, as many as
  the Positions Test pane's **Settle** (20 s unless set otherwise), the
  one settling for every change of position, in a free take or the guided
  test alike, from the next change on: the track is solid teal through
  it, the beats are drawn faintly, and they are left out of the
  readings, the charts' points, the distributions and Steadiness, but kept
  in the audio. A saved take's `session.toml` starts each later position
  after its settling, and each entry says `settle_s = 0`, so
  `timegrapher session` skips nothing more and reads the same seconds as
  the app (a take saved by an earlier build skips its settling a second
  time there). Both correct the rates from the take's clock log (see True
  Clock). Guided runs through the positions (as `timegrapher
  session` reports them) will build on it.

## Sessions

Every question the app asks lays its buttons out as a Mac dialog does:
the default, filled, at the right, which Return presses; **Cancel** to its
left; and a button that throws something away
(**Don't Save**, **Throw Away**, **Delete**) at the far left. Where
throwing away is all the question offers, nothing is the default and
Return does nothing.
While a menu or drop-down in the question is open, Return does nothing.
Esc never answers a question: it is the E-STOP alone (#3285).

At the first launch the app shows **Set Up the Microphone**, and listens
while it is open. It is three numbered steps: **1, Choose the microphone
the watch sits on** (the microphone menu, Show Every Input and Rescan
its last items); **2, Put a ticking watch on it**; **3, Set the Input Level so the
peaks sit in the shaded band**: Input Level ("Not adjustable here" where
the system sets it), **Automatic Gain** with its standing warning to keep
it off (only for an input whose automatic gain the app can reach), and
the **Peak** meter with its dBFS, over a shaded band from −10 to −6
dBFS. Under them a status line two lines tall says one thing: the green
dot and "Listening to …", a failure (the red icon, then its words, cut at
two lines with the whole of it on hover), "Opening the microphone…" while the microphone opens, a warning such as "Clipping:
lower the Input Level.", or "Not listening.". It changes nothing around
it. At the bottom are two notes and **Not Now** and **Done**; Return
presses Done, and a click outside presses Not Now. Choosing another microphone
listens to that one instead. Done keeps Quick Listen running and counts
the microphone as set up. Not Now stops listening and closes the sheet,
which then doesn't come back by itself (Settings > Stations sets it
up later); it doesn't count as set up, so the app still doesn't listen
by itself at launch. Once the microphone is set up (by Done, or by any
listening that opened it with the sheet closed), every launch starts
Quick Listen at once, unless **Listen When the App Opens** (Settings,
under General) is off or a recording was given on the command line. With it off, the microphone is opened only when
listening starts. When another program records from the same microphone
(a long take with the recorder, say), don't start listening during its
take, and press Stop before one begins.

**Listen** on the Listen card (Quick Listen), or **Listen**, **Positions
Test** for a watch picked in the Watches view, begins a session from the
microphone. **Power Reserve Test** there opens the Power Reserve pane on
the Bench, so the position is set on the Current Position card before
its Start Test. **Stop** stops
listening and lets go of the microphone, so another program can use it,
and keeps everything on show: the
readings, strip, charts and the sound so far. There is no pause:
listening again starts a new take.
**New Session** clears everything for the next watch or position;
pressed while listening, listening carries on into the new session
(unless closing the kept sound fails: see Recording stopped, below).
Everything heard is kept as it comes in, so **Save…** can be pressed at
any time, running or stopped: with a watch picked it saves the take into
that watch, after Quick Listen into Unsorted, and otherwise it asks for a
folder and copies the session into a folder of its own inside it. A Positions
Test or Power Reserve Test that ends with no watch picked asks where it
goes, at Stop (for a Power Reserve Test, before its take is saved):
**Keep in Unsorted**, the default, keeps it in Unsorted to file under a
watch later; **Keep in a Watch…** keeps it in a watch picked from the
menu, or in a new one (**New Watch…**), with the settings it ran with
(the watch's calibre, lift angle and beat rate apply to its next take);
**Throw Away** deletes it, sound and readings. The question sits at the
top or the foot of the window, whichever is clear of the test's pane, so
the test's results stay in view. Quick Listen's sound is never asked
about when it stops; a test's always is. **Save Again** (Ctrl+S) later brings
that copy up to date without asking again, and **Save As…** (Ctrl+Shift+S)
copies the session to a new folder of your choosing, which Save Again then
keeps up to date. Saved into a folder it was saved into before, it goes into
the same take there, unless that take is open in a tab of its own or was changed since (a mask
saved in it there, say): then that take stays as it is and a new one is made beside it (#4494). Sound that hasn't been saved is never thrown away
without asking, except a Quick Listen take's: New Session,
starting a take of a watch, closing the window and File > Quit
ask whether to save it first, while unsaved Quick Listen sound of 5 min or less goes
without a question, unless it has a note or photos, a watch is picked, a New Test set up over it
or its station removed, and the hover on its "Not saved" says so. Closing
the window and File > Quit ask by the same rule on every tab, about changes
not saved (masks, positions, and a saved take's settings, such as its lift
angle, beat rate or watch) as about sound: one tab at a time, each shown as
it is asked about. A take recording into its folder isn't asked about while its
saves work, as quitting stops it and saves it whole; one whose last save
failed, or whose folder has gone, is (#4117). A guided test recording into its
folder on any tab, which quitting would end, is asked about first, with
Stop Test…'s question: **Keep Measuring** calls the quit off, and **Stop
Test** ends that test, and the quit goes on once its take is saved
(#4457). Cancel calls the whole quit off,
and a take still recording goes on (#4091). For a Power Reserve Test with
Analysis Only, Save ends the test and keeps its take, and a quit that can't ask
(below) does so too. Quitting ends any other Power Reserve Test as well, on
every tab, and its run is kept with its sound (#4124), also in a folder it was
saved in at the question just before (#4131). A save while the test runs has
its run so far, and one while a Positions or Dynamic Poise Test runs has the
positions finished, as Stop Test keeps them. Quit Without Saving leaves the
take as it was saved (#4191). Until sound is saved it is kept in a folder of the app's own (`timegrapher/unsaved`
under `~/.local/share` on Linux, `~/Library/Application Support` on a
Mac, `%LOCALAPPDATA%` on Windows), which the system doesn't clear. When
the app quits without asking (on a Mac, Cmd+Q and Quit in the app menu or
the Dock, which can't be held back; on any system, a logout or a
shutdown) with more than 5 s of unsaved sound other than a Quick Listen
take's of 5 min or less, unless a save of that failed (#4749), or is stopped by a crash,
the sound stays there, and so does any its take's last save couldn't add,
all of it where the take's folder is gone (Remove Station keeps it the same
way, its question saying so, and so does whatever starts a new session with
no question about that sound, a test plan's next step too, #3897), and the next start says so in the status bar,
**Unsaved Take Found…** (with more than one, their number, "3 Unsaved
Takes Found…"), on every station's tab (#3685), which opens the message with when it started (in this computer's time), its length and
size, and **Open** (analysed here with the calibre, escapement, lift angle, beat rate and position it was heard with, from its `session.json`, or a guided test's `session.toml` (#4155), as the watch it was heard with, or as No Watch when none in Watches has that name, or more than one; sound kept by a version before #2396 has no calibre there, so opens with Calibre Not Set; offered again next time, #2376, and still offered here until it has opened: Cancel in a question asked before it opens leaves it there, #4106),
**Move To…** (the recording's folder moved into one you pick, to open
with Open Folder…), **Delete…** (asking first) and **Later**, which leaves it for the next
start. With more than one, the message says how many are left and goes on
to the next once one is answered, Later included; with several stations
it says which one recorded it, "This one was recorded on Station 2."
(#3453), and **Open** and **Open Take** open it on that station's tab;
on the tab showing when no station has its
microphone now, or that station is listening or has a test set up (#3532). When the
sound was from a take recording into its own folder as it went, that take
already holds all of it but its last few seconds, so what is kept is a
copy, and not of all of it: each closed hour the take holds whole is deleted
from the app's folder once it is checked in the take on the disk (byte
for byte, or sample for sample), so a take kept while it is heard takes
its room once, not twice; only the hour still being written is in both
(#2040). Carried on after a Stop, a take reads those hours from its
folder. If the take no longer holds them (deleted, its sound removed,
or moved or changed outside the app), Listen starts a new take, and
Save…, Save As…, Save Again, Keep Analysis Only and Keep in a Watch… are
refused. The status bar reads "This sound can't be saved…", and a click
on it shows the reason under that line: "Its earlier part was kept only
in its take, and the take no longer holds it." Stop then doesn't read the
rest as if it were the whole take: the cards and the strip keep the
figures heard while listening (#4112).
The sound since is never
thrown away then, whatever is answered: it is kept for the next start to
offer back, and the question before it goes says so, and which folder to put
back to save it all (#4033). Keep in a Watch… > New Watch…
refuses before its form opens, not after it is filled in. The message names the take and offers **Open Take** (the take
itself, opened where it is), **Delete Copy…** (asking first, and saying
that only those last seconds are lost) and **Later**. If the take lacks
more than 10 s of what is left in the copy, or that can't be told, the
message says how much ("the take there lacks 0:36 of its sound") and offers
the copy as unsaved sound: **Open**, **Move To…**, **Delete…** (the
question says so too) and **Later** (#4032). Where that copy lacks
earlier hours, it gives no length and says "It holds only the last part
of what was heard." If that take has
since been moved or deleted, or another recording put in its place, what is left of the copy is the only one, and it is offered
as unsaved sound like any other. The take is looked at again as **Delete Copy…** and **Delete** are
pressed: if what was said of it is no longer true, nothing is deleted and the question says what is true
now (#4493). So it is as **Open Take** is pressed, which then opens nothing, and once a take is
deleted in Watches or its sound removed there: the message says what is true now (#4563). While the
Watches folder is being moved, **Open Take** and **Delete Copy…** wait for the move to end. A take the app moved itself, to another watch or with the
whole Watches folder, is still that take where it is now (#4532). Where the take held its earlier hours
alone, the message gives no length and says "Only its last part is here:
the take it was recording into held the rest, and has since been moved
or deleted", Delete… says that last part can't be got back, and Open
reads the part that is there. Its positions and masks are counted from the
start of that part. Where an hour is gone from the middle, they can't be,
so it opens in no position, all of it masked, and the status bar says why (#4167).
A saved take of several positions with an hour's file gone from the start or the
middle opens with its positions up to there, none with its first gone (#4495), and
the status bar says "Some of its sound is gone, so its positions after that aren't
known." So does one of one position with a mask or a time past there (#4496). Its masks
alone can't be saved, nor its analysis alone kept, until the file is put back.
Where it can't be, unmask the sound that is left, paint its positions and save:
the take opens with them from then on. So must a take painted after its first
file was gone by a version before v1.3, as nothing in it says which came first
(#4495). Put the file back only before that, or the positions lie on other
sound. A Power Reserve Test turned through several positions shows no results
(#4254). A 24 Hours After test, or a test of positions picked, still shows the
figures it kept, with **Each Position** as long as they were measured over
(#4336), unless they are read again, as for another lift angle or changes saved
since. Any other Positions Test shows what is left. A Power Reserve Test with Analysis Only
that stopped before its take was written leaves no sound but its
analysis kept in parts: the next start offers it the same way, "An
unsaved Power Reserve Test was found (Analysis Only): started …,
recorded 41 h 10 min, 3.1 MB" (the button's tip "A Power Reserve Test
(Analysis Only) was never saved: click to open, move or delete it"), with Open, Move To… (its parts with
it), Delete… and Later. Opened, it reads to its last part, is named
"Unsaved Power Reserve Test, started …", and the status bar says "This
take wasn't saved: the app stopped while recording. It recorded 41 h
10 min. The watch may have run on after that."; the Power Reserve pane
reads it as the test, "Power reserve at least 41 h 09 min … The
recording was cut off while the watch still ran" (or "with no beat heard
for the last …"), unless the watch's stop was
already heard. What was recorded runs to the last part's end; the run,
from the first beat heard to the last in true time, is no longer. Keep Analysis Only… refuses
such a take: it has no sound to keep. A folder
another copy of the app is recording into is never offered. The
microphone's own settings are kept aside while recordings are open and
come back with the next take on the microphone.
Stopped while the watch settles, the Rate card gives the reading from
before the settle and says so.

**The cards keep their height.** Every card is 134 points tall at every
window width, whatever it shows: its three rows have their places whether
anything is in them or not. A missing figure is a "—", with what the
reading waits on in the unit's place, in short words, the same on the
Rate, Amplitude and Beat Error cards (core `measure::Wait`, #2007), and
the full sentence in the hover, saying what the figures need and, where
it can, when reading starts: "Settling, 20 s" counting down while the watch settles
after a move, or in a guided test's first position (no figure is shown
in either); "Waiting for Beats" while listening with no beat heard at
all, or none since a Settle that ended 2 s ago or more (#4090), or, where
only a watch at another rate than the one set is heard, that rate as in
Watches above (#4059); "Waiting for More Beats" on a card whose figure needs more beats
than a short stretch holds yet ("More Beats" where those words don't
fit at the card's size); "Waiting for Start" while a test is set up;
"Analysing" while a recording is read; "Not Listening" when nothing is
listened to and no recording is open, as after New Session while
stopped; and "No Beats Heard", a fact rather than a wait, for a stopped
take or an opened recording with no beat in the stretch read (not "No
Regular Beat", which is about beats that are there); "Too Few Beats in a
Row" ("Too Few Beats" where that doesn't fit) in its place where the
stretch holds the watch's beats but no run of 10 s between masks and
breaks to fit, as with 3 s left after a mask, and no card then shows a
figure, nor does the take's row in Watches (core
`session::Measurement::no_run`, #3698); "Ended in Settle" in its place at
the end of a take that stopped in the Settle after a move, where the
position before ended in its own (#2977); "28800 bph Heard"
in place of either on a stopped take or an opened recording that hears no
watch at the rate set and names another in the status bar: its first 60 s are listened to for it as `session` does,
which takes some seconds, "Analysing" meanwhile, and not where it keeps no
sound (#3566); and "Masked" where
the moment shown is in a masked stretch, the E-STOP's hold or a turn
included, as the Tick Tock Profile says it, or, once the sound is over, a
mask leaves less than six beats' time before the last beat there (#4420); while listening at the newest
moment too, the settle's count showing once the stand is there or let go
(#3821); "Position Not
Known" where it was heard before the station's stand had turned the watch
to a position (#3449); and "21600 bph Heard"
where it is in another watch's part of the take, at that beat rate (#3450),
or at the end of a take whose last position holds only that watch, or
under 10 s of the take's own, though the strip stops short of its part
(#3723). On a test's take opened,
a moment the test didn't use reads as the strip names it, "Not Used for
Positions Test" ("Not Used" where that doesn't fit) or "Before Test",
never a settle (#3392, #3684); with the strip not moved back, the cards
read the last figures measured. A card that says "No
Beats", "No Beats Heard", "Too Few Beats in a Row", "Ended in Settle", "Masked" or "Position Not Known" draws no sparkline. The settle's
seconds are core's `measure::settle_seconds`, rounded up, so the
cards and the Positions pane's "Letting the watch settle, N s" count
alike; with no beat at all, the strip's place says the cards' wait in
the same words, not "No regular beat found" (#2044).
Stopped during a settle, a cycled run's turn included (#3681), the cards
read up to where it began and the Rate card says "Before the Settle", a
guided test's take opened again too, with Current Position the one it was
settling in (#4406). In the first settle, with nothing before it, they say
"Ended in Settle".
With no regular beat, the reading cards say "No Regular Beat" there, with
the full sentence in the hover and why its own reason means no watch
(core's `NoWatchReason::why_text`): the timing scatter for a scatter, the
beats' averaged sound for no unlock or drop, nothing more for a run too
short (#2119). At the end of an opened take the Rate card adds "At the end
of the take" under it, "Take's end" where the card is narrow: the watch may
have stopped before the take did (#4758). Where every second beat comes regularly and those between
aren't heard (core's `measure::one_side::heard`), as with one side of the
watch silent, they say "Every 2nd Beat Heard" instead, and so does the
strip's note, over the beats it draws (#4355). Listening, a watch at another
rate gives such beats too, as one at half the rate set does: where its rate is
named they say that, "21600 bph Heard". Stopped or opened, no rate is named
from such beats, since one side alone sounds as a watch at half the rate
(#4472). A regular beat
heard after noise or silence, at launch or a New Session, says "Finding
the Beat" instead, never that verdict, until the stretch it is judged
over is mostly the watch's: the last 20 s (`live::FINDING_S`), or the
Average Over where that is longer (`live::finding_s`; #2008, #2178). With under 10 s of
sound since Listen started or the latest break (a masked stretch's
seconds don't count, but a mask doesn't start the count again), and no
watch yet shown by the beats' sound, they say "Listening": the timing
can't tell a watch from stand noise yet, so no figure is shown (#2014). A
settle's own words win. A figure too wide for its card is drawn smaller.
So the cards, and every pane under them,
never change height with the readings. No pane is squeezed below 120 points, so the Paper
Strip keeps room to read on a short window.

Each saved recording is a folder named after the start time, then the
watch's name and the calibre when they are set by the first save
(`2026-10-08T21-30-00_Yacht-Master_Dandong_3235`, or just the time), so it
can be analysed again later with a newer engine. The positions aren't in
the name: `session.json` and `session.toml` say where the watch was and
when. It holds:

| File | Contents |
| --- | --- |
| `audio-001.flac`, ... | The audio as captured, mono, 16-bit whatever the microphone gives, in files of at most an hour; listening again after Pause starts a new file, and a break where listening ran on (the computer sleeping, a glitch) goes on in the same one. The hour being recorded is a WAV, kept as FLAC once it closes (checked sample for sample, then the WAV deleted) |
| `clock.csv` | System time against frames captured, every 10 s at the block of sound that arrived least late since the last line (#3923), and on both sides of each break; frames run on across a break, with no line made up for the gap. A `# waited,480,38400480` line notes a block that brought sound that had waited in the computer, as Windows hands over a microphone's sound (its frames, and the take's frames by its end, #4754): the clock is read with those in mind, and builds without it skip the line. On Windows the first such line, `# waited,480,0`, says the sound comes so before any block has waited (#4769) |
| `temperature.csv` | Only for a take recorded with a temperature sensor: `take_s,temperature_c`, a row for each 10 s ([sessions.md](sessions.md#a-takes-temperature), #739). Optional, and builds without it ignore it |
| `session.json` | Watch, calibre (left out when none), `escapement` (only when the take's own session file set one, as `session.toml`'s, or its calibre is one of the user's own whose escapement the table doesn't give for its name), position, lift angle, beat rate (of a take given its watch once it had begun, the watch, calibre, `escapement`, lift angle and beat rate it had before, #4344), device, `device_id` (the input's endpoint id, telling it from another input of the same name; left out for a file), `device_twin` (true when another input offered then had the same name, so a clock kept by that name alone isn't used for it, opened as live; left out otherwise), `device_port` (Linux: the USB port that input was in, so the take is read with the clock timed there, whatever its card is called later; left out where it isn't known), start and end, position changes (one to no position from where nobody knew it, #3658, so a take cut off there opens masked from there), the readings at the end, `bph_heard_longest` (only on Auto where watches at two beat rates or more were heard: the rate of the one heard the longest at Stop, which the take is read at, still on Auto, #3450), `bph_from_watch` (true once the take, with its sound, was given or moved into a watch that sets its beat rate, so that rate stands though the take was recorded on Auto; false where Auto was picked since), `wind_h_from_watch` (the hours since full wind the take was given from its watch's full wind, once given or moved into one after it began, so they go when it leaves that watch; null or left out where they are its own, #4509), `typed_temperature_c` (the temperature typed in on the Listen card, °C; left out or null where none is given, #739: see [Session files](sessions.md#a-takes-temperature)), `stand_notes` (only when a motorised stand flagged a reading: see [Session files](sessions.md)), and (only once the take has a break, such as the computer sleeping while it listened) `breaks`: one entry per break with `frame` (frames in the take before it), `audio_s`, `segment` (the file the sound after it starts in), `utc` (host time of its first frame), `gap_s` (host time missing, from the clock log either side; at a glitch, from when the sound arrived in the second either side) and `device` (the input after it) |
| `session.toml` | The session file `timegrapher session` reads: watch, calibre (with the wheels of a custom one, and `escapement` where the table doesn't give the same for its name), lift angle, beat rate, and one `[[recording]]` per stretch in one position with its `start_s` and `end_s` (for a take saved during a Positions Test, the test's own measured stretches, after each settling and for its measuring time, so `timegrapher session` reads the seconds its table did, with `wind_h` in the 24 hour half) |
| `poise-test.json` | Only for a Dynamic Poise Test's take: marks it as one, so the Watches list names the test (format `timegrapher.poise-test/1`, and the test's name; no figures, which are the take's own stops). Optional, for a test run with a watch picked (#2672): `wind` (`full_wind` or `let_down`) and `compare_with` (the take folder of the test it was set against: its name where it is beside this take, else its whole path). A mark without them reads as before, and builds before this one ignore them |
| `poise-trial.json` | Only for a Dynamic Poise Test's take after which a trial correction was recorded (#2672): format `timegrapher.poise-trial/1`, `place_deg` (where, as a heavy spot is named: degrees clockwise from 12H seen from the dial, the hour at the top when it hangs lowest), `act` (`removed`, `turned_in`, `turned_out`, `washer_added`, `washer_removed`, `moved_in`, `moved_out`, `slot_turned_out`, `slot_turned_in`; never a timing screw's place) and `balance` (the watch's `[balance]` as it was then). Recording again replaces it. Optional: a take without it opens as before, builds without it ignore it, and one that can't be read is passed over |
| `positions-test.json` | Only for a finished Positions Test: run just after winding, its results, to load for the test 24 hours later; run 24 hours after, its results with the full-wind ones it was set against (the format is under Full wind against 24 hours) |
| `test-marks.json` | Only for a guided test's take (Positions, Dynamic Poise or Complication): what the test marked each stretch, so the strip shows it again when the take is opened (format below, under A test's saved take). Optional: a take without it opens as before, and builds without it ignore it |

At start-up the app keeps as FLAC, in the background, any hour of a take
in the Watches folder that is still a WAV (saved before hours were kept
as FLAC, or stopped before one was converted), and renames it in that
take's `session.json`. The status bar says **Keeping saved takes as
FLAC: 2 of 5** while it works. A take being recorded is left alone, and
so is the whole folder while another copy of the app has it open. An hour
that can't be converted stays a whole WAV, and the status line names it.

Opening a recording or folder that has a `session.toml` beside it (or in
it) that lists it takes back the watch, the calibre (a custom one joins
the custom calibres), the lift angle, the beat rate and the position stretches,
so the strip and charts mark them and Steadiness tests each position on
its own. Without one, a recording opens with the settings back at their
defaults (no watch name or calibre, 52°, the beat rate found, Dial Up), so
nothing carries over from the last recording, except that a position named as a word of its own in the file's or
folder's name (`reverso_DU_01.flac`) is taken, and the message says so
with the lift angle in use.

The folder reads straight into the long-run analysis, calibrated against
the system clock:

```sh
timegrapher long "2026-10-08T21-30-00_Yacht-Master_Dandong_3235/" \
  --clock "2026-10-08T21-30-00_Yacht-Master_Dandong_3235/clock.csv"
```

The WAV header is brought up to date every 10 s, so a recording survives
the program being stopped abruptly.

**Save Analysis Only…** keeps a microphone session's readings without its
sound, for long takes whose sound would fill the disk. Once listening has
stopped, it asks for a folder and reads the whole session's sound again,
in the background with its progress (and a Cancel) in the status bar:
once for the beats and amplitude windows, as opening the take would find
them, then for the Tick Tock profiles of each 2 seconds, the signal
figure, the clock error the USB lines show and each position's beat
shape. It then writes a new folder, named as a saved take with
`_analysis` on the end, holding `session.toml` (with `audio = false`),
`session.json`, `clock.csv`, `positions-test.json`, `poise-test.json` or
`test-marks.json` when there is one, and an `analysis/` folder, and no sound; the message says how much space it
takes. A folder already there is never written over. While it works, a
progress bar in the status bar shows how far it has read, with Cancel,
which leaves nothing written; listening and New Session
are refused with a message saying it is still keeping the
analysis. The session's sound itself stays unsaved: the status bar says
its analysis is kept, and Save still keeps the sound. The layout is
in [sessions.md](sessions.md#a-take-kept-as-its-analysis-alone).

Opened, such a take shows its readings, Paper Strip, charts, Steadiness
tests and position stretches as the take with its sound would, from the
beats it kept, and the Tick Tock Profile as the average of the 2 s
profiles it kept in the Average Over window, weighted by their beats;
the band is the range of their bands, and the hover says how many and
from when to when. It can't be measured again with
other settings, and the Scope needs the sound: it says there is no
waveform. Masks
can still be changed and saved into its `session.toml`.

## Without a window

For scripts, tests and an AI agent helping someone set up. The program
is `timegrapher-app` when built from source, as below; in the downloads it
is `Open Timegrapher.exe` on Windows, `Open Timegrapher.AppImage` on Linux and
`Open Timegrapher.app/Contents/MacOS/timegrapher-app` on macOS.

```sh
timegrapher-app --devices          # sound input devices and their formats, as JSON
```

On Windows the app opens without a console window, so this prints only
when its output is redirected to a file or piped to another program
(`timegrapher-app --devices > devices.json`). To read a recording, use the
command line, `timegrapher analyze` ([agent-interface.md](agent-interface.md)).

## How the live readings are made

Every half second the last 4 s of audio go through the same envelope,
template and beat tracker as a recording (`timegrapher_core::live`). Beats
are added to a running beat log once they are at least a quarter of a
second from the end of the audio, so each beat is measured once, with the
same template from the first seconds onward; that keeps the beat's
reference point still, so the strip doesn't jump. Amplitude is measured on
2 s windows of that log, as in a recording. The readings are fits over the
log, so the live screen and an analysis of the saved recording agree: on
the 5-minute 3235 recording, the live jitter (165 µs median) matches the
command line's 166 µs.

Expect the first reading about 4 s after the watch goes on the microphone.
If nothing is heard for 5 s with the beat rate on Auto, the template is
dropped and the next watch is picked up from scratch, even at a different
beat rate.

While you listen, each reading is read at the beat rate heard when it was
made, so a second watch at another beat rate never changes the first one's
readings, and nothing is averaged across the change. What reads everything
heard at once (Steadiness, Distributions, Isochronism and the readings by
position) then reads only the watch at the beat rate held now. Two watches
at the same beat rate can't be told apart this way: press **New Session**
between them.

A stopped, saved or opened take is read at one beat rate, on Auto that of
the watch heard the longest as you listened, which its `session.json` keeps.
A sound file on its own is read at the rate Auto finds in it. A part of 10 s or more where another watch is
heard at another beat rate is left out of the readings, as a mask is, and
named with its times, from its first beat there to its last (each of several
such watches put on in turn is named, except one on for less than about a
minute between two turns of another, #4100); a Positions Test's table says how much of a position
that was, "Dial Down (DD): 40 s heard at 21600 bph left out" (#3723). A card there says that beat rate where a figure would
be ("21600 bph Heard"). To read the other watch, set the beat rate to its
own, in the take just stopped or opened: its sound is read again at that rate
(#3692), and the first one's part is left out and named. A watch at twice or
half the take's beat rate can't be told apart. A take kept as its analysis
only while it was recorded names none.

## Recording stopped: recovery files retained

If keeping the sound or closing a recording fails, capture stops and the
app shows the scratch folder in a warning that stays for as long as that
session does; after New Session it can be dismissed, and the next Start
clears it. Those files may
contain incomplete audio or clock information. Save and Save Again
are unavailable for that session so an earlier saved take stays unchanged.
With the take in its own folder already, the warning names that folder alone and
how far the take is saved, and says how much is kept apart, to be offered at the
next start, where that is more than the last 5 s (#3868): as much as the next
start says the take lacks, both measured from the files on the disk (#4118).
`app.log` names the scratch folder, and anything that failed after the first
fault.
This is different from an input disconnect alone, after which the take can
still be saved. A Power Reserve Test whose sound input fails (or is unplugged,
or sends no sound, for 10 min) ends there as Stop would end it, its take kept with its
results: "Power reserve at least … The sound input failed while the watch still
ran" (#1882). An input that only stalls (the computer busy, a USB hiccup) is
waited out for as long as a watch is given without a beat, 10 min, and opened
again meanwhile, in any take (#4530), with the
status line saying so until sound arrives again. Any time lost is a break,
as after a sleep, and a late backlog is read as it is, so one stall never
ends a run of days (#2004). Where the input kept only the first of the sound,
the time lost comes after it (#3899).

A crash in the app's own work on a station while it records doesn't stop it: the
take goes on with a break there, no sound lost, the other stations are
untouched, and the status bar says so with the time (#3755). Three crashes in a
row, each within a minute of the last, stop that station's recording as a
failed write does, its sound so far kept in the folder shown.

Copy the folder shown in the warning to a location outside the app's
folder for unsaved sound before attempting manual recovery or cleanup; do
not treat it as a complete saved take. The next start also offers it back
as unsaved sound; with the take in its own folder, it says that this is a copy
of it, or what of the sound the take lacks. The app attempts to leave a
`RECORDING-ERROR.txt` note there and, with no take saved, reports if even that
write fails. New
Session and quitting leave the faulted folder on
disk. After resolving the storage problem, start a new session.
