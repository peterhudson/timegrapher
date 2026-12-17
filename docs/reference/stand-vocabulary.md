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
  as you look at a wall clock. At 6 Down (section 4) you then see the watch's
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
| **manual joints** | The two joints a person turns by hand: the silver tube turning in the tilt servo's bracket, and the cradle's joint on the silver tube. No servo turns or follows them. |

To a user, a servo is named by what it does (rotation servo, tilt
servo), never by number. The **bus ID** (the number a servo answers to on
the cable) is named only where the user must tell two servos apart in
Set Up's Which Motor step or in the CLI.

## 3. The two axes and their signs

| | Rotation | Tilt |
|---|---|---|
| **Turned by** | rotation servo | tilt servo |
| **Axis** | Level, front to back, through the centre of the rotation servo's horn. It never moves. | Along the silver tube's length. The rotation carries it round: upright at 6 Down and 12 Down, level left to right at 3 Down and 9 Down. |
| **What moves** | The whole head rotates about the rotation axis. | The silver tube turns about its own length, carrying the cradle and the watch. |
| **+ (positive)** | **Clockwise as seen from the front**: the way a clock's hands go. | **The way that brings the clamp toward you from tilt 0.** At 6 Down the dial turns to face your left; at 3 Down it turns to face up; at 9 Down it turns to face down. |
| **− (negative)** | **Anticlockwise as seen from the front.** | **The way that takes the clamp away from you from tilt 0.** At 6 Down the dial turns to face your right; at 3 Down it turns to face down; at 9 Down it turns to face up. |
| **Angle 0** | At 6 Down (section 4). | The dial faces the front, whatever the rotation. |

"Clockwise" and "anticlockwise" are said only of the rotation, and always
with "as seen from the front" the first time in a message. The tilt is
described by where the clamp goes or where the dial ends up facing, never
by clockwise or anticlockwise.

## 4. Poses

A **pose** is where both servos are: a rotation angle and a tilt angle.
A **position** is the watch's position for a measurement. **The app and
an agent name a position in the user's Position Names setting** (Crown,
Hour Up, Hour Down or Pendant, #1994): the same pose is CR, 12H, 6 Down or
PR. (The CLI's `stand move` text names a position as it was typed; see
the agents-only words in section 5b.) **This page writes positions in Hour Down names**,
the hour at the bottom (the owner's setting): **6 Down** means the 6 is at
the bottom. Each upright position is a rotation with tilt 0; Dial Up and
Dial Down need the rotation at 3 Down or 9 Down first and then the tilt.

**Every rotation angle in the table can also be reached a full turn the
other way** (3 Down is +90° or −270°; 9 Down is −90° or +270°). The stand takes
the one inside its limits, and a read-back names the angle it took:
"9 Down at +270°". The table gives the angle nearest 0°.

| Pose | Rotation | Tilt | Seen from the front |
|---|---|---|---|
| **6 Down** | 0° | 0° | Dial faces you, 12 at the top, 6 at the bottom, clamp on your right, silver tube upright with the brass cap at the top. Set Up keeps 6 Down as both servos' angle 0. |
| **4:30 Down** | +45° | 0° | Dial faces you, 4:30 at the bottom. |
| **3 Down** | +90° | 0° | Dial faces you, 3 at the bottom, clamp at the bottom, 12 on your right. |
| **1:30 Down** | +135° | 0° | Dial faces you, 1:30 at the bottom. |
| **12 Down** | +180° or −180° | 0° | Dial faces you, 12 at the bottom, clamp on your left. |
| **10:30 Down** | −135° | 0° | Dial faces you, 10:30 at the bottom. |
| **9 Down** | −90° | 0° | Dial faces you, 9 at the bottom, clamp at the top, 12 on your left. |
| **7:30 Down** | −45° | 0° | Dial faces you, 7:30 at the bottom. |
| **DU** (Dial Up) | +90° | +90° | Dial faces up. At rotation +90°, tilt +90°: 12 on your right, clamp toward you. Also reached at rotation −90°, tilt −90°: 12 on your left, clamp away from you. |
| **DD** (Dial Down) | +90° | −90° | Dial faces down. At rotation +90°, tilt −90°: 12 on your right, clamp away from you. Also reached at rotation −90°, tilt +90°: 12 on your left, clamp toward you. |

- The rule for an upright position: rotating clockwise by an angle brings
  to the bottom the hour that was that angle round from 6 toward 3 (4:30
  for +45°). In degrees, the hour h (h = 7.5 for 7:30) comes to the
  bottom at rotation 180° − 30° × h, give or take full turns.
- **12 Down** is the one upright position whose two angles (+180° and −180°)
  are both within half a turn of 6 Down, so either can be inside a stand's
  limits; they wind the cables in opposite directions. Always say which:
  "12 Down at +180°". On the reference stand's limits (−163.75° to +186.25°,
  plan #3198) only +180° is inside. For Dial Up and Dial Down, say which
  way by giving both angles.
- **Park** is where the stand waits when it is not in use: **DU at
  rotation +90°, tilt +90°** (#3125). Park is not 6 Down. 6 Down stays both
  servos' angle 0, the pose where the tilt cable is unwound, and the pose
  a person unwinds to by eye when the cable wind is not known. From park
  the stand can also be used by hand: a person turns the manual joints to
  move the watch through positions and leaves the servos alone. Before
  the servos move a watch, the manual joints go back so that, at park,
  the dial faces up with 12 on your right. Every pose the servos reach
  assumes that.
- Every other naming convention names the same positions; JSON keeps its
  stable codes. In the app, 6 Down and every other pose is shown in the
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
- **Reach**: how far the rotation can go each way from 6 Down, with the tilt
  cable unwound at 6 Down, before the tilt cable is taut. It is a fact about
  the stand, measured on the bench. On the reference stand it is about
  **340° clockwise and 340° anticlockwise** from 6 Down, so about 680° from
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
  nothing turned the stand while the app wasn't reading it (a hand move,
  a move while off), which the person's check against the drawing before
  the first move covers. **The
  requirement:** if the cable wind is ever not known, nothing moves until a
  person unwinds the stand by eye to 6 Down with the tilt cable wrapped round
  nothing, and the stand is told it is at 6 Down. A guessed cable wind is
  never used.
- **Plan #3198 (the owner, 14 Dec): no turn is counted or kept.** Set Up
  puts each servo's encoder seam in the gap between its limits, and no
  move crosses it (the rotation's at +191.25°, its limits −163.75° to
  +186.25°), so one count gives each angle and the tilt cable is never
  wound a full turn. `timegrapher stand read` and the app place a set-up
  servo's angle from one count inside its limits; a reading in the gap
  stops a move. A stand turned by hand or while off can still read as
  unwound and be wound, so after any hand move or power off a person
  checks by eye that the stand is at 6 Down with the tilt cable wrapped round
  nothing before the first move.
- Words: the **cable wind**; the tilt cable is **wound** (+ clockwise,
  − anticlockwise, with full turns) or **unwound**; it **pulls** or is
  **taut**; it is **wrapped round** the riser or the controller cable; it
  **snags** on the cradle. "Wind" on its own is the watch's mainspring.

### 5b. Angles and limits

- **Rotation angle**: degrees from 6 Down, + clockwise as seen from the front.
  It does not wrap: a stand turned clockwise one and a half times from 6 Down
  is at **+540°**, not +180°.
- **Full turn**: 360° of rotation. Say angles past a full turn with their
  full turns: "+372°: 1 full turn and 12° clockwise from 6 Down".
- **Wound**: see section 5a. "Unwind the cables to 6 Down" means rotate back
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
  there (#3099). Where a hand move ended is **how far it went**, not a
  limit, and is given as an angle with its full turns.

### Words for agents and developers only

Never said to a user. The servo's **count** is its encoder reading,
0 to 4095 for one full turn, so it alone can't tell +10° from +370°.
The **seam** is where the count jumps from 4095 to 0. The **zero** is the
count a servo reads at 6 Down. **Direction** says whether the count rises
when the angle goes +. Agents report a servo's place to a person as an
angle with full turns, never as a count.

The CLI's text names each limit as above: clockwise or anticlockwise
(rotation), clamp-toward-you or clamp-away-from-you (tilt). JSON's
`past_high_deg` and `short_of_low_deg` keep **high** for the clockwise or
clamp-toward-you limit and **low** for the anticlockwise or
clamp-away-from-you one. The CLI's `stand move` text names a position in
the naming it was typed in (`move 6D` prints "To 6 Down", `move cr`
prints "To Crown Right (CR, 12H)"), and JSON's `position` keeps its code.
An agent gives a person the name in that person's Position Names setting
(to the owner, the Hour Down name: 6 Down, 12 Down), never another code.

## 6. Never say

| Never | Say instead |
|---|---|
| rest, rest pose, home, neutral, origin, start position | **6 Down** (angle 0), or **park** if you mean where the stand waits |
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
| a limit, for where a hand move stopped | **how far it went**: an angle with its full turns |
| count, raw, seam, zero (to a user) | an angle from 6 Down |
| a position name in a style other than the person's Position Names setting (to the owner: 12H, CR and other non-Hour-Down names) | the name in their setting (to the owner: 6 Down, 3 Down, 12 Down, 9 Down, 7:30 Down …) |
| 3D, 6D, 12D, 7:30D for a position ("3D" reads as the 3D model, #3137) | **3 Down, 6 Down, 12 Down, 7:30 Down**: in words, short or long. `stand move 6D` still takes it as typed input. |
| "turn the stand" for the tilt | **tilt** |
| as you look at the dial, looking at the watch | **as seen from the front** |
| Dial Left, Dial Right as the tilt's ways; arrows (← → ↑ ↓) as a direction | **the clamp comes toward you / goes away from you** for the tilt; **clockwise / anticlockwise, as seen from the front** for the rotation |

## 7. Giving a step at the bench

When a person moves the stand by hand or watches it move:

1. **One physical step per message.** Never a list of moves.
2. **Name the part** to hold and the part that moves: "Hold the tilt
   servo and rotate the head" or "Hold the cradle and tilt it".
3. **Give the direction from the front**, in this page's words, and **how
   far** as a pose or an angle: "Rotate the head clockwise, as seen from the
   front, until the watch reaches 3 Down: 3 at the bottom, clamp at the
   bottom."
4. **Say what they should see** when the step is done, and the one word to
   reply with.
5. **A rotation step names the tilt cable**: "stop if the tilt cable
   pulls or starts to wrap round the riser or the controller cable".
6. **The positions are followed all the time** while a hand moves the
   stand (read often enough that no hand turn between two reads comes near
   half a turn). An angle, a full turn count or a limit is never worked
   out from where a move ended.
7. **Read it back** after each step as an angle with its full turns, in
   these words, and stop if it is not what the step asked for.

A step in full:

> Step 3 of 9. Hold the tilt servo's black body and rotate the head
> clockwise, as seen from the front, a quarter turn, until 3 is at the
> bottom and the clamp is at the bottom. You should see the dial still
> facing you with 12 on your right. Reply "3 Down".

and the read-back:

> Read: rotation +91°, 0 full turns, tilt 0°. That is 3 Down.
