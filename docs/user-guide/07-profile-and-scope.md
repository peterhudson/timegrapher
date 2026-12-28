# 7. The Tick Tock Profile and the Scope

Two panes show the sound itself. The **Tick Tock Profile** shows the
average sound of a beat, with the marks every reading is timed from. The
**Scope** shows single beats as the microphone heard them.

They share a place under the Paper Strip, as two tabs. The Profile is in
front when the app starts.

## The Tick Tock Profile

![The Tick Tock Profile, marks 1 to 12](images/profile.png)

**What it shows:** the typical sound of the Ticks (blue) and of the Tocks
(orange) over the last Average Over time: the same beats the readings
come from. The plot runs from 20 ms before the drop to 8 ms after it.

Tick and Tock share one vertical scale, so a quieter side is drawn lower.

**Why you'd use it:** the amplitude and the beat error are timed from
the marks on these shapes. If a mark sits in the wrong place, the
readings built on it are wrong too. This is where you check.

### The Toolbar

| Mark | Control | What it does | Why you'd use it |
| --- | --- | --- | --- |
| 1 | **Layout** | **Stacked** (Tick above Tock) or **Beside** (side by side, as tg shows them). | Stacked lines the two sides up in time; Beside gives each more width. |
| 2 | **dB Scale** | Shows the level in decibels below the loudest point. Off: linear, as the app measures it. | The quiet unlock shows more clearly in dB. |
| 3 | **Edges** | The solid Unlock, Drop and Peak lines. | To see where the readings are timed from. |
| 4 | **Sounds** | The rings where the three sounds rise: Unlock Sound, Impulse Sound and Drop Sound. | To see the beat's anatomy (chapter 1). |
| 5 | **Time From** | What the times on the grid count from. **Shared:** one clock for both sides, with 0 ms where a watch in beat would drop. **Own Drop:** each side's own drop is at 0 ms. Only the grid lines move: each plot is fitted to its own curve, so the two drops are drawn at the same place either way, whatever the beat error. | Own Drop reads each side's times from its drop. To see the beat error as a gap, use the Paper Strip (chapter 6). |
| 6 | **Export** | Saves the pane as a picture. | |

### The Plot

| Mark | Part | What it shows |
| --- | --- | --- |
| 7 | The facts | The side's Beats, Unlock and Drop (in ms), and Unlock to Drop. Tick and Tock read row against row. |
| 8 | An edge (**Unlock**) | A solid line from its name: where the reading is timed. |
| 9 | **Drop** and **Peak** | The drop's edge, and the top of the drop's sound. |
| 10 | A sound | A hollow ring where a sound has risen halfway, named in italics below the plot. |
| 11 | The band | Where the middle 80% of the beats fall. A narrow band means the beats sound alike. |
| 12 | The noise floor | The dashed line: the level in the quiet before the beat, from 20 to 17 ms before the drop. |

- **Edges and sounds** are two measurements of the same averaged sound,
  so they sit near each other but not exactly together.
- **A sound is missing** when it can't be told from its neighbour: a soft
  unlock merged into the impulse, say. In the picture, the Tick's Unlock
  Sound is missing.
- **On a short pane** the facts keep only Unlock to Drop; point at them
  for the rest.
- Hover a line, a ring or a name for its name and time.

### What to Look For

| What you see | What it can mean |
| --- | --- |
| The Unlock line on a clear first rise | The unlock is well heard; amplitude and beat error rest on it. |
| The Unlock line on noise, or in the middle of a ramp | The unlock is poorly heard. Treat the amplitude and beat error with care. |
| Tick and Tock with different Unlock to Drop times | The two sides read different amplitudes, and the beat error from the unlock differs from the one from the drop. |
| Tick's and Tock's marks in different places on similar shapes | A mark may be on the wrong sound. Treat the readings with care. |
| A wide band | The beats vary: a poor contact, a noise, or a changing watch. |

**Stopped,** once the take is read whole, the pane works each moment out
from the take's sound, so it shows the same as the take does when you
open its file. Until then, it shows the sound the take kept nearest the
end. On a recording opened from a file, it is worked out from the file.
Looking back while you listen, the shapes from a while back are those kept
once a minute, and the hover says so: "Shapes from then are kept once a
minute". They were made over the Average Over set at the time.

**When it is empty.** While the cards give no figures, the Profile is
empty too, with the cards' own words in its place, such as "Waiting for
Beats", "No Beats Heard", or "Not Listening" when there is no take.

**A take kept without its sound** still shows a Profile, averaged from the
2 s profiles it kept. Its band is then the range of those 2 s bands. The
Scope needs the sound, so it stays empty.

## The Scope

![The Scope at its 20 ms span, marks 1 to 6](images/scope.png)

**What it shows:** the sound itself, beat by beat, as the microphone
heard it, filtered above 1 kHz. Not an average. It is the scope view of
a Witschi timegrapher, with the same 20, 200 and 400 ms spans (Witschi,
_Testing Methods for Mechanical Watches_, 2025, p. 23).

**Why you'd use it:** to see single beats. A beat that differs from the
rest, a double sound, a rattle or a hum shows here, where an average
would hide it.

| Mark | Control | What it does |
| --- | --- | --- |
| 1 | **Span** | How much time each trace covers: 20 ms at first. See the table below. |
| 2 | **One Beat** | From 15 ms before one beat to 15 ms before the next, at the watch's beat rate. |
| 3 | **Beats** | Draws the latest 1, 4, 8 (the default) or 16 beats over each other, the older ones fainter, so one that differs stands out. |
| 4 | **Export** | Saves the pane as a picture. |
| 5 | **Unlock** and **Drop** | The Profile's marks, on the single beats. Shown at the 5 to 50 ms spans only. |
| 6 | A side's row | Tick and Tock each have a row, each scaled to its own loudest beat. |

| Span | Shows | Why |
| --- | --- | --- |
| **5 ms** | 3.5 ms before the drop to 1.5 ms after. | The drop up close. |
| **10 ms** | 8 ms before the drop to 2 ms after. | The drop and the sound just before it. |
| **20 ms** | 14 ms before the drop to 6 ms after. | One beat from unlock to drop. |
| **50 ms** | 15 ms before the drop to 35 ms after. | The beat and what rings on after it. |
| **200 ms** | 20 ms before the beat to 180 ms after, ticks above tocks. | The whole beat and the quiet after it. |
| **400 ms** | From 20 ms before a tick, 380 ms on, in one row. | A tick, the tock after it and the next tick: their rhythm. |

- **The rows are scaled apart,** so Tick and Tock compare in shape, not
  in size.
- **While listening** it shows the latest beats; stopped or opened, the
  last beats, or the moment the Paper Strip is moved back to.

## What the App Says

In place of the sound:

| The app says | Where | What it means | What to do |
| --- | --- | --- | --- |
| "Listen to a watch or open a recording to see its sound here." | Scope | There is no take. | Listen, or open one. |
| "Masked at 1:23" | Both | The moment on show is inside a mask, which leaves it out of the Profile and the Scope too. | Move the strip, or remove the mask ([chapter 6](06-paper-strip.md#masking)). |
| "No beats at 1:23" | Profile | No beat was found near that moment. | Move the strip to where there are dots. |
| "Not enough beats yet", "Not enough beats" | Profile | Too few good beats in the span to average. The first is while listening. | Wait, or use a longer Average Over. |
| "No beats yet" | Scope | No beat to draw at the moment on show. It says this on a take that is over too. | Wait, or move the strip to where there are dots. |
| "No sound kept from 1:23" | Both | You are looking back while listening, and the sound of that moment is no longer held. | Stop. Once the take is read, every moment shows. |
| "Working it out from the recording…", "Reading the sound from the recording…" | The first in the Profile, the second in the Scope | The sound of that moment is being read from the take's file. | Wait a moment. |
| "Couldn't read the sound here: …" | Scope | The take's sound file couldn't be read; the rest of the line says why. | Check that the file is still in its folder. |
| "This take's sound was removed, so there is no waveform to show." | Scope | The take was kept without its sound. The Scope can't show it again. | The Profile and the readings still work. |

---

Previous: [The Paper Strip](06-paper-strip.md) ·
Next: [Charts and Distributions](08-charts-and-distributions.md)
