# 3. Setting Up the Microphone

A good rate needs only the loud drop. A good amplitude and beat error
also need the quiet unlock, timed the same way every beat. So a setup
that gives a steady rate can still give a poor amplitude.

The aim: firm contact, enough level, no clipping, and no processing of
the sound on its way in.

## Choosing a Microphone or Stand

**What it has to do:** hear the quiet unlock as well as the loud drop.
That takes the watch pressed against the pickup, so the sound travels
through the case and not through the air.

| Kind | What you get | Why it matters |
| --- | --- | --- |
| **A timegrapher stand or cradle** with a contact (piezo) pickup | The watch clamped against the pickup, held the same way each time, and turned to each of the six positions. | The setup this guide assumes. It hears the unlock, and the positions test (chapter 20) needs the clamp. |
| **A USB (Universal Serial Bus) stand** | Shows up as a microphone, by its name. | The easiest to connect. A cheap one often arrives with automatic gain on: turn it off (below). |
| **A stand with its own amplifier box** | An audio output from the box, into the computer's line-in or microphone jack, often through an adapter cable. | Check the cable's wiring before you plug it in (below). |
| **A desk, podcast, headset or laptop microphone** | Sound through the air. | It often hears the drop but not the unlock, so the rate works and the amplitude doesn't, and many apply voice processing to what they hear. Not a timegrapher microphone. |

![A USB timegrapher stand: a contact pickup over a clamp that holds the watch, on a frame, with a USB cable](images/usb-stand.jpg)

**A USB stand.** The pickup sits over a clamp that holds the watch
against it, on a frame that sets the clamp at an angle. One USB cable
carries both its power and its sound; the computer lists it as a
microphone.

![A USB cradle: a small block with a clip that holds the watch against the pickup, and a USB cable](images/usb-cradle.jpg)

**A USB cradle.** A pickup in a small block, with a clip that holds the
watch against it. It connects the same way as the stand.

**A stand with its own box** is taken into the computer with a splitter
and an adapter cable. [Chapter 3b](03b-weishi-type-stand.md) shows the
cables, finds the pins with a meter and goes step by step, for a
"1000" or "1900" Weishi-type stand.

**Before you plug in an adapter cable** from a stand's own connector to
an audio plug, check its wiring against the stand maker's diagram, or
with a meter, rather than guessing:

- Some stands carry their power on one pin of the same connector. Wired
  to the plug's tip, it sends a steady voltage into the computer's input
  and no ticks.
- Only the stand's signal and its ground belong on the plug: the signal
  on the tip, the ground on the sleeve.
- A tip-and-sleeve (mono) plug in a stereo jack puts the signal on the
  left channel, and the right channel can pick up hum. The app mixes the
  channels to mono, so that hum is added to every tick: a low signal
  figure, or hum in the Tick Tock Profile, can come from it.
- On Linux, unplugging and replugging a jack can switch the sound card to
  a different input, such as the rear microphone jack. If the stand goes
  silent after a replug, check which input the desktop's sound settings
  show before you check the wiring.

**A ready-made adapter.** Instead of wiring a cable yourself, Tim Tells
Time's [Bench Timer Mic Adapter](https://benchtimer.timtellstime.com/#adapter)
takes the microphone from a Weishi 1000 or 1900 stand ("same GX16 plug,
same pin layout") to the computer over one USB-C cable. Its maker
describes it as GPS-calibrated, with a clock good to about ±0.2 s/d. It
is made for the maker's own Bench Timer app, and Tim has tested it with
Open Timegrapher and [confirmed that it
works](https://opentimegrapher.org/blog/2026-11-21-version-1-1/). It
isn't on sale yet: its page has a list to join for the first production
run.

**Check it works:** Quick Listen (chapter 2) with the watch on the stand.
The signal figure (below) should be well above 4×, and the Tick Tock
Profile (chapter 7) should show the quiet unlock as well as the drop. `timegrapher
doctor` (below) gives the same checks from the command line.

## Settings > Stations

Open Settings with the gear at the right of the top row, **Edit >
Settings…** (**Open Timegrapher > Settings…** on a Mac), or **Ctrl+,**
(**Cmd+,** on a Mac). Then pick **Stations**.

A **station** is one microphone and the watch on it. With one microphone
there is one station, Station 1. Each station listens in its own tab
([chapter 4](04-the-window.md#stations-several-watches-at-once)).

Settings fills the window, with its pages across the top: **General**,
**Stations**, **Calibres**, **Test Plans** and **Reports**. It opens at the
page you left. **Stations** has a card for each station, side by side where there
is room, so you can set up any station whichever tab is on show.

![Settings at Stations with two stations, a watch heard on each, marks 1 to 12](images/settings-stations.png)

| Mark | Control | What it does | Why you'd use it |
| --- | --- | --- | --- |
| 1 | The pages | General, Stations, Calibres, Test Plans and Reports ([chapter 24](24-settings-and-calibres.md)). | To move between the settings pages. |
| 2 | The name | The station's name, shown on its tab. Click it, or the pencil after it, to type another. Empty, the station is called by its number. A name another station has isn't kept: the old one comes back. | To tell your benches apart, such as by the stand on each. |
| 3 | The colours | The station's colour, on its card and its tab. | Put tape of the same colour on the stand. |
| 4 | The headphones button | Plays this station's microphone in the headphones ([Hearing the Watch](#hearing-the-watch)). | To hear which watch a microphone is on. |
| 5 | **Microphone** | Picks the station's input. A microphone another station has is greyed: one microphone serves one station. At the foot of the menu, **Show Every Input** lists every device the system offers, with its id, and **Rescan** looks for inputs again. | To choose the microphone the watch sits on. Rescan after plugging one in; Show Every Input when yours is missing. |
| 6 | **Level** | This microphone's peak, with its figure at the right. | To see the level while a watch ticks ([Setting the Level](#setting-the-level)). |
| 7 | **Input Level** | The microphone's gain, where the app can set it. | To bring the peaks into the shaded band. |
| 8 | **Reduce USB Whine** | Takes out the steady whine some USB stands add (below). Kept for each microphone. | When the beat under it shows ripples before the unlock. |
| 9 | The beat | This microphone's beat, live, with its unlock marked. | To check the watch is heard, and to see what Reduce USB Whine does. |
| 10 | The clock | The correction kept for this microphone's clock, or how far its timing has got: here **Timing "Stand Mic 1"** ([Quartz Correction](#quartz-correction)). | So every rate read on it is corrected. |
| 11 | **Remove Station** | Forgets the station's name and microphone choice, and closes its tab, asking first where it is listening, runs a test plan or holds sound not saved. Nothing saved is touched. Only shown with two stations or more. Greyed, with why in its hover, while Find Pairs listens, Set Up is open or the E-STOP holds a stand. | When a microphone is gone for good. |
| 12 | **Add Station** and **Find Stands** | Add Station adds a station on the first microphone no station has yet, or none if every one is taken. Find Stands looks for motorised stands ([chapter 3c](03c-motorised-stand.md)). | For each more microphone you time watches on. |

**Done**, at the top right, or a click outside closes Settings.

- **While this page is open, every station listens** on the microphone
  chosen for it, so its card can show its level and its beat: a card
  whose tab isn't listening says **Listening for Settings**. Nothing is
  recorded or kept, and it stops when you leave the page. A take under
  way goes on. While Find Pairs runs ([chapter
  3c](03c-motorised-stand.md#connect-the-stand)) the cards don't listen.
- **A card that can't listen** says **Not listening** and why, such as
  "Not listening: This input is busy or missing." It tries again by
  itself while the page is open.
- **A microphone unplugged** is not forgotten. The menu names it with
  **(not connected)**, or, if another is free, the station listens on
  that one and the row says "Its own microphone isn't connected. This one
  stands in." Plugged in again, the station's own microphone is used
  again.
- **On Linux** a USB microphone is kept by the USB port it is in. If the
  app can't tell which of two alike is the station's, the row says "This
  may be the wrong microphone": pick the right one in the menu.
- **While a test plan runs** on a station, its microphone menu is greyed.
- **Tap a microphone to find its card.** The card of the microphone
  tapped gets a ring in its colour and the word **Heard** beside its
  name.
- **Input Level** reads "Not adjustable here" for an input whose level
  the app can't set, as in this picture.
- **Level** shows the loudest sample of the last half second, against a
  shaded band at −10 to −6 dBFS. It says "Clipping: lower the Input
  Level." at once on a clipped sample, for 3 s after the last one.
- **Reduce USB Whine** takes out the steady high-pitched whine some USB
  stands add (lines at 1 kHz and its multiples). It is off by default.
  Switched on, the card takes 10 s to find the whine, then says "✓ Whine
  reduced." and shows the beat without it, or "No whine found on this
  input." Turn it on when the Tick Tock Profile shows a bumpy floor
  before the unlock, or you hear a whine.
  - **When it takes effect:** on headphones you hear the reduction once
    **Listen** finds the whine; the readings use it from the next
    **Listen**.
  - **A take is read one way from start to end,** as the switch stood
    when you pressed **Listen**. Change it during a take and the row says
    "This take is read without it. Stop, then Listen, to read with it."
    (or "This take is read with it. Stop, then Listen, to read without
    it.").
  - **The sound file stays as recorded.** The take keeps the choice, and
    the app takes the whine out each time it reads the take.
  - **Not changed by it:** the Level meter.
- **Automatic Gain** appears under Input Level for an input whose
  automatic gain the app can switch. Keep it off: see
  [Automatic Gain](#automatic-gain). It isn't in this picture, because
  these microphones have none.
- Automatic Gain, Reduce USB Whine and the kept clock
  belong to the microphone, so they follow it to whichever station has it.
- The **Stand** row, for a motorised stand, shows once a stand is found
  or a station keeps one: see
  [A Motorised Stand](03c-motorised-stand.md).

## Which Input to Choose

- **macOS and Windows:** pick the microphone by its name. Two alike on a
  Mac have a number after the name, such as **(14200000)**: it tells them
  apart. To see which is which, tap one and watch its level.
- **Linux:**
  - **System default (via PipeWire)** (or **via PulseAudio**) uses
    whatever input the desktop's sound settings choose. It works alongside
    other programs. Pick this, then choose the watch microphone in the
    desktop's sound settings.
  - An input marked **(direct)** goes straight to the sound card. It
    can't open while the desktop's sound server holds the card.
- The app asks for 48 kHz (48,000 samples a second), mixes to mono, and takes 16-bit samples where
  the device offers them. The status bar says what the input opened at.

## Setting the Level

**Why:** too quiet, and the unlock is lost in the noise. Too loud, and
the tops of the ticks are cut off (clipped), which moves the drop.

- The Level meter reads in **dBFS** (decibels relative to full scale): 0 dBFS is the loudest the input can
  record. −6 dBFS is half of that; −10 dBFS is about a third.
- **Aim for peaks in the shaded band**, −10 to −6 dBFS. That is loud
  enough to time the unlock, with room for a louder tick.
- **Linux:** move **Input Level** and let go; the change is made when you
  release it.
  - Input Level is the desktop's own input volume: moving one moves the
    other.
  - For a **(direct)** input this needs PipeWire, and a sound card that
    gives the input a gain of its own. Once you have moved it, the level
    then stays when headphones are plugged in or out. On another card it
    can jump: look at the Level meter after you plug something in.
- **macOS and Windows:** the system sets the level. **Open Sound
  Settings…** opens the system's input settings. Watch the Level meter
  here as you change it there.

### Clipping

**What it is:** a tick louder than the input can record, with its top cut
flat.

**What it does to the readings:**

- It moves the drop, so the amplitude and beat error move.
- The rate isn't affected.
- Turning the level down afterwards can't repair a clipped recording.

**How the app shows it:**

- The Level meter says "Clipping: lower the Input Level." the moment a
  sample reaches full scale, and keeps saying it for 3 s after the last one.
- The Amplitude and Beat Error cards show a chip such as **3% Clipped**:
  the share of the beats in the reading that clipped. It goes once the
  clipped beats leave the reading. If it stays with the level turned
  down, the sound is cut before it: lower the microphone's boost in the
  computer's sound settings.

### Automatic Gain

**Keep automatic gain off, wherever it is offered.** The app's switch
says so too: "Keep this off for steady readings."

**What it is:** the microphone, or the computer, turning the gain up
and down by itself to keep speech at an even loudness. It is made for
voices, not for timing a watch.

**Why it must be off:** a timegrapher reads the shape of each tick, and
automatic gain changes that shape from one tick to the next.

- **Between ticks** it turns the gain up, so the background noise rises
  through each gap. The quiet unlock, the first sound of the beat,
  arrives at a high gain.
- **On each tick** it turns the gain down, so the tick is squashed.
- **Amplitude and beat error** are timed from the unlock and the drop
  (chapter 1). When their loudness keeps changing, so can where the app
  finds them, and both readings can move with the gain, not the watch.
- **The level means little:** the Level meter and the signal figure
  measure a level that keeps being changed, so setting Input Level by
  them doesn't hold.
- **The rate** is the least affected, since it comes from the time
  between many beats, but the rest of the take is not to be trusted.

A cheap USB stand often arrives with automatic gain on and its level at
the top. With it off, every tick is heard at the same gain, the one
**Input Level** sets.

**Where to turn it off:**

- **In the app:** the **Automatic Gain** switch here. It shows only for
  an input whose automatic gain the app can reach. It is **off by
  default**, and kept for each input.
- Each time the app opens the input, it sets the switch again. Some
  stands turn it back on each time they are plugged in.
- If the microphone reports a different setting, the row says so: "The
  microphone reports its automatic gain on."
- **In the system:** on Windows, the input's Properties in the Sound
  control panel can show an AGC (automatic gain control) tickbox, and some sound drivers add
  their own; on Linux, the sound card's mixer can have an automatic gain
  switch, which the app's switch sets where it can reach it. Turn off
  noise suppression, echo cancelling and any "voice" or "enhancement"
  processing there too.
- **From the command line:** `timegrapher devices --agc-off` turns a USB
  microphone's automatic gain off on a Mac or Windows (chapter 25).
- The switch's absence doesn't prove the sound is unprocessed.

**How to tell it is on:** `timegrapher doctor` reports when the
background rises by more than 3 dB through the gap between ticks, the
mark automatic gain leaves (below).

## Hearing the Watch

A bench timegrapher lets you listen to the watch on headphones: a knock,
a rub or a hairspring touching often sounds before it shows. The app does
the same.

- **Headphones icon**, the last icon on the Listen card: click it to hear
  the microphone, click again to stop. It shows while you listen to a
  microphone, not on a recording you opened. It is off each time the app
  starts.
- **With several stations** you hear one at a time: the station whose tab
  is on show. On Settings' Stations page you hear the card you click
  instead, and its headphones button is lit; click the button to stop.
- **Settings > General > Headphones:** **Output** picks where you hear it
  (the system's own output unless you pick another), and **Volume** how
  loud, from 0 to 100% (40% to begin with).
- **Use headphones.** Speakers near the microphone are heard by it too.
- What you hear changes nothing that is measured or saved.

## The Signal Figure

The status bar shows **signal**, for example **signal 15.2×**, while
listening.

- **What it is:** how far a typical tick's peak stands above the typical
  level between ticks.
- **Noise alone** reads under 4×. Listening counts beats only from
  sound at 4× or more, unless they clip.
- **What it doesn't tell you:** it measures loudness, not the shape of
  the tick. Hum, knocks, or a holder that smears the sound can still
  give a high figure. Check the Tick Tock Profile as well.

**Good practice:** a clean unlock matters more than a loud tick. The
amplitude and beat error are timed from it: "It is essential that the
onset of the first sound (unlocking) is detected reliably" ([Witschi 2025](https://www.witschi.com/wp-content/uploads/firmwares/8Z1UtLGf/20251118_witschi_testing-methods-for-mechanical-watches_en.pdf),
p. 11). Check that the Tick Tock Profile's Unlock mark sits on a clear
first sound before you trust the figures (chapter 7).

## Quartz Correction

Quartz Correction is at the foot of each station's card, in **Settings >
Stations** (mark 10 above).

**What it is:** the sound card times the sound by its own quartz crystal.
That crystal is usually 10 to 50 parts per million (ppm) off, which moves
every rate by 1 to 4 s/d.

**How the app measures it:**

1. While a station listens, with or without a watch, the app times its
   sound card's clock against the computer's. Its card shows how much of
   the 20 minutes has been heard. A break in listening starts the time
   again. Listening for Settings alone times nothing.
   On Windows it takes 70 minutes, not 20: Windows passes sound on at the
   computer's own pace, so the microphone's clock takes longer to show.
   With no correction kept, and no USB lines that give one, a chip on the
   **Rate** card says **Measuring Quartz Correction** too. Click it for the
   time heard so far.
2. After that time in one go, once the error is known to half a ppm,
   the card offers it with a **Keep** button. The chip on the **Rate**
   card then says **Quartz Correction Ready**, and a click on it offers
   the same **Keep**. With a correction already kept, a new one is
   offered only where it differs by more than 2 ppm.
3. Keep stores it for that microphone. The card then gives the error, when it was measured and over how long.

**Forget** removes a kept clock, after asking. Rates from that microphone
are then uncorrected in the app, on the command line and in the MCP
(Model Context Protocol) server, and getting it back takes another 20
minutes (70 on Windows).

Clocks kept for microphones no station has are under the cards: click
**Kept clocks of 2 other microphones ›** (with their number) to list them.

**What it changes:**

- The **Rate** card's big figure is corrected with it from the first
  second you listen, and its hover says by how much and when the
  correction was kept.
- With a USB microphone, the recording's own USB lines take over once
  30 s of sound are in (M3).
- A saved take is read on its own clock log instead, once the log is long
  enough to measure the card (about two minutes), so a reopened take
  is corrected for the card it was recorded on.

**When to use it:** once for each microphone you use regularly. Measure
it again after changing the microphone or sound card behind an input's
name.

**What it needs:** the computer's clock kept by internet time (NTP, the Network Time Protocol).
[M3](m3-the-sound-cards-clock.md#what-it-cant-tell-you) says where that isn't enough. A busy computer
delivers sound less evenly, so the offer can come later.

## Placing the Watch

- **Firm, repeatable contact.** Seat the watch the same way each time.
- **Stop rattles.** A loose bracelet or clasp against the holder adds
  knocks.
- **Isolate the stand** from the desk. Typing or a knock on the table
  shows as a jump.
- **Change one thing at a time.** If you change the holder, the contact
  or the level, note it: the readings may change with it.

## When Listening Stops

- If the input can't be opened, fails in another way than below, or sends
  no sound at all in its first 3 s, the app stops listening and says why. A Power Reserve Test
  waits instead, as below.
- If an input that has sent sound falls silent, the app opens it again
  after 3 s, then every 10 s, and carries on with the same take, the time
  lost left out as a break. The status bar says "No sound is arriving from
  this input. The take carries on, and ends if none comes for 10 min."
  On Linux, System Default is opened again only while the computer's
  default is still the same input.
- If a microphone is unplugged, or Windows takes it away as you connect
  with Remote Desktop, the same happens, starting at once, and even a
  moment lost is left out as a break. The status bar
  says "This microphone was unplugged, or the computer took it away. The
  take carries on, and ends if it isn't back in 10 min." Plug it back into
  the same port. The take never goes on with another microphone.
- A watch that is silent or too quiet is different: listening carries
  on, and the cards say **Waiting for Beats**. **Stop With No Beat** ends
  a take whose watch has stopped
  ([chapter 24](24-settings-and-calibres.md#general)).

## Checking from the Command Line

`timegrapher doctor` checks a microphone or a recording: peak and
average level, clipped samples, beats found, and whether the background
rises between beats (a sign of automatic gain).

```sh
timegrapher doctor --file watch_DU.flac
timegrapher devices
timegrapher doctor --device "USB"
```

- Stop listening in the app first if the device can't be shared.
- On Linux, doctor can suggest mixer changes. It makes them only with
  `--apply`. Read the suggestions first.
- If the computer falls behind and loses some sound, doctor says so and
  listens again for as long. If it repeats, close other programs.

## What the App Says

| The app says | What it means | What to do |
| --- | --- | --- |
| "Not listening: This microphone isn't connected." | The station's microphone is unplugged, or the computer no longer lists it. | Plug it in, or pick another in the **Microphone** menu. |
| "Not listening: This input is busy or missing." | Another program holds the input, or it is gone. On Linux it is often the desktop's sound server that holds a **(direct)** input. | Pick the system default instead, or close the program that uses it. |
| "Not listening: The computer fell behind reading this input." | The computer was too busy, and some sound was lost. | Close busy programs, then **Listen** again. |
| "Not listening: The sound card refused this input." | The input can't be opened as it is set. | Pick the system default, then choose the jack in the desktop's sound settings. |
| "Not listening: This input sends sound faster than real time." | Its sound comes faster than the clock runs, so a watch can't be timed from it. | Choose another input. |
| "Not listening: The sound system didn't start the sound within 5 s." | The computer's sound system is stuck. | Choose another input, or restart the desktop's sound server. |
| "Its own microphone isn't connected. This one stands in." | The station listens on another microphone until its own is back. | Plug its own in, or pick the one you want. |
| "Pick Station 2's microphone in Settings › Stations." | With several stations, one with no microphone picked can't listen: the system default may be another station's. | Pick one on its card. |
| "Choose this station's microphone first" | Reduce USB Whine is kept for a microphone, and this station has none. | Pick its microphone. |
| "Clipping: lower the Input Level." | A sample reached full scale in the last 3 s. | Lower **Input Level**, or the level in the system's sound settings. |
| "No clock kept yet. It is timed while this station listens." | Rates on this microphone include its clock's error, unless its USB lines give a correction ([M3](m3-the-sound-cards-clock.md)). Normal for a new one. | **Listen** for 20 minutes (70 on Windows), then **Keep**. |
| "24 min heard. A steadier measurement needs a little longer." | The 20 minutes (70 on Windows) are heard, but the clock's error isn't yet known to half a ppm. | Keep listening. |
| "The clocks kept for "USB PnP Sound Device" aren't used: …" | Clocks were measured on more than one input of that name, and the app can't tell which one this is, so it corrects with none. | **Listen** for 20 minutes (70 on Windows) and press **Keep** for this microphone. |
| "Can't hear the microphone: …" | The headphones' output didn't open, and the headphones icon went off. Listening goes on. | Pick another **Output** in **Settings > General**, then click the icon again. |
| "Put a ticking watch on this microphone to see its beat." | The card hears no beat. | Put a running watch on the microphone, and check the level. |

---

Previous: [Your First Take](02-your-first-take.md) ·
Next: [Using a Weishi-Type Stand](03b-weishi-type-stand.md)
