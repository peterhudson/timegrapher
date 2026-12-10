# Servo stand vocabulary

The one set of words for a motorised stand's geometry (#3098). Every
direction, axis, pose and angle that the app, the CLI, the MCP server, the
docs, an agent or a person helping at the bench gives about a stand uses
these words, each with the one meaning given here. A word in
[Never say](#never-say) is never used. Where text elsewhere differs from
this page, this page wins and the other text is changed.

The stand is the reference design of #3030 (rotation servo on the stand
base, tilt servo carried by it, watch held crown toward the clamp). The
angles below come from core's `stand::geometry` (`ways`, `upright`) and
the positions in `session::Position`; this page only puts them into words.

## 1. The viewpoint: from the front

**Every direction is as seen from the front.** Never from above, from
behind or from the side.

- **The front** is the side of the stand that the rotation servo's round
  output horn faces. The watch, cradle and silver tube hang on that side.
  You sit there, facing the stand.
- **From the front** means you look along the rotation axis at the horn,
  as you look at a wall clock. At 6D (section 4) you then see the watch's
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
| **tilt servo** | The servo bolted to the rotation servo's horn. It swings round with the rotation. |
| **silver tube** | The microphone's metal tube, held by the tilt servo's bracket. |
| **brass cap** | The brass end of the silver tube; the microphone cable leaves from it. |
| **cradle** | The black block at the other end of the silver tube that the watch lies on. |
| **pickup** | The contact on the cradle that the watch touches. |
| **clamp** | The spring clamp on the cradle that holds the watch by its crown. |
| **controller** | The USB board the servo cables plug into. |
| **servo cable** | Either of the two cables from the controller to the servos. |
| **microphone cable** | The cable from the brass cap to the computer. |
| **head** | Everything the rotation servo swings: tilt servo, silver tube, cradle, clamp and watch. |

To a user, a servo is named by what it does (rotation servo, tilt
servo), never by number. The **bus ID** (the number a servo answers to on
the cable) is named only where the user must tell two servos apart in
Set Up's Motors step or in the CLI.

## 3. The two axes and their signs

| | Rotation | Tilt |
|---|---|---|
| **Turned by** | rotation servo | tilt servo |
| **Axis** | Level, front to back, through the centre of the rotation servo's horn. It never moves. | Along the silver tube's length. It swings round with the rotation: upright at 6D and 12D, level left to right at 3D and 9D. |
| **What moves** | The whole head swings round the rotation axis. | The silver tube turns about its own length, carrying the cradle and the watch. |
| **+ (positive)** | **Clockwise as seen from the front**: the way a clock's hands go. | **The clamp comes toward you.** At 6D the dial turns to face your left; at 3D it turns to face up; at 9D it turns to face down. |
| **− (negative)** | **Anticlockwise as seen from the front.** | **The clamp goes away from you.** At 6D the dial turns to face your right; at 3D it turns to face down; at 9D it turns to face up. |
| **Angle 0** | 6D (section 4). | The dial faces the front, whatever the rotation. |

"Clockwise" and "anticlockwise" are said only of the rotation, and always
with "as seen from the front" the first time in a message. The tilt is
described by where the clamp goes or where the dial ends up facing, never
by clockwise or anticlockwise.

## 4. Poses

A **pose** is where both servos are: a rotation angle and a tilt angle.
A **position** is the watch's position for a measurement. Positions are
named by the hour at the bottom (the app's Hour Down names, #1994): **6D**
means the 6 is at the bottom. Each upright position is one rotation, tilt
0; Dial Up and Dial Down need the rotation at 3D or 9D first and then the
tilt.

| Pose | Rotation | Tilt | Seen from the front |
|---|---|---|---|
| **6D** | 0° | 0° | Dial faces you, 12 at the top, 6 at the bottom, clamp on your right, silver tube upright with the brass cap at the top. **The stand's starting pose**: Set Up keeps it as both servos' angle 0. |
| **4:30D** | +45° | 0° | Dial faces you, 4:30 at the bottom. |
| **3D** | +90° | 0° | Dial faces you, 3 at the bottom, clamp at the bottom, 12 on your right. |
| **1:30D** | +135° | 0° | Dial faces you, 1:30 at the bottom. |
| **12D** | +180° or −180° | 0° | Dial faces you, 12 at the bottom, clamp on your left. |
| **10:30D** | −135° | 0° | Dial faces you, 10:30 at the bottom. |
| **9D** | −90° | 0° | Dial faces you, 9 at the bottom, clamp at the top, 12 on your left. |
| **7:30D** | −45° | 0° | Dial faces you, 7:30 at the bottom. |
| **DU** (Dial Up) | +90° | +90° | Dial faces up. Also reached as rotation −90°, tilt −90°. |
| **DD** (Dial Down) | +90° | −90° | Dial faces down. Also reached as rotation −90°, tilt +90°. |

- The rule for an upright position: rotating clockwise by an angle brings
  to the bottom the hour that was that angle to the right of 6 (at 4:30
  for +45°). In degrees, the hour h comes to the bottom at rotation
  180° − 30° × h.
- **12D is reached two ways** (+180° clockwise or −180° anticlockwise),
  which wind the cables in opposite directions. Say which: "12D at +180°".
  Dial Up and Dial Down are reached two ways too; say which by giving
  both angles.
- Other naming conventions (Crown Up, 3H, CU, PU) are the same positions
  and stay in the app's Position Names setting and in JSON's stable codes.
  When talking to the owner, use the hour down names.

## 5. Angles, full turns and limits

- **Rotation angle**: degrees from 6D, + clockwise as seen from the front.
  It does not wrap: a stand turned clockwise one and a half times from 6D
  is at **+540°**, not +180°.
- **Full turn**: 360° of rotation. Say angles past a full turn with their
  full turns: "+372°: 1 full turn and 12° clockwise from 6D".
- **Wound**: the cables are wound when the rotation angle is far from 0°,
  either way. "Unwind to 6D" means rotate back the way it came until the
  rotation angle is 0°, not just until the 12 is at the top.
- **Tilt angle**: degrees from tilt 0, + toward the clamp coming toward
  you.
- **Limits**: for each servo, a **clockwise limit** and an **anticlockwise
  limit** (rotation), or a **clamp-toward-you limit** and a
  **clamp-away limit** (tilt): the farthest angles the app may move that
  servo to. Within limits a stand never goes a full turn, so each servo's
  limits span less than 360°.
- **Gap**: the part of a full turn between a servo's two limits that the
  stand never enters.
- A limit is set only by Set Up, from a pose the app followed all the way
  there (#3099). Where a hand move ended is **how far it went**, not a
  limit, and is given as an angle with its full turns.

### Words for agents and developers only

Never said to a user. The servo's **count** is its encoder reading,
0 to 4095 for one full turn, so it alone can't tell +10° from +370°.
The **seam** is where the count jumps from 4095 to 0. The **zero** is the
count a servo reads at 6D. **Direction** says whether the count rises
when the angle goes +. Agents report a servo's place to a person as an
angle with full turns, never as a count.

## 6. Never say

| Never | Say instead |
|---|---|
| rest, rest pose, home, neutral, park, origin, start position | **6D** |
| looking down, from above, from behind, from the side, top view | **from the front** |
| CW, CCW, counter-clockwise, counterclockwise | **clockwise / anticlockwise, as seen from the front** |
| left, right, up or down, for a direction of rotation | **clockwise / anticlockwise, as seen from the front** |
| clockwise or anticlockwise for the tilt; tilt up, tilt down, tilt left, tilt right | **the clamp comes toward you / goes away from you**, or the pose ("tilt until the dial faces up") |
| pitch, roll, yaw, pan, nod, swing, spin, twist (as a direction) | **rotate / rotation**, **tilt** |
| servo 1, servo 2 (to a user) | **rotation servo, tilt servo** |
| the stand's left or right, the watch's left or right | **your left, your right** |
| a limit, for where a hand move stopped | **how far it went**: an angle with its full turns |
| count, raw, seam, zero (to a user) | an angle from 6D |
| 12H, 3H and other H codes (to the owner) | the hour down names: 6D, 3D, 12D, 9D, 7:30D … |
| "turn the stand" for the tilt | **tilt** |

## 7. Giving a step at the bench

When a person moves the stand by hand or watches it move:

1. **One physical step per message.** Never a list of moves.
2. **Name the part** to hold and the part that moves: "Hold the tilt
   servo and rotate the head" or "Hold the cradle and tilt it".
3. **Give the direction from the front**, in this page's words, and **how
   far** as a pose or an angle: "Rotate the head clockwise, as seen from the
   front, until the watch reaches 3D: 3 at the bottom, clamp at the
   bottom."
4. **Say what they should see** when the step is done, and the one word to
   reply with.
5. **The positions are followed all the time** while a hand moves the
   stand (read often enough that no hand turn between two reads comes near
   half a turn). An angle, a full turn count or a limit is never worked
   out from where a move ended.
6. **Read it back** after each step as an angle with its full turns, in
   these words, and stop if it is not what the step asked for.

A step in full:

> Step 3 of 9. Hold the tilt servo's black body and rotate the head
> clockwise, as seen from the front, a quarter turn, until 3 is at the
> bottom and the clamp is at the bottom. You should see the dial still
> facing you with 12 on your right. Reply "3D".

and the read-back:

> Read: rotation +91°, 0 full turns, tilt 0°. That is 3D.
