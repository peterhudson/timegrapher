# 3b. Using a Weishi-Type Stand

The inexpensive "1000" and "1900" Weishi-type timegraphers come with a
good stand: a contact pickup over a clamp, turned to each position. Its
box powers the stand through a three-pin GX16 plug and cable. This page
takes that stand's sound into the computer as well, step by step, while
the box keeps powering it.

Chapter 3 explains the input, the level and automatic gain. This page
only adds what is particular to this stand.

**What was tried:** one "1900"-type stand, through the cables below,
into the line-in jack of a Linux workstation, heard through **System
default (via PipeWire)**. A microphone jack, a Mac or Windows, and a
"1000"-type stand have not been tried.

## What You Need

![A stand with its own timegrapher box, its cable split in two: one leg to the box, the other through an extension to a cable ending in a 3.5 mm plug](images/stand-box-line-in.jpg)

- **The stand, and its box switched on.** The box sends the stand its
  power down the same cable, so it stays connected.
- **A GX16 splitter,** three-pin: one plug and two sockets. One socket
  goes to the box, the other to the computer.
- **An adapter cable** from a three-pin GX16 socket to a 3.5 mm plug.
  Make it or buy it ready-made (below).
- **A short GX16 extension,** if the adapter doesn't reach.
- **A computer with a line-in jack,** or a sound card that has one.
- **A meter** that reads DC volts and continuity, for the checks.

![The three cables: a splitter with one plug and two sockets, a cable from a socket to a 3.5 mm mono plug, and a short extension with a plug at each end](images/stand-adapter-cables.jpg)

## Step 1: Find the Pins with the Meter

**Why:** one pin carries the stand's power. On the plug's tip, it sends
a steady voltage into the computer and no ticks. Find the pins on your
own stand rather than trusting a diagram.

1. Plug the splitter into the stand's cable, and the box into one of its
   sockets. Switch the box on.
2. On the splitter's free socket, measure DC volts between each pair of
   holes. Most GX16 parts have the numbers 1, 2 and 3 moulded beside the
   holes.
3. On the stand that was tried, against pin 3:
   - **Pin 1** read about +8 V: the stand's power.
   - **Pin 2** read about +4 V and wobbled: the signal.
   - **Pin 3** is ground.
4. If the numbers are missing, the readings still tell you: ground is the
   hole the other two read positive against, and the power is the one at
   the higher, steady voltage.

The same layout, pin 1 power, pin 2 signal and pin 3 ground, is given by
a [guide to wiring a Weishi stand's microphone](https://kukkunaws.blogspot.com/2025/06/connecting-weishi-timegrapher.html)
(it powers the stand from a battery instead of the box), and Tim Tells
Time's adapter page says the 1000 and 1900 stands have the "same GX16
plug, same pin layout" ([Bench Timer](https://benchtimer.timtellstime.com/#adapter)).

## Step 2: Make or Check the Adapter Cable

| GX16 socket | 3.5 mm plug |
| --- | --- |
| Pin 2, the signal | Tip |
| Pin 3, ground | Sleeve |
| Pin 1, power | **Nothing.** Leave it unconnected. |

- **Check with the meter's continuity setting,** before it goes near
  the computer: tip to pin 2, sleeve to pin 3, and pin 1 to nothing.
- **Check a bought cable too.** The first cable on the stand that was
  tried had pin 1 on the tip: the computer heard no ticks, only the
  stand's power.
- **A mono (tip and sleeve) plug** in a stereo jack can bring hum in on
  the right channel. [Chapter 3](03-setting-up-the-microphone.md#choosing-a-microphone-or-stand)
  says what that does and how to see it.

**A ready-made adapter.** Chapter 3 describes Tim Tells Time's Bench
Timer Mic Adapter, which takes this stand to the computer over USB-C
instead of a line-in jack.

## Step 3: Plug In and Pick the Input

1. With the box on, plug the adapter into the splitter's free socket,
   then the 3.5 mm plug into the computer's line-in jack (often blue).
2. Open **Settings > Stations** in the app.
3. **On Linux,** pick **System default (via PipeWire)** (or **via
   PulseAudio**). In the desktop's sound settings, choose the sound card
   and its **Line In** input.
4. **Turn off** any automatic gain, noise suppression or "enhancement"
   on that input (chapter 3).

**If it goes silent after you replug the jack** on Linux, check the input
in the desktop's sound settings before the wiring: the sound card can
have switched to another one ([chapter 3](03-setting-up-the-microphone.md#choosing-a-microphone-or-stand)).

## Step 4: Set the Level

- **Start low.** On the workstation that was tried, a Line In volume of
  about 15% put the peaks in the band. Your sound card can need a
  different setting.
- **Aim for peaks in the shaded band** on the Level meter, −10 to −6
  dBFS, with no "Clipping" message (chapter 3).
- **On Linux** the desktop's Line In volume sets the level; watch the
  Level meter in the app as you change it.

## Step 5: Check the Ticks

1. Put a running watch in the stand's clamp and start **Quick Listen**
   (chapter 2).
2. **The signal figure** in the status bar should be well above 4×.
3. **The Tick Tock Profile** (chapter 7) should show the quiet unlock as
   well as the drop, with its Unlock line on a clear first sound.
4. **The readings** should settle on the cards. The box measures the
   same ticks its own way, so its figures can differ a little.
5. **To compare amplitudes,** set the same lift angle on the box and in
   the app (the **Lift** control, chapter 5): the amplitude depends on it.

| What you see | What to check |
| --- | --- |
| **Waiting for Beats**, signal under 4×, or near silence | The box is on; the right input is picked; the adapter's tip is on pin 2, not pin 1 (pin 1 on the tip gives no ticks: unplug and rewire). |
| "Clipping: lower the Input Level." | Lower the Line In volume. |
| Hum in the Profile, low signal | The right channel of a mono plug (chapter 3). |

`timegrapher doctor` (chapter 3) runs the same checks from the command
line.

---

Previous: [Setting Up the Microphone](03-setting-up-the-microphone.md) ·
Next: [A Motorised Stand](03c-motorised-stand.md)
