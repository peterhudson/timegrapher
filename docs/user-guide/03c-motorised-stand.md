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

**Not yet:** a stand is paired with its microphone by menus. The app
doesn't yet find which microphone hears which stand.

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
| **Cable wind** | How far the rotation has wound the tilt cable: the rotation angle, with its full turns. |

The poses below are named by the hour at the bottom (**Hour Down**
names), as the stand vocabulary names them. The app shows each in your
**Position Names** setting ([chapter 24](24-settings-and-calibres.md)):
in the default names, 6D is Crown Right (CR).

| Pose | Rotation | Tilt | Seen from the front |
| --- | --- | --- | --- |
| **6D** | 0° | 0° | Dial toward you, 12 at the top, clamp on your right. Every angle is measured from here. |
| **3D** | +90° | 0° | 3 at the bottom, clamp at the bottom. |
| **12D** | +180° or −180° | 0° | 12 at the bottom, clamp on your left. |
| **9D** | −90° | 0° | 9 at the bottom, clamp at the top. |
| **Dial Up** | +90° | +90° | The dial faces the ceiling. |
| **Dial Down** | +90° | −90° | The dial faces the desk. |

12D can be reached either way: the two wind the tilt cable in opposite
directions.

The stand reaches Dial Up and Dial Down by rotating first, then tilting.

## Connect the Stand

1. Plug the controller into the computer and switch on the servos'
   power.
2. Open **Settings > Stations** (chapter 3) and press **Look for
   Stands**. It asks each controller which servos answer, and moves
   nothing. If it finds none, it says "No stand found." and why, such as
   only one servo answering.
3. A **Stand** row now shows under each station's **Microphone**. Pick
   the stand in its menu, on the station whose microphone is on that
   stand.

![Settings at Stations after Look for Stands found one stand, picked for Station 1, marks 1 to 5](images/stand-row.png)

The picture is the app's simulated stand, which stands in for a real
one when there is none to hand.

| Mark | Control | What it does | Why you'd use it |
| --- | --- | --- | --- |
| 1 | The caption | Such as **Not set up yet.**, **Set up.**, **Wiggling…**, or **Not connected:** with the controller and bus IDs. | To see whether the stand is ready. |
| 2 | **Stand** menu | **No Stand**, then each stand found, named **Stand A**, **Stand B** in the order of their controllers. Its hover names the controller and the servos' bus IDs. A stand another station has is greyed: one stand serves one station. | To tell the app which stand this station's watch sits on. |
| 3 | **Wiggle** | Turns the stand a few degrees and back. | To see which stand is which when there are several. |
| 4 | **Set Up…** | Opens the Set Up sheet (below). | Once, before the stand turns a watch. |
| 5 | **Look for Stands** | Asks each controller plugged in which servos answer. Moves nothing. | After plugging a controller in. |

- **Nothing moves on its own.** A stand moves only for Wiggle, Set Up
  and a test you start. Wiggle and Set Up move one stand at a time.
- **A station that is listening isn't moved:** Wiggle and Set Up… are
  greyed until you stop Listen, and the words under the Stand row say
  so.
- **A station keeps its stand** by the controller's USB serial number,
  so it stays paired when the controller goes into another USB port. A
  controller that reports no serial number is kept by its port.
- Until a look finds it, a stand a station keeps is **Kept Stand**, or
  **Kept Stand (not connected)** when its controller isn't plugged in.

## Set Up

**Set Up…** opens a sheet over Settings, titled with the stand and the
station ("Set Up Stand A · Station 1"). Its steps are across the top:
**Motors · Match · Check · Reach · Limits**. **Close** leaves at any step
and keeps what is done. Whenever the sheet closes, the servos' torque
goes off where the stand is.

**The servos move only from the jog buttons.** Never turn the head or a
servo by hand, even with the power off: a turn made while the app isn't
reading the stand can't be followed. Only the two manual joints are
turned by hand.

**Before you start:** if the app can't be sure how far the tilt cable is
wound, the sheet asks first (see [The Cable Wind](#the-cable-wind)).

### 1. Motors

![The Set Up sheet at Motors, asking what the second servo did, marks 1 to 7](images/stand-setup-motors.png)

| Mark | Part | What it does |
| --- | --- | --- |
| 1 | The title | The stand and the station. |
| 2 | The steps | The step under way stands out; those done are grey, those to come faint. |
| 3 | The question | Which servo just moved, by its bus ID. |
| 4 | The answers | **Tilted the Watch**, **Turned It on Its Dial** or **Nothing Moved**. |
| 5 | **Move It Again** | Moves the same servo again, a few degrees each way. |
| 6 | **My Stand Is Built Differently** | For a stand not built like the drawing (below). |
| 7 | **Close** | Leaves Set Up, keeping what is done. |

The app moves each servo a few degrees each way in turn, and asks what
it did. That tells it which servo is the rotation servo and which is
the tilt servo.

- **Nothing Moved** asks you to check the cable and power and press
  **Move Them Again**. The same answer for both servos asks you to move
  them again and watch each.
- **Copy From Another Stand…** shows once a stand is set up: it takes
  that stand's servos and directions now, and its limits for the Limits
  step. Match and Check still run, because each servo horn sits at its
  own angle. Use it for a second stand built the same way.
- **My Stand Is Built Differently** is for a stand not built like the
  drawing: after Motors, you teach it each position instead (below).

### 2. Match

![The Set Up sheet at Match: the drawing of the reference stand at 6D, the jog rows, Step, Speed and It Matches, marks 1 to 7](images/stand-setup-match.png)

| Mark | Part | What it does |
| --- | --- | --- |
| 1 | The steps | Match is under way, Motors done. |
| 2 | The drawing | The reference stand at 6D, as big as the window lets it be, with the green rotation-to-tilt lead leaving the top of the tilt servo. |
| 3 | The jog rows | Each servo's two ways (below). |
| 4 | **Step** | How far one press turns the servo. |
| 5 | **Speed** | How fast a button or arrow key held down keeps it moving. |
| 6 | **It Matches** | Keeps where both servos are as their 0°. |
| 7 | **Close** | Leaves Set Up, keeping what is done. |

The sheet draws the reference stand at 6D. Jog the real stand until it
looks like the drawing: the silver tube upright, the cradle level below
it, the crown in the clamp, the dial toward you with 12 at the top. Then
press **It Matches**: the app keeps that pose as both servos' 0°.

- **Drag** the drawing to turn the view: the stand turns with your hand.
  **Double-click** turns it back.
- **Jog:** each servo has a row of two buttons, its two ways: Rotation
  **Anticlockwise** and **Clockwise**; Tilt **Clamp Away From You** and
  **Clamp Toward You**.
- **Step:** **0.1°**, **1°**, **5°** or **15°**, how far one press turns
  the servo.
- **Speed:** **Slow**, **Medium** or **Fast**, for a button or arrow key
  held down, which keeps the servo moving until you let go.
- **Keys:** the → key jogs the rotation clockwise and the ← key
  anticlockwise; the ↑ key tilts the clamp toward you and the ↓ key away
  from you. **Space** stops.

### 3. Check

Press **Check**. The rotation servo turns the watch 45° clockwise, and
the drawing shows where it should be. Answer:

- **Yes**: it went as the drawing shows.
- **It Went the Other Way**: it turns back, takes that as this servo's
  way, and moves again.
- **Something Else**: back to Motors.

After **Yes**, the tilt servo does the same, 45° clamp toward you: at
6 down the dial turns to face your left. After its **Yes**, Reach comes
next.

### 4. Reach

The reach is how far the stand can rotate each way from 6 down before the
tilt cable is just taut. The app keeps it with its full turns, and keeps
the limits and every jog inside it.

- **The drawing** shows the stand as the app holds it now, seen from
  behind on your right, where the tilt cable shows. Drag to turn the
  view; double-click turns it back. Under it the app reads it back, such
  as "Read: rotation +340° (0 full turns), tilt 0°.", and names the
  position when the angles are one.
- **Jog the rotation** slowly clockwise, as seen from the front, until
  the tilt cable is just taut, and press **Reach Here**. Then do the
  same anticlockwise. Here only the rotation jogs, at **Slow**, **0.1°**
  or **1°** a step.
- **The jog goes no further than 350° each way here.** If the tilt
  cable isn't taut by then, press **Reach Here** there.
- **If the cable pulls,** the step stops and the servo lets go: the
  sheet says "It stopped: the tilt cable may be taut that way." Jog back
  one step; then **Reach Here** keeps where it is.
- **If the tilt cable is wound a full turn or more,** the sheet says how
  far and asks you to jog the rotation back to 6 down the way it came before
  you keep a reach or limits.
- The line beside **Reach Here** says what is kept so far, each way.
  **Next** goes on to Limits once both ways are kept.

### 5. Limits

The limits are the farthest each servo may turn, each way, from 6D.
They sit inside the stand's reach: how far it can rotate each way from
6D before the tilt cable is taut (below).

- **Jog** each servo to where you want a limit and press that limit's
  **Set Here**, or type the angle. **Now** shows where the servo is.
  The rotation's jogs stop 10° inside its reach.
- The reach kept on the Reach step shows under the jog rows.
- Under the table the app says which positions or Dynamic Poise stops
  the limits miss, or "These limits reach every position and poise
  stop."
- **Finish** keeps the limits and turns the stand back to 6D. The sheet
  says it is set up, and **Done** closes it.

**Reach is not limits.** The reference stand can rotate about 340°
clockwise and about 340° anticlockwise from 6D before the tilt cable is
taut. Today each servo's two limits must still span less than a full turn
in all, with a gap of at least 10° between them that the stand never
enters, because the app reads one turn of each servo. That is enough for
every position and the eight Dynamic Poise stops.

### A Stand Built Differently

With **My Stand Is Built Differently** chosen, Motors leads to **Reach**
and then **Teach**, instead of Match, Check and Limits. On Reach the
angles are from where teaching started. On Reach the jogs are − and +,
as on Teach.

- Jog the stand to each position in the list and press its **Save
  Here**. The jog buttons are **−** and **+**, by the angle the rows
  show, since the app can't know which way your stand turns the watch.
- Each row says **Saved** with both servos' angles, or **Not yet**.
- **Finish** keeps the positions saved.
- **Not yet:** a stand taught this way doesn't yet turn the watch in a
  test. The test says why, and you turn the watch by hand.

### A Stand Outside Its Limits

If a stand set up before is now outside its limits, probably turned by
hand while off, Set Up… opens on that first. It names the button that
brings the stand back between its limits. Once it is back, **Go On to
Motors** sets the stand up again from the start.

## The Cable Wind

The rotation winds the tilt cable round its axis, a turn for every full
turn of rotation. The cable stays wound through a restart, a crash and
power off, so the app keeps the cable wind too.

- **While Set Up is open** the app reads the stand every 20 ms and
  follows every turn, past each full turn. It keeps the cable wind as it
  goes, so it is still known after the sheet closes.
- **When Set Up opens again,** the app reads the stand and checks it
  against the cable wind it kept. If they agree and nothing else is
  possible, it goes on. If another turn is within reach, the sheet draws
  the stand as the app holds it, reads it back, and asks you to compare
  it with the real stand and say which it is.
- **If the cable wind isn't known,** the sheet says so, and the rotation
  jogs only at **Slow**, **0.1°** or **1°** a step, stopping if the cable
  pulls. Jog it back to 6 down the way it came, with the tilt cable wrapped
  round nothing, and press **It's at …, Cable Unwound**, which names 6
  down in your Position Names setting. Until then
  Check, Reach Here and Finish are refused.

---

Previous: [Using a Weishi-Type Stand](03b-weishi-type-stand.md) ·
Next: [The Reference Stand](03d-diy-reference-stand.md)
