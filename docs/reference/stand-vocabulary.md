# Servo stand vocabulary

The one set of words for a motorised stand's geometry (#3098). Every
direction, axis, pose and angle that the app, the CLI, the MCP server, the
docs, an agent or a person helping at the bench gives about a stand uses
these words, each with the one meaning given here. A word in
[Never say](#6-never-say) is never used. Where text elsewhere differs from
this page, this page wins and the other text is changed.

The stand is the reference design of #3030 (rotation servo on the stand
base, tilt servo carried by it, watch held crown toward the clamp). The
angles below come from core's `stand::geometry` (`ways`, `upright`) and
the positions in `session::Position`; this page only puts them into words.

## 1. The viewpoint: from the front

**Every direction is as seen from the front.** Never from above, from
behind or from the side.

- **The front** is the side the watch hangs on: the side the rotation
  servo's round horn (the disc the tilt servo is bolted to) faces. The
  cradle and silver tube are on that side too. You sit there, facing the
  stand.
- **From the front** means you look along the rotation axis at the horn,
  as you look at a wall clock. At 6 down (section 4) you then see the watch's
  dial face on, 12 at the top.
- **Your left, your right**: your own left and right as you sit at the
  front. Never the watch's left or the stand's left.
- **Toward you, away from you**: toward the front, toward the back.
- **Up, down**: toward the ceiling, toward the desk. Only for where
  something points or faces ("the dial faces up"), never for a direction
  of rotation.

## 2. The parts

| Word | What it is |
|---|---|
| **stand base** | The U-shaped tube frame on the desk. |
| **riser** | The upright post on the stand base that carries the rotation servo. |
| **rotation servo** | The servo on top of the riser. Its round horn faces the front. It does not move. |
| **tilt servo** | The servo bolted to the rotation servo's horn. The rotation carries it round. |
| **silver tube** | The microphone's metal tube, held by the tilt servo's bracket. |
| **brass cap** | The brass end of the silver tube; the microphone cable leaves from it. |
| **cradle** | The black block at the other end of the silver tube that the watch lies on. |
| **pickup** | The contact on the cradle that the watch touches. |
| **clamp** | The spring clamp on the cradle that holds the watch by its crown. |
| **controller** | The USB board the controller cable plugs into. |
| **USB cable** | From the controller to the computer. It never winds. |
| **controller cable** | Cable 1: from the controller to the rotation servo. The rotation servo does not move, so it never winds. |
| **tilt cable** | Cable 2: from the rotation servo to the tilt servo. The rotation carries its tilt servo end round, so it winds (section 5a). |
| **microphone cable** | Cable 3: from the brass cap to the computer. |
| **head** | Everything the rotation servo carries round: tilt servo, silver tube, cradle, clamp and watch. |
| **manual joints** | The two joints a person turns by hand: the **silver tube joint** (the seam partway along the silver tube, where its cradle end turns about the tube's length) and the **cradle joint** (where the cradle tilts on the end of the silver tube). No servo turns or follows them. |
| **I mark** | A capital I, with a cross bar at each end, drawn with a marker across the silver tube joint while the joints are set: half on each side of the seam (section 8). |
| **pad** | The small black pad on the end of the silver tube that the cradle rests on when the cradle joint is set. |

To a user, a servo is named by what it does (rotation servo, tilt
servo), never by number. The **bus ID** (the number a servo answers to on
the cable) is named only where the user must tell two servos apart in
Set Up's Motors step or in the CLI.

## 3. The two axes and their signs

| | Rotation | Tilt |
|---|---|---|
| **Turned by** | rotation servo | tilt servo |
| **Axis** | Level, front to back, through the centre of the rotation servo's horn. It never moves. | Along the silver tube's length. The rotation carries it round: upright at 6 down and 12 down, level left to right at 3 down and 9 down. |
| **What moves** | The whole head rotates about the rotation axis. | The silver tube turns about its own length, carrying the cradle and the watch. |
| **+ (positive)** | **Clockwise as seen from the front**: the way a clock's hands go. | **The way that brings the clamp toward you from tilt 0.** At 6 down the dial turns to face your left; at 3 down it turns to face up; at 9 down it turns to face down. |
| **− (negative)** | **Anticlockwise as seen from the front.** | **The way that takes the clamp away from you from tilt 0.** At 6 down the dial turns to face your right; at 3 down it turns to face down; at 9 down it turns to face up. |
| **Angle 0** | At 6 down (section 4). | The dial faces the front, whatever the rotation. |

"Clockwise" and "anticlockwise" are said only of the rotation, and always
with "as seen from the front" the first time in a message. The tilt is
described by where the clamp goes or where the dial ends up facing, never
by clockwise or anticlockwise.

## 4. Poses

A **pose** is where both servos are: a rotation angle and a tilt angle.
A **position** is the watch's position for a measurement. **The app and
an agent name a position in the user's Position Names setting** (Crown,
Hour Up, Hour Down or Pendant, #1994): the same pose is CR, 12H, 6 down or
PR. (The CLI's `stand move` text names a position as it was typed; see
the agents-only words in section 5b.) **This page writes positions in Hour Down names**,
the hour at the bottom (the owner's setting): **6 down** means the 6 is at
the bottom. Each upright position is a rotation with tilt 0; Dial Up and
Dial Down need the rotation at 3 down or 9 down first and then the tilt.

**Every rotation angle in the table can also be reached a full turn the
other way** (3 down is +90° or −270°; 9 down is −90° or +270°). The stand takes
the one inside its limits, and a read-back names the angle it took:
"9 down at +270°". The table gives the angle nearest 0°.

| Pose | Rotation | Tilt | Seen from the front |
|---|---|---|---|
| **6 down** | 0° | 0° | Dial faces you, 12 at the top, 6 at the bottom, clamp on your right, silver tube upright with the brass cap at the top. Set Up keeps 6 down as both servos' angle 0. |
| **4:30 down** | +45° | 0° | Dial faces you, 4:30 at the bottom. |
| **3 down** | +90° | 0° | Dial faces you, 3 at the bottom, clamp at the bottom, 12 on your right. |
| **1:30 down** | +135° | 0° | Dial faces you, 1:30 at the bottom. |
| **12 down** | +180° or −180° | 0° | Dial faces you, 12 at the bottom, clamp on your left. |
| **10:30 down** | −135° | 0° | Dial faces you, 10:30 at the bottom. |
| **9 down** | −90° | 0° | Dial faces you, 9 at the bottom, clamp at the top, 12 on your left. |
| **7:30 down** | −45° | 0° | Dial faces you, 7:30 at the bottom. |
| **Dial Up** | +90° | +90° | Dial faces up. At rotation +90°, tilt +90°: 12 on your right, clamp toward you. Also reached at rotation −90°, tilt −90°: 12 on your left, clamp away from you. |
| **Dial Down** | +90° | −90° | Dial faces down. At rotation +90°, tilt −90°: 12 on your right, clamp away from you. Also reached at rotation −90°, tilt +90°: 12 on your left, clamp toward you. |

- The rule for an upright position: rotating clockwise by an angle brings
  to the bottom the hour that was that angle round from 6 toward 3 (4:30
  for +45°). In degrees, the hour h (h = 7.5 for 7:30) comes to the
  bottom at rotation 180° − 30° × h, give or take full turns.
- **12 down** is the one upright position whose two angles (+180° and −180°)
  are both within half a turn of 6 down, so either can be inside a stand's
  limits; they wind the cables in opposite directions. Always say which:
  "12 down at +180°". For Dial Up and Dial Down, say which way by giving both
  angles.
- **Park** is where the stand waits when it is not in use: **Dial Up at
  rotation +90°, tilt +90°** (#3125). Park is not 6 down. 6 down stays both
  servos' angle 0, the pose where the tilt cable is unwound, and the pose
  a person jogs back to (guarded jogs, section 5a) when the cable wind is
  not known. From park
  the stand can also be used by hand: a person turns the manual joints to
  move the watch through positions and leaves the servos alone. Before
  the servos move a watch, the manual joints go back so that, at park,
  the dial faces up with 12 on your right: the joints are **set**
  (section 8). Every pose the servos reach assumes that, and no servo
  moves until a person has checked it against the model picture.
- Every other naming convention names the same positions; JSON keeps its
  stable codes. In the app, 6 down and every other pose is shown in the
  user's Position Names setting, and an agent speaks to a person in that
  person's setting (to the owner, Hour Down). Only the words for angles,
  axes, directions and cables on this page are the same for every user.

## 5. Angles, full turns and limits

### 5a. The cables and the cable wind

The servos are chained: controller cable to the rotation servo, tilt cable
on to the tilt servo. Name each cable by these names, never "the servo
cable".

- **The cable wind** is the rotation angle with its full turns. Every
  degree of rotation winds the **tilt cable** round the rotation axis by
  that much. **Unwinding** is rotating back the way it came: anticlockwise,
  as seen from the front, from a + cable wind; clockwise from a − one.
  The microphone cable winds with it too, but it is long and slack; the
  tilt cable is short and springy and is the one at risk.
- **Reach**: how far the rotation can go each way from 6 down, with the tilt
  cable unwound at 6 down, before the tilt cable is taut. It is a fact about
  the stand, found while following, on Set Up's Reach step, with guarded
  jogs (below). On the reference stand it is about
  **340° clockwise and 340° anticlockwise** from 6 down, so about 680° from
  one end to the other: almost a full turn each way.
- **Reach is not limits.** The rotation's limits (section 5b) are chosen
  inside the reach each way, and today they also span less than a full
  turn in all, because the app reads one turn of the encoder and needs a
  gap. Every position and a Dynamic Poise's eight 45° stops fit in that.
  The tilt cable can't
  slide freely round things: it must never wrap round the **controller
  cable** or the **riser**, and on rare moves it can snag on the
  **cradle**.
- **The cable wind is physical, and the software must never lose track of
  it** (the owner, 10 Dec, #3099): the cables stay wound through a
  restart, a crash and power off. Software can know it from a servo's
  count only inside set limits (less than a full turn) and only if
  nothing turned the stand while not followed (a hand move, a move while
  off); otherwise only by following every move (section 7, step 6). **The
  requirement:** if the cable wind is ever not known, the only moves are
  guarded jogs of the rotation (and tilt jogs). The person jogs it back the
  way it came to 6 down, watching that the tilt cable is wrapped round
  nothing, then tells the stand it is at 6 down with the cable unwound. A
  guessed cable wind is never used. Nobody turns a servo by hand.
- **Guarded jog**: a jog at Slow, 1° or less a step, that must arrive
  quickly (#3099, Norm 201). If a step does not arrive, or a servo reports
  a fault, the torque goes off at once: the jog has **stalled**. A stall
  means the tilt cable went taut: you were turning the wrong way. After a
  stall only jogs back toward 6 down are allowed. Reach is recorded and
  the cable wind is recovered only with guarded jogs.
- **Today, until #3099 lands, nothing keeps the cable wind.** `timegrapher
  stand read` and the app work out a set-up servo's angle from one count,
  placed inside its limits; only a reading in the gap stops a move. So a
  stand turned a full turn while the app was not following it,
  reads as unwound and moves wound. After any unfollowed turn or power
  off, an agent treats the cable wind as not known and follows the
  requirement above: guarded jogs back to 6 down before the first move.
- Words: the **cable wind**; the tilt cable is **wound** (+ clockwise,
  − anticlockwise, with full turns) or **unwound**; it **pulls** or is
  **taut**; it is **wrapped round** the riser or the controller cable; it
  **snags** on the cradle. "Wind" on its own is the watch's mainspring.

### 5b. Angles and limits

- **Rotation angle**: degrees from 6 down, + clockwise as seen from the front.
  It does not wrap: a stand turned clockwise one and a half times from 6 down
  is at **+540°**, not +180°.
- **Full turn**: 360° of rotation. Say angles past a full turn with their
  full turns: "+372°: 1 full turn and 12° clockwise from 6 down".
- **Wound**: see section 5a. "Unwind the cables to 6 down" means rotate back
  the way it came until the rotation angle is 0°, not just until the 12
  is at the top.
- **Tilt angle**: degrees from tilt 0, + the way that brings the clamp
  toward you from tilt 0.
- **Limits**: for each servo, a **clockwise limit** and an **anticlockwise
  limit** (rotation), or a **clamp-toward-you limit** and a
  **clamp-away-from-you limit** (tilt): the farthest angles the app may move that
  servo to. They lie inside the reach (section 5a). Within limits a stand
  never goes a full turn, so each servo's limits span less than 360°: a
  rule of today's one-turn reading, not of the cables.
- **Gap**: the part of a full turn between a servo's two limits that the
  stand never enters.
- A limit is set only by Set Up, from a pose the app followed all the way
  there (#3099). Where a jog stopped or stalled is **how far it went**, not a
  limit, and is given as an angle with its full turns.

### Words for agents and developers only

Never said to a user. The servo's **count** is its encoder reading,
0 to 4095 for one full turn, so it alone can't tell +10° from +370°.
The **seam** is where the count jumps from 4095 to 0. The **zero** is the
count a servo reads at 6 down. **Direction** says whether the count rises
when the angle goes +. Agents report a servo's place to a person as an
angle with full turns, never as a count.

The CLI's text names each limit as above: clockwise or anticlockwise
(rotation), clamp-toward-you or clamp-away-from-you (tilt). JSON's
`past_high_deg` and `short_of_low_deg` keep **high** for the clockwise or
clamp-toward-you limit and **low** for the anticlockwise or
clamp-away-from-you one. The CLI's `stand move` text names a position in
the naming it was typed in (`move 6D` prints "To 6 Down (6D)" today; app and CLI text moving to "6 down" is #3137, `move cr`
prints "To Crown Right (CR, 12H)"), and JSON's `position` keeps its code.
An agent gives a person the name in that person's Position Names setting
(to the owner, the Hour Down name: 6 down, 12 down), never another code.

## 6. Never say

| Never | Say instead |
|---|---|
| 3D, 6D, 12D or any hour-and-D short form, DU, DD (for a position) | **3 down, 6 down, 12 down, dial up, dial down**, in words. "3D" means the 3D model. |
| rest, rest pose, home, neutral, origin, start position | **6 down** (angle 0), or **park** if you mean where the stand waits |
| default position, idle position, standby, for where the stand waits | **park** |
| hand pivots, pivots (for the stand's joints) | **manual joints** |
| looking down, from above, from behind, from the side, top view | **from the front** |
| CW, CCW, counter-clockwise, counterclockwise | **clockwise / anticlockwise, as seen from the front** |
| left, right, up or down, for a direction of rotation | **clockwise / anticlockwise, as seen from the front** |
| clockwise or anticlockwise for the tilt; tilt up, tilt down, tilt left, tilt right | **the clamp comes toward you / goes away from you**, or the pose ("tilt until the dial faces up") |
| pitch, roll, yaw, pan, nod, swing, spin, twist (as a direction) | **rotate / rotation**, **tilt** |
| servo 1, servo 2 (to a user) | **rotation servo, tilt servo** |
| servo cable, the cable, the wire | **controller cable, tilt cable, microphone cable, USB cable** |
| wind, wound, unwind on their own, about the stand | **cable wind**; **the tilt cable is wound / unwound**. Wind on its own is the watch's mainspring. |
| the stand's left or right, the watch's left or right | **your left, your right** |
| a limit, for where a jog stopped or stalled | **how far it went**: an angle with its full turns |
| count, raw, seam, zero (to a user) | an angle from 6 down |
| a position name in a style other than the person's Position Names setting (to the owner: 12H, CR and other non-Hour-Down names) | the name in their setting (to the owner: 6 down, 3 down, 12 down, 9 down, 7:30 down …) |
| "turn the stand" for the tilt | **tilt** |
| as you look at the dial, looking at the watch | **as seen from the front** |
| Dial Left, Dial Right as the tilt's ways; arrows (← → ↑ ↓) as a direction | **the clamp comes toward you / goes away from you** for the tilt; **clockwise / anticlockwise, as seen from the front** for the rotation |

## 7. Giving a step at the bench

**The servos move only under power, from jog controls, like a CNC
pendant.** No one turns a servo by hand: back-driving it strains its
gears, and a turn the software did not command can go unfollowed. The app
never asks for it. The only parts a person turns by hand are the manual
joints (section 8). When a person jogs the stand or watches it move:

1. **One physical step per message.** Never a list of moves.
2. **Name the control and the axis**: "Jog the rotation" or "Jog the
   tilt", never "turn the head".
3. **Give the direction from the front**, in this page's words, and **how
   far** as a pose or an angle: "Jog the rotation clockwise, as seen from
   the front, until the watch reaches 3 down: 3 at the bottom, clamp at
   the bottom."
4. **Say what they should see** when the step is done, and the one word to
   reply with.
5. **A rotation step names the tilt cable**: "stop if the tilt cable
   pulls or starts to wrap round the riser or the controller cable".
6. **The positions are followed all the time** while the stand moves. An
   angle, a full turn count or a limit is never worked out from where a
   move ended.
7. **Read it back** after each step as an angle with its full turns, in
   these words, **with the model picture** of that read-back (section 8),
   and stop if it is not what the step asked for.
8. **The visual check** (section 8): the person compares the stand with
   the model picture and replies "matches" or "mismatch". The next step
   waits for "matches".

A step in full:

> Step 3 of 9. Jog the rotation clockwise, as seen from the front, a
> quarter turn, until 3 is at the bottom and the clamp is at the bottom.
> You should see the dial still facing you with 12 on your right. Reply
> "3 down".

and the read-back:

> Read: rotation +90°, 0 full turns, tilt 0°, joints set. That is 3 down.
> [model picture] Does the stand match the picture? Reply "matches" or
> "mismatch".

## 8. The model and the stand always match

The owner's rule (#3135): **the stand's state in the software and the real
stand are the same at every step. Zero divergence.** A difference that is
carried forward can be saved into Set Up, limits or a calibration, and
then the servos can drive the head into the stand.

- **The stand's state** is four things:
  1. the **rotation**: its angle with its full turns (the cable wind);
  2. the **tilt**: its angle;
  3. the **silver tube joint**: how far the cradle end of the silver
     tube is turned at its seam, 0 to 270° (manual joint). At 6 down, seen
     from the front, turning it first swings the watch toward your left;
  4. the **cradle joint**: how far the cradle is tilted off the pad on
     the end of the silver tube, 0 to 90° (manual joint). At 6 down, seen from
     the front, the cradle's top comes toward you and the dial tips down.

  0° on both is joints set. Each turn is shown with its model picture
  next to the set picture; never in words alone.

  The servos read 1 and 2. Nothing reads 3 and 4: the software knows them
  only from the visual check (below).
- **The model**: the software's own copy of the stand's state, all four
  parts, and the 3D drawing made from it. The app, the CLI and an agent
  each keep one model per stand. **The model picture** is that drawing,
  rendered from the state the software holds, never from the state it
  intends or expects. It shows all four parts: both servos and both
  manual joints. No one view shows the cables and the I mark at once, so
  the live model (below) opens from behind, on your right, where the
  tilt cable and the microphone cable show, and its "From the front"
  button, one click away, shows the dial, the I mark and the pad (#3135).
  Directions are still always given as seen from the front.
- **The live model**: for the visual check, the model picture is the
  live 3D model of the held state, which the person can turn and zoom to
  see it from any side, with the state locked: only the view moves,
  never a servo or a joint in the model. Where a live model can't be
  shown, an animation that circles the held state is used instead. A
  still picture alone is never enough for the check. (Still pictures
  explain words in docs like this one.)
- **The visual check**: a person looks at the real stand and at the live
  model, and says whether they match exactly. The app and agents never
  use a photo of the stand to judge its state: the deployed app has no
  one to read a photo, so agents practise the same way. The person's eyes
  on the real stand and the model picture are the whole check.
- **Joints set**: both manual joints are where the model has them for
  servo work. Two marks on the stand show it, one per joint:
  - **the I mark is whole**: one I, a cross bar at each end, straight
    across the seam. **Split** (the halves don't line up, so each half
    shows one cross bar): the silver tube joint is not set. A plain line
    is not used, because half a split line looks like a short whole line.
  - **the cradle is on the pad**: the cradle's edge rests on the black
    pad, which sits on a flat at the silver tube's end, inside the cutout
    where the tube goes into the cradle. **Off the pad** (the pad shows):
    the cradle joint is not set.

  Both marks, and the watch agrees: at 6 down the dial faces you with 12 at
  the top; at park the dial faces up with 12 on your right. **Joints not
  set**: the I mark is split, the cradle is off the pad, or nobody has
  looked since a manual joint was last turned. Only "joints set" lets a
  servo move.
  Every place that asks for this check shows the model picture of joints
  set (I mark whole, cradle on the pad) beside the model pictures of each
  way they can be not set: I mark split; cradle off the pad (the pad
  shows); and both. A guide may add photos of a real stand to show what
  the marks look like (upright, full width, an arrow to the I mark and
  one to the pad, each stopping short of what it points at), but no
  check uses a photo.
- **Drawing the I mark** (once, in Set Up, at 6 down with the dial facing
  you, 12 at the top, and the cradle on the pad): with a marker, draw a
  capital I across the silver tube joint, half on each side of the seam,
  with a cross bar at each end, on the side you can see from the front.
  Redraw it only in Set Up.
- **Matches**: a person has looked at the real stand and at the model
  picture of that moment, from the front, and every part is where the
  picture shows it: the way the dial faces, the hour at the bottom (or
  where 12 points), the side the clamp is on, the way the silver tube and
  brass cap point, and the tilt cable wound the same way. Only a person
  says "matches", after looking. Software and agents never assume it.
- **Mismatch**: any difference between the stand and the picture, or any
  doubt. **A mismatch means stop.** Nothing moves; no reading, limit,
  reach, position or calibration is kept from that moment on; the model
  is marked **not known**. The stand goes back to a **known state** one
  step at a time (section 7): guarded jogs back to 6 down with the tilt
  cable wrapped round nothing (section 5a), make the I mark whole and put
  the cradle on
  the pad, then check against a new model picture of 6 down.
- **A pose is never given in words alone.** Every pose named to a
  person, in the app, a doc or a message, comes with its model picture.
  Angles like "+90°, +90°" are for the record, never for the person to
  turn in their head.
- **Known state**: the model names the pose, the cable wind is known, the
  joints are set, and the last check said "matches".

**Before any servo move, every time:**

1. The software shows the live model of the state it holds now (both
   servos and both manual joints), which the person can turn to look from
   any side.
2. The visual check: the person looks at the real stand and answers
   "matches" or "mismatch".
3. On "matches", it names where the move ends (pose, angles and full
   turns), and the move starts.
4. After the move, it reads both servos, redraws the model from the
   readings, and the person checks again (step 2).

The app always shows the check of step 2 before the first servo move after
any of these: the app opens, the stand parks, Stop, an error, power off,
any hand move, or the person says a manual joint was turned. An agent at
the bench does it after every step (section 7).

**Words for the model and the match:** the model, the model picture, the live model, the visual check,
matches, mismatch, known state, not known, joints set, joints not set.

| Never | Say instead |
|---|---|
| should be at, probably, roughly, close enough, near enough, I think it's at, it's fine, assume, presumably (about the stand's state) | **matches** (a person checked it against the model picture) or **mismatch: stop** |
| where it should be, the usual place, where it was, lined up, about right (for the manual joints) | **I mark whole, cradle on the pad: joints set**; or **I mark split** / **cradle off the pad: joints not set** |
| the stand is at X, said without a reading and a picture | **Read: rotation …, tilt …, joints set. That is X.** with the model picture |

