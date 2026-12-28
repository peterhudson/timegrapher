# What the App Does on Its Own

Some steps change, move, hold back or leave out a figure without your
pressing anything. This page lists each one: when it happens, what it
does to what you see, and where the app says so. Each links to the
chapter that gives the method in full.

None of them makes up a missing figure. A step moves figures onto a
better clock or rate, holds a figure back, or leaves something out.
Most say so on screen; the rows that don't say "Not said".

## Steps That Move Figures Already Shown

A figure that jumped by itself, with the watch left alone, may have been
moved by one of these.

| Step | When | What moves | Where it says so |
| --- | --- | --- | --- |
| **A take read again** | When you stop listening, and the first time a new version of the app opens a take or shows it in Watches. | The take's own figures, usually by little. | Not said. [Chapter 23](23-takes-and-sound-files.md#when-an-old-takes-figures-change) |
| **The recording's own clock (USB lines)** | Listening through a USB microphone: once 30 s of sound are in, then again at 1, 2, 4, 8 and 10 minutes. | Every reading moves onto the corrected clock: the Rate figure, the charts and the Paper Strip's dots already drawn. A card 12 ppm off, with no correction kept, moves the rate by about 1 s/d. | Before 30 s, the Rate figure's hover says which clock it is on for now. After, it says how far the lines moved the rate; for a card 12 ppm slow: "USB lines corrected the clock (card -12 ppm), moving the rate by -1.0 s/d". [M3](m3-the-sound-cards-clock.md) |
| **Auto lets go of a beat rate** | On Auto: when fewer than 3 in 4 beats at the locked rate are good and a fresh guess names another rate, for 3 s of passes; when the timing of the last 10 s hears a watch at another rate and none at the locked one, as when knocks named the rate while the watch was put back; or after 5 s with no watch heard, as when the watch is lifted off. It locks on again at another rate only where the beats there are even, or after 6 s of naming it. A rate set by hand is never let go. | The beat rate, and every reading after it, are read again at the new rate. After a pause, the rate heard as a watch longest is put back. | The Calibre card's Beat Rate. [M1](m1-beats.md) |
| **Tick and Tock told apart after a jump** | After a pause, a break, a join or a move to a new position. | The count across the gap is checked by sound, or, where the two sound alike, by the sign of the beat error; where Tick and Tock swapped, the beats are renumbered so Tick stays Tick. | On the Beat Error card, "Waiting for Tick and Tock" until it is told; "Tick and Tock Unclear", or the chip **Sides Named by Count**, where it can't be. [M5](m5-beat-error.md) |

## Steps That Hold a Figure Back

| Step | When | What you see |
| --- | --- | --- |
| **Under 10 s of sound** | From the start, and after each break. | "Listening" while you listen; "Under 10 s Heard" once the sound is over (stopped, or an opened take at its end). No figures, and no verdict on whether a watch is heard. |
| **A regular beat** | Judged on 10 s windows. | Beats scattering 2% of a beat or more read as no watch: "No regular beat found (timing scatter X ms, Y% of a beat)", and no readings. From 0.6% up to 2%, a stretch whose averaged Tick and Tock sounds show neither an unlock nor a drop reads no watch too: "No regular beat found (neither the Tick's nor the Tock's sound shows an unlock or a drop)". |
| **Settling after a move** | After each position change, for the Settle time (20 s unless you set it). | "Settling, 20 s", counting down. The whole take leaves the settling out. [Chapter 20](20-positions-test.md) |
| **A beat rate that was only guessed** | On Auto, where listening never locked on (hiss, an empty stand, a very quiet watch). | Beats scattering 0.35% of a beat or more read as no watch: "No regular beat found (the beat rate was only guessed, and the beats found are too uneven to tell from noise)". The Calibre card then reads "Auto" with no number, and no rate is taken from the guess. |
| **Far from every standard rate** | On Auto, judged once per lock on its first 10 s: the watch more than 1000 s/d from every standard rate. | No rate in s/d. The hover gives the beat rate heard and the rate against the standard on each side. [M1](m1-beats.md) |
| **The ±** | Until 30 rates of 10 s each are in, borrowed from within an hour either side where a reading has fewer. | No ±. The Rate hover counts them: "± after 5 min of beats: it needs 30 rates of 10 s each, and has 12." [M7](m7-the-plus-minus.md) |
| **Too few windows** | A figure of a saved take (amplitude, beat error, or the rate of about a minute or more), or a live amplitude or beat error, from under 10% of its windows. A window the beats jump in counts as one not read; one in a mask or a pause isn't counted. | No figure. Under 60%, the figure is greyed and the chip gives the count. On the cards, a figure over Average Over is read over the last minute instead, and not given from fewer than 3 windows; its hover says so. [M6](m6-averaging-windows-and-cuts.md) |

## Steps That Leave Something Out

| Step | What is left out | Where it says so |
| --- | --- | --- |
| **Knocks** | Short bursts with more than twice a typical tick's energy are set to silence before beats are found. | Not said: a long knock still shows on the strip. [M1](m1-beats.md) |
| **A noise lead** | Opening a whole file, the stretch before the watch is first heard. | The chip **12 s of Noise Left Out Before the Watch**. |
| **Breaks** | No reading is fitted across a pause, a gap, a forward clock step of 0.5 s or more (or, in a saved take of 8 minutes or more, one smaller step the clock log clearly shows), or a stumble where the beats step off together by more than 4 ms. | The chip **2 Breaks**. [M6](m6-averaging-windows-and-cuts.md) |
| **Amplitude out of range** | A side reading under the unlock search's reach (74° at a 52° lift) or over 380°. | Where it leaves no amplitude, and more sides read so than had an unlock too faint to find: "Out of Range" in the Amplitude card's figure, and its hover names the lift and the range. Where an amplitude is still given: not said. [M4](m4-amplitude-and-lift-angle.md) |
| **A side that jumps alone** | One side's amplitude in a window, more than 5 robust standard deviations (at least 0.5°) from that side's neighbours' median within 60 s, while the other side moved under a quarter as much. Its edges stay. | Not said. [M4](m4-amplitude-and-lift-angle.md) |
| **A faint unlock** | A side whose first sound is under 0.28 of that side's usual level nearby: left out of amplitude and beat error. | The chip **2 Faint Sides Left Out**, or, where it leaves no amplitude, "Unlock Too Faint" in the Amplitude card's figure. [M4](m4-amplitude-and-lift-angle.md) |
| **A drop not distinct** | A side whose drop runs into a louder sound before it: no amplitude from it. | The chip **2 Sides Left Out, Drop Not Distinct**. [M4](m4-amplitude-and-lift-angle.md) |
| **Tick and Tock disagree** | A window whose two sides' unlock-to-drop times differ by more than 1.4 times on a Swiss lever, or 1.4 times off the watch's own ratio on a co-axial (the median over the take, from 30 windows): both sides' amplitudes and its unlock beat error. | Where fewer than a tenth of the windows give an unlock beat error and most were left out so, a Swiss lever's beat error is the drop's and its hover says why; a co-axial's is none. [M4](m4-amplitude-and-lift-angle.md), [M5](m5-beat-error.md) |
| **A stray unlock** | A window's unlock beat error where one side's unlock-to-drop time lies past Tukey's far fences: 3 interquartile ranges outside that side's middle half over the whole take (so far, while listening). Its amplitude stays. | Not said on its own. [M5](m5-beat-error.md) |
| **An unlock whose signs disagree** | The unlock's beat error, where its windows split either side of zero more than their spread allows. | The chip **Beat Error From the Drop**. [M5](m5-beat-error.md) |

## What Nothing Corrects

- **A non-USB input** (a line-in or built-in sound input) puts no USB
  lines in the sound: its readings stay on the card's clock unless
  Quartz Correction kept one for it ([Chapter 3](03-setting-up-the-microphone.md)).
- **USB lines through a device with its own USB controller** (many
  docks and Thunderbolt devices; not a plain hub, which passes the
  computer's frames on) time the card against that device's crystal. A
  reading past 100 ppm is used only where the card's timing against the
  computer's clock agrees with it, after 4 minutes of listening or more.
  Until then, and where they don't agree, it corrects nothing, and the
  hover says so.
- **The lift angle.** With no calibre set, 52° is used and the Lift
  hover says it is the default.

---

[Contents](README.md) · Next: [M1. Beats](m1-beats.md)
