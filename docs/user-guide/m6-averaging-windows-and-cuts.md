# M6. Averaging, Windows and Cuts

## What It Is

A reading is never one beat. It is built in layers, each made only from
the one above it:

```text
Sound
  ↓ beats found (M1)
Beats: time, number, quality
  ↓ placed on true time (M3); cuts and masks applied
Rate fit: one line through every good beat in the span; from 35 min
heard, the time gained over the time heard (M2)
10 s rate windows: a rate fit every 5 s, overlapping by half
2 s windows: each side's beats averaged into one shape (M4, M5)
  ↓
Reading: the rate from above; amplitude and beat error as the median of
the 2 s windows; each with its ± (M7) and chips
```

## How It Is Worked Out

**The span.** While listening, a reading covers the last **Average Over**
seconds (10 s unless changed). For a stopped or opened take, the whole
take's reading covers each position's measured stretch.

| Window | Length | Gives |
| --- | --- | --- |
| **2 s window** | 2 s of beats, laid end to end | Amplitude, Tick and Tock; the beat error from the unlock |
| **10 s rate window** | 10 s, one every 5 s | The rate's ±, the 5th to 95th percentile of rates, the rate chart |

**Cuts.** A cut is any place no reading may cross:

| Cut | What makes one |
| --- | --- |
| **Pause** | Listening stopped and started again, or the computer slept. |
| **Jump** | A sudden step in the beats' timing: a knock, lost sound. |
| **Position change** | The watch turned to another position. |
| **Mask** | A stretch you masked on the Paper Strip, or one the app masked: while a motorised stand turned the watch, was held by the E-STOP, or wasn't known to be in position. |
| **Pause between beats** | More than 2 s with no beat. |
| **New beat rate** | A second watch at another beat rate: while listening on Auto, and in a take you saved or opened. In a take, the times given for that watch run from its first beat to its last, a pause between them included. One put on for under 10 s, or for less than about a minute between two turns of another, may be left out without being named. Two watches at the same beat rate can't be told apart this way: press **New Session** between them. |
| **Clock step** | A step of 0.5 s or more in the clock log that no listed pause explains, or in a saved take of 8 minutes or more, one smaller step the log clearly shows. |

Two rules cover them all:

- **Nothing is fitted, windowed or averaged across a cut.** Each stretch
  between cuts is read on its own. The rate and the drop's beat error
  combine the stretches, weighted by the beats each used (from 35 min
  heard, the rate adds up the time gained in each); amplitude and
  the beat error from the unlock are the median over every 2 s window of
  every stretch.
- **Nothing is filled in.** A window that reaches into a cut is left out,
  and so is a 10 s rate window with more than 1 s and no good beat in it.
  A window short of a beat or two is made from the beats it has.

**Settling.** After each change of position, the first seconds aren't
read while the balance settles: 20 s by default. A position that is a
recording of its own never settles for more than half its time. A
position you turned to while one recording kept running settles the full
20 s; if you left it within 20 s, it reads nothing and isn't one of the
take's positions, because the watch was being handled. The same goes
for the position a take starts in: it has no settling, but if you move
the watch within the Settle, that start isn't one of the take's
positions. A settling time you set is used as it is.

**Short stretches.** A stretch between cuts under 10 s long
gives no rate: a few seconds of beats give a rate several s/d out.

## What the App Says

| The app says | What it means | What to do |
| --- | --- | --- |
| "2 breaks in this stretch: a hole in the sound, such as when the computer slept, or a stumble where the beats stepped off together by more than 4 ms." | The hover of the chip **2 Breaks**. The reading is made of the pieces either side; none crosses a break. | Nothing, unless they keep coming: then look for knocks, a loose cable or a sleeping computer. |
| "The computer fell behind reading this input, or the microphone went for a moment, and some sound may be lost. That moment is left out as a break, and listening carries on." | The computer was too busy to take in all the sound, or the microphone was unplugged or taken away and came back. | If it repeats, close other programs and check the microphone's cable. |
| "1 pause this take's session.json lists shows no gap in its clock log, so no time is counted for it." | The take's two records of its pauses differ. The clock log is believed. | Nothing. |
| "This take's session.json could not be read, so its breaks were read from the clock log instead, which can miss a pause that lost under 0.5 s." | The take's own list of pauses is missing or damaged. | The readings stand. A short pause can show as a jump. |

## Why This Way

- **Medians of windows** for amplitude and beat error: a window with an
  edge marked on the wrong sound moves one window, not the reading.
- **A fit for the rate:** it uses every beat, and needs no windows.
- **No reading across a cut:** after a knock or a turn, the beats' count
  and the watch itself may have changed. A reading across it would mix
  two states and call it one.
- **No filling:** an invented value looks like a measured one. A gap
  shows as a gap.

## When You'd Use It

- **Choosing Average Over** (chapter 5): a short span follows a change, a
  long one steadies the figure.
- **Masking** a knock or a handling stretch on the Paper Strip, to keep it
  out of every reading.
- **Reading a whole take** in the cards' hover, settled and in one
  position.

## What It Helps Find

- **A knock or lost sound,** as a jump the readings skip.
- **A reading resting on little,** from its chips: **6 s of Beats**,
  **540 of 600 Beats**, **Amplitude Read From 4 of 15 Windows**.

## What It Can't Tell You

- **What happened inside a cut.** Masked or lost time is not read.
- **A change faster than the span.** A 10 s reading averages anything
  quicker than 10 s.
- **Whether the windows are independent.** Neighbouring readings often
  resemble each other; the ± allows for that (M7).

---

Previous: [M5. Beat Error](m5-beat-error.md) ·
Next: [M7. The ± and Correlated Readings](m7-the-plus-minus.md)
