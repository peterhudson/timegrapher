# 3d. The Reference Stand

The app's Set Up sheet draws one stand: the **reference stand**. It is an
ordinary USB timegrapher microphone stand with two serial bus servos
fitted between its base and its microphone. Build one like it and Set Up
takes it step by step ([chapter 3c](03c-motorised-stand.md)).

This page lists its parts and how they go together. The project's
[build tutorial](https://opentimegrapher.org/blog/2026-12-09-servo-stand/)
takes the build step by step, with photographs.

![The reference stand as Set Up draws it at 6 Down, seen from the front and a little to one side: the U-shaped base, the riser, the two servos, the silver tube upright with its brass cap at the top and the cradle below it, the watch's dial toward you](images/reference-stand.png)

The drawing from Set Up's Match step (chapter 3c), turned to look at the
front. In the app, drag it to turn it.

## What It Is Made Of

| Part | How many | About (US$) | What to get |
| --- | --- | --- | --- |
| **Microphone stand** | 1 | 80 | A USB timegrapher stand: a silver tube with a brass cap at one end and a cradle with a contact pickup and a spring clamp at the other, on a U-shaped tube base with an upright riser at its back. Sold under many names: search AliExpress or eBay for "USB timegrapher microphone". |
| **Servo** | 2 | 60 the pair | Feetech STS3215, the 12 V, 30 kg·cm version, model [ST-3215-C018](https://www.feetechrc.com/525603.html). There is a 7.4 V STS3215 too: both servos must be the 12 V one, because they share one supply. |
| **Controller** | 1 | 5 to 12 | Waveshare Serial Bus Servo Driver Board, [Bus Servo Adapter (A), SKU 25514](https://www.waveshare.com/product/modules/motors-servos/drivers/bus-servo-adapter-a.htm). One board drives both servos on one chained cable. |
| **Brackets** | One ZJZH-0007, two ZJZH-0008 | 18 | Aluminium brackets for the STS3215, usually sold as a pack of one each of ZJZH-0007, 0008 and 0009, so buy [two packs](https://www.amazon.ca/dp/B0GVLSJ6TG). If you can't find them, have them made from these [CAD files on GrabCAD](https://grabcad.com/library/u_shaped-brackets-for-feetech-sts3215-1). |
| **Power supply** | 1 | 22 | 12 V, at least 3 A, with a 5.5 × 2.1 mm plug, positive in the centre, such as [Pololu's](https://www.pololu.com/product/1774). Each servo can draw up to 2.7 A when it stalls. |
| **Spacers and M6 hardware** | | | Spacers 44 mm tall in all, such as two of 22 mm; an M6 × 110 mm bolt and a nut, for the riser; a short M6 bolt, such as 10 mm, for the silver tube. |

About US$190 in December 2026, plus the spacers and bolts, before
shipping and tax.

## How It Goes Together

Every direction here is as seen from the front, the side the rotation
servo's horn faces ([chapter 3c](03c-motorised-stand.md#the-words)).

1. **The riser** is the upright post at the back of the U-shaped base.
   Take out the bolt that held the tube to it.
2. **The rotation servo** is fixed on top of the riser, its round horn
   facing the front. It does not move.
3. **The tilt servo** is bolted to the rotation servo's horn, so the
   rotation carries it round.
4. **The silver tube** is held by the tilt servo's bracket, through the
   tube's M6 tapped hole, 33 mm from the brass cap's tip. At 6 Down the
   tube is upright, brass cap at the top, and the cradle hangs level
   below the servos.
5. **The watch** lies on the cradle with its crown toward the clamp, so
   a strap passes under the cradle. At 6 Down the dial faces you with 12 at
   the top.
6. **The controller** sits on the desk outside the U, behind its back
   bar.

**Height:** the cradle swings below the servos, so the riser must be
long enough for it to clear the desk at every pose. The reference stand
has a 44 mm spacer on its riser.

## The Cables

| Cable | From and to | What to watch |
| --- | --- | --- |
| **USB cable** | Controller to computer. | Nothing: it never moves. |
| **Controller cable** | Controller to the rotation servo. | Nothing: the rotation servo never moves. |
| **Tilt cable** | Rotation servo to the tilt servo. | The rotation winds it round. Route it so it can't wrap round the riser or the controller cable. It can snag on the cradle. |
| **Microphone cable** | Brass cap to computer. | It winds with the rotation too. Leave it slack. |

**Rotation range:** with the tilt cable unwound at 6 Down, the reference
stand's rotation turns from −163.75° to +186.25°
([chapter 3c](03c-motorised-stand.md#why-the-stand-never-turns-a-full-turn)),
well inside the roughly 340° each way it could turn before the tilt cable
is taut.

## Giving Each Servo Its Own Bus ID

Servos come from the factory on bus ID 1, and two on one cable must have
different IDs. Connect one servo alone to the controller and give it
another ID with the command line's
[`timegrapher stand set-bus-id`](../reference/agent-interface.md#stand):

    timegrapher stand set-bus-id 1 2

Then connect the second. Either servo can have either ID: Set Up's
Which Motor step finds which servo does what.

## Still to Check

Check these on a stand you build, before you rely on its tests:

- The cradle is level at Dial Up.
- The servos add no hum to a take while their torque is off.
- The watch doesn't slip when the torque goes off.
- Each position repeats to within 1°.

---

Previous: [A Motorised Stand](03c-motorised-stand.md) ·
Next: [The Window](04-the-window.md)
