# 3c. A Motorised Stand

A **motorised stand** holds the microphone and the watch on two servos,
so the app can turn the watch to each position itself: for the Positions
Test, the Dynamic Poise Test and a test plan. Each servo's torque is
off while the watch is measured, so the servos aren't driving while the
app listens.

This page connects a stand to a station and sets it up. The stand the
app is drawn for, and how to build one, is in
[chapter 3d](03d-diy-reference-stand.md). How the stand turns the watch
in a test is in [chapter 20](20-positions-test.md#on-a-motorised-stand),
[chapter 20b](20b-dynamic-poise-test.md#on-a-motorised-stand) and
[chapter 20d](20d-test-plans.md).

**Find Stands**, in **Settings > Stations**, finds the stands, and its
**Find Pairs** finds which microphone hears which: it wiggles one stand
at a time while the free microphones listen, and keeps no pair
until you say so.

## The Words

Every direction on this page is **as seen from the front**: you sit on
the side the rotation servo's round horn faces, as you look at a wall
clock. The full set of words is the
[stand vocabulary](../reference/stand-vocabulary.md).

| Word | What it means |
| --- | --- |
| **Rotation servo** | The servo on the stand's riser. It turns the whole head about a level axis that runs from front to back. |
| **Tilt servo** | The servo the rotation carries round. It turns the silver tube about its own length. |
| **Head** | Everything the rotation servo turns: the tilt servo, silver tube, cradle, clamp and watch. |
| **Clockwise, anticlockwise** | The rotation's two ways, as seen from the front. Clockwise is +. |
| **Clamp toward you, clamp away from you** | The tilt's two ways. Toward you is +. |
| **Controller** | The USB board that drives both servos. |
| **Tilt cable** | The short cable from the rotation servo to the tilt servo. The rotation winds it round. |

The poses below are named by the hour at the bottom (**Hour Down**
names), as the stand vocabulary names them. The app shows each in your
**Position Names** setting ([chapter 24](24-settings-and-calibres.md)):
in the default names, 6 Down is Crown Right (CR).

| Pose | Rotation | Tilt | Seen from the front |
| --- | --- | --- | --- |
| **6 Down** | 0° | 0° | Dial toward you, 12 at the top, clamp on your right. Every angle is measured from here. |
| **3 Down** | +90° | 0° | 3 at the bottom, clamp at the bottom. |
| **12 Down** | +180° or −180° | 0° | 12 at the bottom, clamp on your left. |
| **9 Down** | −90° | 0° | 9 at the bottom, clamp at the top. |
| **Dial Up** | −90° | −90° | The dial faces the ceiling, 12 on your left, the watch held away from the servos. |
| **Dial Down** | +90° | −90° | The dial faces the desk. |

12 Down is reached clockwise, at +180°. The rotation turns from −163.75°
to +186.25°, never a full turn, so the tilt cable is never wound round
more than once (see [Why the Stand Never Turns a Full Turn](#why-the-stand-never-turns-a-full-turn)).

The stand reaches Dial Up and Dial Down by rotating first, then tilting.

## Connect the Stand

Plug the controller into the computer and switch on the servos' power.
The app looks for stands every few seconds, without opening or moving
one. When a stand no station has is plugged in, it opens the pairing screen.
Close the screen once, and it stays closed for that stand the next time you
start the app. **Find Stands** opens it again (below). A stand on a
**Check tile** (below) is asked about at every start until Find Pairs has
checked it.

**With one stand and one free microphone** there is nothing to find: the
screen shows the two together already, and nothing moves. Press **Pair
Only** or **Pair and Set Up** (below).

**With more**, the app can't tell which microphone sits on which stand.
**Find Pairs** moves each stand and listens for it:

![The pairing screen: two stands found, neither paired yet, marks 1 to 5](images/stand-pairing.png)

| Mark | Control | What it does | Why you'd use it |
| --- | --- | --- | --- |
| 1 | The question | "Find which microphone hears each stand?" | |
| 2 | **Find Pairs** | Turns each stand a few degrees and back, one stand at a time, while every free microphone listens. | So you needn't trace cables or know which port is which. |
| 3 | A stand's tile | The stand, and where it has got to: "Not paired yet.", "Waiting", "Wiggling…", "Wiggled", then the station and microphone that heard it. | To see which stand is which: watch the one that moves. |
| 4 | How many are paired | Such as "1 of 2 paired". | |
| 5 | **Not Now** | Closes the screen. | To time a watch first. |

The pictures on this page are the app's simulated stands, which stand in
for real ones when there are none to hand.

When every stand has moved, choose:

- **Pair Only** keeps each stand with the station whose microphone heard
  it.
- **Pair and Set Up** does the same, then runs Set Up (below) for each
  new pair in turn.

No pair is kept until you press one of these, or **Pick by Hand** (below).
A microphone with no station that hears a stand gets a new station.

- **"Couldn't tell"** means no one microphone clearly heard that stand.
  **Wiggle Again** tries that stand once more. **Pick by Hand** keeps the
  pairs already heard and opens **Settings > Stations**, where you choose
  this one in its station's **Stand** menu.
- **A Check tile** is for a stand the app has paired before but can't
  tell from another just like it. Find Pairs checks which is which.
- **A watch's take goes on.** Find Pairs leaves its microphone alone,
  but stops a Quick Listen, and doesn't start it again. **Pair and Set
  Up** stops a Quick Listen on that station too. On a Check tile whose
  station is timing a watch, **Stop and Find** stops that take first.

**To open the screen yourself**, press **Find Stands** in **Settings >
Stations**. If it finds none, it says "No stand found" and why, such as
"Only one servo answers on … (bus ID 1); a stand has two." "Couldn't look
for every stand" means a stand's USB port couldn't be opened, for example because another program is using
it. The app asks about that stand again the next time it starts.

### Naming the Stand

A stand has no name of its own. Until it is paired it is **Stand A**,
**Stand B** and so on; once paired it goes by its station's name. So name
the station: click its name on its card in **Settings > Stations** and
type, say, "Left Stand". The tabs, the pairing screen and All Clear then
all say Left Stand. Tape of the station's colour on the stand helps too.

### The Stand Row

Once a stand is found, each station's card has a **Stand** row.

![A station's card in Settings at Stations, with its Stand row, marks 1 to 3](images/stand-row.png)

| Mark | Control | What it does | Why you'd use it |
| --- | --- | --- | --- |
| 1 | **Stand** menu | **No Stand**, then each stand found. This station's own is **This station's stand**; one another station has is greyed and named by it (**Station 2's stand**); a free one is **Stand A**. Its hover names the controller and the servos' bus IDs. | To pair a stand by hand, or take one off a station. |
| 2 | The caption | Such as **Not set up yet.**, **Set up.**, or **Not connected:** with the controller and bus IDs. | To see whether the stand is ready. |
| 3 | **Set Up…** | Opens the Set Up sheet (below). | Once, before the stand turns a watch. |

- **Nothing moves on its own.** A stand moves only for Find Pairs, Set Up,
  a test or plan you start, and a position you pick on the Current
  Position card, listening or not. Find Pairs and Set Up move one stand at
  a time.
- **Set Up during a take:** Set Up… on a station that is listening
  holds that stand, as the E-STOP holds it, and the take goes on.
  Nothing heard from the click until the watch has settled again
  counts, and a test measuring on it waits. When Set Up closes, the
  stand turns back to the position the test or the Current Position
  card had (asking first whether it matches its drawing, if the app
  lost track of it), the watch settles, and the test goes on. If Set Up
  changed the stand's zero, direction or limits, the position it was
  measuring is measured again in full. If the stand can't turn back,
  listening stops, and the status bar says why. If you close Set Up
  before the end and the stand isn't set up, a test stops, and
  listening without a test goes on: nothing counts until you pick where
  the watch is on the Current Position card. If Set Up moved nothing,
  listening goes on. Other stations aren't touched.
- **A station keeps its stand** by the controller's USB serial number,
  so it stays paired when the controller goes into another USB port. A
  controller that reports no serial number is kept by its port.
- **A paired stand that is unplugged** stays in its station's menu as
  **This station's stand (not connected)**.

## Set Up

**Set Up…** opens Set Up over the whole window. Its header says **Set
Up** and the station's name, with the steps across the middle, **1
Which Motor · 2 Match · 3 Try It**: those done and the one under way in
the accent colour, those to come light grey. In a narrow window it says
"Step 2 of 3" instead. **Close**, at the top right, leaves at any step
and keeps what is done. A click outside the sheet stops a stand that is
moving; with none moving, it closes Set Up as **Close** does. Whenever
Set Up closes, the servos' torque goes off where the stand is.

**The servos move only from the app.** Never turn the head or a servo by
hand, even with the power off. Only the two manual joints are turned by
hand.

### 1. Which Motor

![Set Up at Which Motor: four pictures of the stand, each moving one way, marks 1 to 5](images/stand-setup-which-motor.png)

| Mark | Part | What it does |
| --- | --- | --- |
| 1 | The steps | Which Motor is under way. |
| 2 | The question | What the real stand just did. |
| 3 | The pictures | Each moves the drawing one way. Tap the one that moved like your stand. |
| 4 | **Nothing Moved** | Says to check the controller cable, the tilt cable and the controller's power. |
| 5 | **Move It Again** | Moves the same motor out and back again now. |

The stand moves one motor a little way out and back, and again every
few seconds until you pick. Watch the real stand from the front, then tap the picture
that moved the same way: **Turned clockwise**, **Turned anticlockwise**,
**Clamp came toward you** or **Clamp went away from you**. That tells
the app which motor turns the watch on its dial, which tilts it, and
which way each goes. The other motor moves next, with only its two
pictures.

A new stand on the same bus IDs as one already set up starts at
Match with its motors copied, and says which station's stand they came
from ("Motors copied from Station 2."). **Ask me instead** goes back to
Which Motor.

**On a stand already set up,** other answers here than last time undo its
Set Up: close the sheet before Try It's end and the stand is not set up,
though it was before.

### 2. Match

![Set Up at Match: the reference stand at 6 down and the column beside it, marks 1 to 4](images/stand-setup-match.png)

| Mark | Part | What it does |
| --- | --- | --- |
| 1 | The drawing | The reference stand at 6 down, as big as the window lets it be. |
| 2 | The jog pad | Turn the watch on its dial, or tilt the clamp toward you or away from you. |
| 3 | **Step** | How far a tap moves the stand: 0.1°, 1° or 10°. |
| 4 | **It Looks Like This** | Keeps where both motors are as 6 down, then tries it. |

If the app knows where your stand is, it first turns it to 6 down, the
pose in the drawing, and says "Turning to 6 Down…"; **It Looks Like This**
waits until it is there. Otherwise, or if it still doesn't match:

Make your stand look like the drawing: the silver tube upright, the dial
toward you with 12 at the top, and the tilt cable not wrapped round anything.
For a perfect match, lay a phone level on the cradle.

- **Tap** a jog button to move the stand one step; **hold** it to keep
  moving, and let go to stop. Pick the step for a fine match: 0.1° is
  about the smallest turn a servo makes, so a single 0.1° tap may not
  show, but the next one the same way catches it up.
- **Keys:** → and ← turn the watch on its dial; ↑ tilts the clamp toward
  you and ↓ away from you. **Space** stops.
- **Drag** the drawing to turn the view; **double-click** turns it back.

Then press **It Looks Like This**. If you stop it before it finishes, the
stand may need Set Up again before it turns the watch: finish Match and
Try It.

### 3. Try It

![Set Up at Try It: the drawing following the stand, and the question, marks 1 to 3](images/stand-setup-try-it.png)

| Mark | Part | What it does |
| --- | --- | --- |
| 1 | The drawing | Follows the real stand, with what it is doing now. |
| 2 | **Yes, the Same Way** | Keeps the stand's limits and closes Set Up. The stand is set up, and the Current Position card says 6 down, where it is. |
| 3 | **No** | Goes back to Which Motor. |

The stand turns to 10:30 Up (4:30 Down where **Position Names** is Hour
Down), tilts the clamp toward you, then comes back to 6 down, and the
drawing moves with it. If your stand moved the
same way, press **Yes, the Same Way**: Set Up closes, and the station
card says "Set up." under its Stand row. **No** turns the motors' torque off and goes
back to Which Motor.

The stand's limits are the farthest each servo may turn, each way, from
6 down: −163.75° to +186.25° for the rotation and ±95° for the tilt.
That reaches every position and the 16 Dynamic Poise stops, with 5° to
spare past dial up and dial down. Each servo's two limits span less than
a full turn, with a gap of at least 10° between them that the stand
never enters.

### The E-STOP During Set Up

**Esc** stops the stand at any step. After it, nothing moves by itself:

- **At Which Motor** the repeated moves stop. Press **Move It Again**, or
  tap a picture, to go on.
- **At Match** the stand moves again only when you tap or hold a jog
  button, or press **It Looks Like This**.

You can finish Set Up meanwhile. The stand still counts as held once Set
Up closes, until you press **All Clear…**
([below](#e-stop-and-all-clear)).

### A Stand Outside Its Limits

If a stand set up before is now outside its limits, Set Up… opens on
that first. It names the button that
brings the stand back between its limits. Once it is back, **Go On to
Which Motor** sets the stand up again from the start.

## When the App Asks if the Stand Matches

Before a stand turns the watch for the first time since the app started,
the app asks "Does Station 1's stand match its drawing?". It asks
whatever was to turn it: a test, a test plan, or a position picked on the
Current Position card. It is normal, and asked once for each stand. The
app asks again only if it loses track of the stand, such as when the
controller was unplugged, a turn or a Find Pairs wiggle failed, an E-STOP
stopped it part way through a turn, or it was turned by hand past the end
of its range.

**Why it asks:** the servos report their own angles, but nothing on the
stand senses its two manual joints, the silver tube and the cradle. If
one has been turned by hand, every position would be wrong and the app
couldn't tell.

Check the real stand against the drawing, and the three lines beside it:

- "The stand is where the drawing shows it."
- "The silver tube and the cradle are locked."
- "The lead from the rotation servo to the tilt servo runs free."

Then:

- **Yes, It Matches** lets the stand turn. Keep the silver tube and the
  cradle locked from then on, even while you change the watch, since the
  app might not ask again until it restarts.
- **No, Open Set Up** turns nothing. What was to turn the stand stops,
  and Set Up opens at Match.

## When the Position Isn't Known

The app can't know where a stand is until it turns. After you open the
app, after a turn that failed, or after you close Set Up before the end,
the Current Position card says **Not known**. Pick a position there and
the stand turns to it. A stand you plug in later is found by itself, and
is not known either.

If Set Up moved the stand and you closed it before the stand was set up,
the stand can't turn yet: turn the watch by hand, and pick where it is.

While you listen, the app checks every 5 seconds that the stand still
holds the watch where the card says. If it was knocked, the position is
**Not known** from the last good check on, until you pick one. A test
that stays in one position isn't checked this way.

If the stand was knocked past the end of its range, it doesn't turn,
since that could wind its lead round it. The app says "the stand may have
been turned past the end of its range." Turn it to 6 down by hand, with
the lead not wound round it. Then start a test and press **Yes, It
Matches** when it asks, or do Match in **Set Up…**.

You can listen before that, but no figure shows: the cards say **Position
Not Known**, and the strip hatches the time. Figures start once the
position is known and the watch has settled. What was heard before
stays out of every figure. A take saved before you pick names no
position.

**A position picked with the ‹ › buttons, or Ctrl + arrow keys (Cmd +
arrow keys on a Mac),** doesn't turn the stand at once: it waits
1.5 s after the last step, so you can step past several. **Enter**, or a pick from the menu, turns it at once.

## The Stand Pane

The Stand icon in the icon bar, after the Scope's (left off a narrow
window, so the station tabs stay as they are), or **View > Stand**,
shows the servo stand of the station on show, drawn as
the app believes it is: at the position on the Current Position card,
by its Set Up, as large as the pane allows. Check it against the real
stand at a glance. Beside the drawing, or under it where that makes the
drawing larger, are the station's stand, where it is in words, and its two
angles while it is still ("Still · rotation +90°, tilt 0°"),
or **Turning** while it moves; **Not known until Set Up** before its Set
Up; or
**Not connected** when its controller isn't plugged in; or **Held by
E-STOP**. A set-up stand's position reads **Not known** until the stand's
first turn since the app started gets there, with where it is going under
it ("Turning to Dial Down…"). Before that turn, the drawing's place says
"Pick a position on the Current Position card. The stand turns there and
is drawn here." When the stand is drawn, the pane also has the line "If the real stand
doesn't look like this drawing, click Set Up.", and while the station
listens, "The take keeps recording."
Drag the drawing to turn the view; double-click for the front.

While the stand turns, the drawing turns with it, at the angles its
servos report. If the stand doesn't get there, the drawing stays where
the servos last were, its position reads **Not known**, and the pane says
"Pick a position on the Current Position card to turn the stand there."

The pane's toolbar has, from the left:

- **Set Up…** opens the stand's Set Up.
- **On Drawing** puts Details over the drawing, which suits a small pane:
  Rotation's values at the left edge, Tilt's at the right. Rest the
  pointer on a value for its name.
- **Read Every** sets how often Details reads the servos while the stand
  is still: **After Turns**, **1 s**, **5 s** (as it starts out), **30 s**
  or **1 min**. They are read as the stand turns, and after each turn,
  whichever you pick.
- **Copy Details** copies all Details has, with the stand's Set Up
  settings and the app's version, for a bug report.
- **Details**, the "i" at the right, shows what the two servos report.

**Details** starts with the values that change: where the app believes
each servo should be, where it reads, its count, torque, whether it is
moving, faults, speed, load, the heaviest load of its turns since you
opened the app, current, voltage and temperature. A value on blue has just
changed. Then come its limits, its bus ID, its versions, its own fault
limits, and whether its own overload protection is on and at what figures,
with the controller and when it was read.

The pane only shows the stand: the Current Position card moves it.
Esc, or the card's red button, stops every stand (E-STOP). For a
station with no servo stand its icon and its View menu item are greyed
("Only for a station with a servo stand").

## E-STOP and All Clear

**Esc**, anywhere in the app, is the E-STOP: every stand on every
station stops where it is and stays held. That is all **Esc** does:
it closes none of the app's own menus or sheets, and with no stand
paired it does nothing. The red **Stop** button on the
Current Position card of a stand that is turning does the same as
**Esc**. A jog button or key still held
down does nothing more until you let go and press it again. Takes keep recording. The
status bar shows a red **E-STOP** chip; click it, or the held station's
red **All Clear…** button, for **All Clear**. Untick any stand to
keep it held, then **Resume**: each stand finishes its turn, settles, and
its test goes on. For a stand stopped part way through a turn, the app
first asks again whether it matches its drawing. A position held part
way through measuring settles, then measures the time it had left, so it still gets its whole time.
In a test plan, a Cycle **for a time…** gets the held time back too. A
time counted from Start Plan doesn't move: a Cycle **until hours after
winding…** that falls due while held ends at All Clear, and a 24 Hours
After step starts once the stand has settled after it.

If the window stops answering, a stand part way through a turn holds
still until it answers again. To stop it for certain, switch off the
servos' power supply. While an Open or Save dialog is open, Esc
closes the dialog and the stand keeps turning: press Esc again once it
has closed.

A row can be ticked once the app has read back where its stand stopped:

| The row says | What it means | What to do |
| --- | --- | --- |
| **Reading where it stopped…** | The app is reading the stand's servos. | Wait a moment. |
| **Not known**, and "The stand couldn't be read back (…). Set Up first" | The app doesn't know where the stand is, and won't turn it. | Open **Set Up…** first. |
| **Not connected** | The stand's controller isn't plugged in, so it can't turn. | Plug it in and it is read again, or click **Resume** to go on listening without it. If Set Up had moved the watch, **Resume** stops listening. |
| "Not yet at Dial Up", "Between Dial Up and Dial Down" | The stand was stopped part way through a turn. | **Resume** asks again if the stand matches its drawing, then finishes the turn. |
| "Free listen: nothing to resume" | The station runs no test, and its stand wasn't turning. | **Resume** lets the stand turn again. |

Esc also stops **Find Pairs**: the stand wiggling stops, no other stand
moves, and nothing is paired. While any stand is held, Find Pairs, a
station's **Stand** menu, Start Test on that station and Remove Station
wait for All Clear.

## Why the Stand Never Turns a Full Turn

Each servo reads its angle within one turn: past its seam, count 4095
back to 0, a reading can't say how many turns it has made. So Set Up
puts each seam in the gap between the servo's limits, and no move
crosses it. One reading then always gives the angle, and the tilt cable
is never wound round more than once. A jog that would cross a seam
moves nothing, and the sheet says so: "The rotation goes no further this
way: past here the stand can't tell its angle. Press Anticlockwise to go
back." After Match the tilt also jogs no further than 95° either way,
and the sheet says that too, as it does at any limit a servo keeps.

## What the App Says

| The app says | What it means | What to do |
| --- | --- | --- |
| "No free microphone to listen on. Plug one in, or stop a watch's take." | Find Pairs needs a microphone no watch's take is using. | Plug one in, or stop a take. |
| "Left out USB PnP Sound Device: it sent no sound." | That microphone sent nothing while Find Pairs listened, so it couldn't be matched to a stand. | Unplug it and plug it in again, then **Wiggle Again**. |
| "Couldn't wiggle: …" | The stand didn't move, for the reason given. | Check its power and cables, then **Wiggle Again**. |
| "Held by E-STOP. To find pairs, click Not Now, then All Clear…" | A stand is held, so none is moved. | Do what it says, then **Find Stands**. |
| "Held by E-STOP: All Clear first" | In a greyed control's hover: it waits for All Clear. | Press **All Clear…** in the status bar. |
| "In use: stop the test or plan, or wait for the stand to stop turning" | The Stand menu can't change under a test or a turn. | Stop the test, or wait. |
| "The motor on bus ID 2 didn't move. Check the controller cable, the tilt cable and the controller's power, then press Move It Again." | Set Up told that servo to turn, and it didn't. | Do what it says. |
| "Couldn't open the stand: …" | The controller's USB port didn't open: it is unplugged, or another program has it. | Plug it in, or close the other program. |
| "the stand isn't set up yet: Set Up was never done, or was closed before Match. Open Set Up and finish Match" | The stand has no 6 down to turn from. | Finish **Set Up…**. |
| "nobody has said the stand matches its drawing since the app started or last lost track of it" | The question above wasn't answered with Yes. | Start the test again and press **Yes, It Matches**. |
| "the stand's tilt servo stopped at …, short of …: something may be in its way. The stand stopped with its torque off" | The servo couldn't finish its turn. The position is **Not known** now. | Clear the cable or whatever is in its way, then pick a position. |
| "the stand's rotation servo came to rest at …, more than 2° from … where it was sent, so the stand stopped with its torque off" | The head sagged or was pushed once it arrived. | Check the clamp and the bolts, then pick a position. |
| "the stand's tilt servo is outside its limits" | It was turned past them, such as by hand. | Open **Set Up…** ([A Stand Outside Its Limits](#a-stand-outside-its-limits)). |
| "its controller isn't connected (…)" | The controller is unplugged or has no USB power. | Plug it in. The app finds it by itself. |
| "it stopped answering" | The servos no longer reply. | Check their power supply and cables. |

---

Previous: [Using a Weishi-Type Stand](03b-weishi-type-stand.md) ·
Next: [The Reference Stand](03d-diy-reference-stand.md)
