# M3. The Sound Card's Clock

## What It Is

The sound card counts samples by its own quartz crystal. If the crystal
runs fast, the card's second is short, and every beat seems to come a
little late: the watch reads slow. The error is given in **parts per
million (ppm)**, + when the card runs fast.

| Card error | Rate error |
| --- | --- |
| 1 ppm | 0.09 s/d |
| 10 ppm | 0.86 s/d |
| 20 ppm | 1.73 s/d |
| 50 ppm | 4.32 s/d |

A sound card's crystal is commonly 10 to 50 ppm off, and holds that error
steadily. Two sound cards can read the same watch a few s/d apart.

## How It Is Worked Out

A take's readings are made on one clock, picked once from what the take
has, in this order:

| | Source | What it gives |
| --- | --- | --- |
| 1 | **Clock log rated by USB lines** | The log's pauses and steps, with the USB lines' steady error. |
| 2 | **Clock log** | Pairs of sound card time and computer time, written while recording. A fitted line follows drift and steps. |
| 3 | **USB lines** | A USB microphone picks up its computer's bus, which sends a packet every millisecond. Faint lines at exact multiples of 1 kHz land in the sound, timed by the computer. Where they fall on the card's clock gives the card's error. |
| 4 | **Known correction** | One set for the take, or the one kept for that input by Quartz Correction. |
| 5 | **None** | The readings stay on the card's clock. |

- **A short take's clock log** can't measure the card yet: it needs 10
  entries or more that agree to 20 ppm, about two minutes of recording. Until then
  the log gives the pauses only, and the rate goes on the USB lines or the
  known correction. On Windows it can take half an hour or more, as Windows
  passes sound on at the computer's own pace.
- **Quartz Correction** (on each card in Settings > Stations, chapter 3) times the card
  against the computer's clock while you listen, and offers to keep the
  error once it is known to half a ppm, after 20 minutes or more
  (70 on Windows). With no
  correction known, a chip on the Rate card says it is being measured, then
  offers the same Keep.
- **The correction:** a card `ppm` fast makes rates read slow by about
  `ppm × 0.0864` s/d. The app corrects exactly:
  `(1 + rate/86,400) ÷ (1 − ppm × 10⁻⁶)`, less 1, times 86,400.
- **True time** is the card's time mapped through the take's clock, with
  each pause's length added. Every reading, window and hour is placed on
  it.

## Why This Way

- **Where internet time (NTP) keeps the computer's clock right,** it is,
  over minutes, a far better reference than the card's crystal.
- **USB lines need no log,** so a recording made in another app can still
  be corrected, if it came through a USB microphone.
- **While you listen, the Rate card's big figure is on the clock the
  take will be read on** once saved and opened again, so the figure you
  watch is the one the take keeps: the correction kept for the input from
  the first second, then the recording's USB lines once 30 s of sound
  are in, read again at 1, 2, 4, 8 and 10 minutes. Until the lines are
  read, the hover says which clock the figure is on for now.
- **What moves at those marks:** every reading goes onto the new clock,
  the charts and the Paper Strip's dots already drawn included, so the
  strip's slope changes. The step is the card's error less any
  correction kept for the input: with none kept, a card 12 ppm slow
  moves the rate by −1.0 s/d at 30 s, and the hover then says
  "USB lines corrected the clock (card -12 ppm), moving the rate by
  -1.0 s/d". The later reads, on more sound, move it by a little,
  either way, or not at all. The lines replace a correction kept for the input; the
  two are never added. tg and other programs that
  read the recording read on the card's clock; `timegrapher analyze`
  applies the same USB lines or kept correction, and prints the
  card-clock figure beside it.
- **On an opened take with its own clock,** from USB lines, a clock log
  that measured the card well enough, or a correction saved with it, the
  big figure is corrected, and the hover says by how much and from what
  source.

## What the App Says

In the Rate figure's hover:

| The app says | What it means | What to do |
| --- | --- | --- |
| "For now this rate is on the sound card's clock. The recording's own clock (its USB lines) is read once 30 s of sound are in: 12 s so far." | The rate may step at 30 s, when the lines are read. With a correction kept, it says "the correction kept for this input" in place of the sound card's clock. | Wait for 30 s before you write the rate down. |
| "USB lines corrected the clock (card -12 ppm), moving the rate by -1.0 s/d" | The rate stepped because the clock changed, not the watch. | Nothing. This is the figure the take keeps. |
| "The USB lines read the card 151 ppm off, more than a sound card's clock should be, so they are not used. …" | The lines are past 100 ppm and there is nothing yet to check them against. | Plug the microphone straight into the computer, or listen for 4 minutes or more. |
| "The USB lines read the card 151 ppm off, and the computer's clock doesn't agree, so they are not used. …" | Checked against the computer's clock, the lines are wrong. | Plug the microphone straight into the computer. |
| "This input's clock hasn't been measured, so the rate includes the sound card's own clock error." | No lines, clock log or kept correction. The rate can be a few s/d off. | Listen for 20 minutes or more (70 on Windows) and keep the correction offered ([chapter 3](03-setting-up-the-microphone.md)). |

## When You'd Use It

- **Comparing takes from different microphones:** read the corrected
  figures, or the error between them can be the cards'.
- **Long takes and Power Reserve tests,** where hours are counted: they
  are counted on true time.
- **Checking a watch against a reference:** only a corrected rate is
  comparable with a time signal or a certified figure.

## What It Helps Find

- **A rate difference that is the card's, not the watch's,** between two
  setups.
- **Pauses and sleeps** in a long take, from the clock log.
- **Disagreement** between the USB lines and the clock log, by more than
  5 ppm and 2 of the log's standard errors, or between the USB lines and
  a kept correction by more than 5 ppm: the app says so in a caveat,
  since one of them is wrong.

## What It Can't Tell You

- **Without a log, lines or a kept correction,** nothing: the readings stay
  on the card's clock, and the Rate card says so: a chip, **Measuring Quartz
  Correction**, while listening, the Rate's hover after. A line-in or built-in sound input has no USB lines.
- **The computer's clock, through a hub, dock or Thunderbolt device.**
  The lines are timed by whichever USB controller sends the frames, so
  behind one with its own controller they time the card against its
  crystal. So a reading more than 100 ppm off, past most sound cards'
  crystals, is checked against the computer's clock, which takes
  4 minutes of listening or more, longer where the computer is busy. On
  an opened take its clock log is used, from about 3½ minutes on.
  Within 5 ppm of each other, the lines correct the rate, and the hover
  says that the computer's clock agrees. Further apart, they are not
  used. The Rate hover says so, and so does the click on **Measuring
  Quartz Correction**: "The USB lines read
  the card 151 ppm off, and the computer's clock doesn't agree, so
  they are not used. If the mic is plugged into a hub, dock or
  Thunderbolt device, plug it straight into the computer." A recording
  with no clock log has nothing to check them against, so there they are
  not used either. An error under 100 ppm is not checked this way.
- **A busy computer** delivers sound less evenly, so Quartz Correction's
  offer can come later.
- **The computer's own error.** The USB lines are timed by the computer's
  crystal, which internet time doesn't correct. The clock log and Quartz
  Correction go by the computer's clock. That is better only where the
  computer corrects its clock's speed, not just the time it shows. Where it
  doesn't, they agree with the lines, all are wrong together, and the app
  can't tell. Two such computers were measured: a Windows PC ran 11 to
  12 ppm fast, so rates corrected on it read 1.0 s/d low, and a tablet about
  54 ppm fast, 4.7 s/d low. Watches compared on one computer still compare,
  but their rates are not true ones.
- **Automatic time may not be enough.** It was on for both. The Windows PC
  set its clock right about once a day, by up to 2.5 s, and ran as fast as
  before in between. Turn it on all the same: a computer that does correct
  its clock's speed needs it. A clock log can then show that the crystal is
  off, by the disagreement under
  [What It Helps Find](#what-it-helps-find). The rate still goes on the USB
  lines.
- **The ± of a clock timing** says how closely the card was timed against
  the computer's clock, not how true that clock is.

---

Previous: [M2. Rate](m2-rate.md) ·
Next: [M4. Amplitude and Lift Angle](m4-amplitude-and-lift-angle.md)
