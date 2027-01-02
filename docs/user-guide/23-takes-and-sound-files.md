# 23. Takes and Sound Files

**What it covers:** what a take is on disk, how it is kept as it is
heard, how to open a recording made elsewhere, and how to keep a long
take's readings without its sound.

**Why you'd use it:** a take holds the sound itself, not just the
figures, so it can be read again later by a newer app, checked from the
command line, or sent with a problem report. Knowing where it is and
what is in it lets you back it up, move it, or free the disk without
losing what matters.

## Keeping a Take

Chapter 2 ([Stop and Save](02-your-first-take.md#stop-and-save)) gives
the Save menu. Beyond it:

- **A watch's take saves itself.** A take started from a watch in the
  Watches view, and a Quick Listen take once kept, records into its
  folder as it goes: every 5 s of sound is added, so a crash or a power
  cut costs only seconds. The status bar says "Saved", and Stop closes
  the take with no question.
- **A test with no watch picked asks where it goes** when it ends:
  **Keep in Unsorted** (the default), **Keep in a Watch…** or **Throw
  Away**. A test's sound is always asked about; a Quick Listen take's
  is asked about once it is longer than 5 min, and before a watch is
  picked or a New Test set up over it.
- **Save**, in the File menu, keeps the take: into the watch picked,
  into Unsorted after Quick Listen, and otherwise into a folder you
  pick. **Save Again** (Ctrl+S) brings that copy up to date, and **Save
  As…** (Ctrl+Shift+S) copies it to a new folder.
- **New Session**, in the File menu, clears the Bench for the next watch
  or position. Pressed while listening, listening carries on into the
  new session.

**Sound not yet saved** waits in a folder of the app's own, which the
system doesn't clear. If the app is stopped without asking (a crash, a
logout, a shutdown), a test's unsaved sound, a Quick Listen's longer
than 5 min, or a Power Reserve Test's
analysis kept with Analysis Only (chapter 21), is offered at the next
start (after a logout or shutdown, only if over 5 s): the status bar
shows **Unsaved Take Found…**:

| Button | What it does |
| --- | --- |
| **Open** | Analyses it here, as the watch it was heard with, and offers it again next time. |
| **Move To…** | Moves its folder into one you pick, to open later with Open Folder…. |
| **Delete…** | Deletes it, after asking. |
| **Later** | Leaves it for the next start. |

For a take that was saving itself, all but its last few seconds are
already in the take, so the message offers **Open Take** and **Delete
Copy…** instead. If the take couldn't be written for a while, as on a
full drive, the message says how much sound it lacks, and offers the copy
with the buttons above. Nothing adds that sound to the take, so keep the
copy.

With more than one, as after a crash with several stations listening,
the status bar gives their number, and each answer, **Later** included,
goes on to the next. The message says which station recorded it, and
**Open** and **Open Take** open it on that station's tab.

## Keeping the Analysis Only

A long take's sound is large: 0.35 GB an hour at 48 kHz, 16-bit, before
it is kept as FLAC. Two ways keep the readings without it:

- **Keep Analysis Only…**, in a take's menu ([chapter 22](22-watches-view.md#a-takes-menu)), reads the take once more,
  writes its analysis beside it, checks it reads back, and only then
  deletes the sound, keeping every other file in the take. It asks
  first, giving the take's size and its sound's. It is greyed out for a
  take whose `session.toml` lists its sound files by name, and refused
  for one with sound in a subfolder or a linked file.
- **Save Analysis Only…**, in the File menu, for a microphone session
  once listening has stopped: writes a new folder, named with
  `_analysis` on the end, holding the readings and no sound. The sound
  on the Bench stays unsaved, and Save can still keep it.

What still works on such a take: the readings, the Paper Strip, the
charts, Steadiness, the position stretches and the Positions Test. What
doesn't: measuring it again with other settings, and the Scope, which
needs the sound. Masks can still be changed. Keep the sound when you may
want the take read again by a later version, or sent with a problem
report.

## Opening a Recording

**File > Open Recording…** opens a WAV or FLAC file; **File > Open
Folder…** opens a take, or a folder of one run's files. Dropping a file
or folder on the window does the same, except on Wayland. Each opens in a
tab of its own (chapter 4). When you have watches, the app first asks
where it goes:

- **Add to a Watch** copies it into the watch picked, or a **New
  Watch…**, as a take of its own. It asks only for what neither its
  files nor the watch say: **Beat Rate**, **Lift Angle**, **Position**
  and **Started**.
- **Just Open It** opens it where it is, not in your watches.

With this question on show, dropping another file on the window does
nothing: answer it first. A file or a folder with no WAV or FLAC in it is
refused before the question, unless it is a take kept as its analysis alone,
which opens. The refusal is a red notice at the right of the status bar:
click it for the whole message. A folder that holds several takes isn't opened as one: the
message lists them, and asks you to open one.

A take already in your watches opens as its own watch's, whichever watch
was picked, so a lift angle set then goes to the right one.

A recording opened is analysed whole, all at once. A take with its
`session.toml` brings back its watch, calibre, lift angle, beat rate and
position stretches, so Steadiness tests each position on its own.
Without one, the settings go back to their defaults (no watch or
calibre, 52°, the beat rate found, Dial Up), except that a position
named as a word of its own in the file's name (`reverso_DU_01.flac`) is
taken.

**A folder of segments,** such as a recorder's hourly files or a night
split into 10-minute FLACs, opens as one recording. Its files are joined
in the order its `session.toml` lists them, otherwise in name order with
a run of digits counted as a number (`part2` before `part10`). When a
file's date says it was written well before the one joined ahead of it,
the window says so, so a misnamed file shows. A 16-hour night takes some
minutes to read; the window shows the hours done and the time left.

**Opening again is fast:** the beats found are kept in the system's
cache folder, so a take opens again in seconds. The copy is used only
for the same files (each one's place on disk, length, modified time and
samples taken through it), the same settings and the same build;
anything else, a take moved or renamed included, reads the sound again.

### When an Old Take's Figures Change

The sound in a take never changes. The figures are worked out from it, and
these steps work them out again:

| What you did | What can move |
| --- | --- |
| **Updated the app** | Every take is read again by the new version's methods, the first time the Watches list shows it or you open it. A change is usually small. The release notes say what was changed. |
| **Set another lift angle, calibre or beat rate** on the take | The amplitude follows the lift angle; every figure follows the beat rate. |
| **Moved or filed it** under another watch | It takes that watch's calibre, lift angle and beat rate ([chapter 22](22-watches-view.md#a-takes-menu)). |
| **Masked a stretch**, or painted a position | Only what is left is read. |
| **Stopped listening** | A take's own figures are read again from the start, on the clock found from all of it, so they can differ a little from the last ones shown live. |

A take kept as its analysis alone has no sound to read again. Its beats and
the amplitudes of its short windows stay as they were first found. The rate
and the other figures are worked out from those each time, so a later
version can still move them a little. Moved to another watch, it takes only
that watch's name.

## What Is in a Take

Each take is a folder, named by when it started (`2026-10-20 14.32`), with
"Power Reserve" after it for a Power Reserve Test's take (`2026-10-27
16.27 Power Reserve`). Its positions are in its row in Watches, not its
name: a take can change position as it goes, and its folder is never
renamed. A recording added as a take has its one position in its name
(`2026-10-20 14.32 Dial Up`).

| File | What it holds |
| --- | --- |
| `audio-001.flac`, … | The sound as captured: mono, 16-bit, in files of at most an hour. The hour being recorded is a WAV, kept as FLAC once it closes, checked sample for sample. |
| `clock.csv` | The computer's time against the sound card's samples, every 10 s, for the true clock (M3). |
| `temperature.csv` | Only with a [temperature sensor](05-the-readings-cards.md#temperature): the temperature every 10 s of the take. |
| `session.json` | The watch the take was begun on, position, lift angle, beat rate, input, the temperature typed in if any, start and end, position changes, and any break, such as the computer sleeping. |
| `session.toml` | What `timegrapher session` reads: the watch, calibre, lift angle, beat rate, and each stretch in one position with its start and end. Your note on the take is its `notes`. |
| `photos/` | Only with photos on the take: those you added in the Notes pane. |
| `poise-test.json` | Only after a Dynamic Poise Test: marks the take as one, so the Watches list names the test. |
| `poise-trial.json` | Only where you recorded a trial correction after a Dynamic Poise Test: what was changed, and where ([chapter 20b](20b-dynamic-poise-test.md)). |
| `power-reserve.json` | Only after a Power Reserve Test: how long the watch ran and how the run ended ([chapter 21](21-power-reserve-test.md)). |
| `positions-test.json` | Only after a Positions Test: its results, for the test 24 hours later, or, for that test, its results with the full-wind ones it was set against (chapter 20). |
| `test-marks.json` | Only after a guided test: what the test marked each stretch (Before Test, Settling, Not Used), so the strip shows the test as it ran when you open the take again. |

At start-up the app keeps as FLAC any hour of a saved take still in WAV,
in the background ("Keeping saved takes as FLAC: 2 of 5"). An hour an
older version saved at 24 bits, or as floating point, is rounded to 16
bits as it is kept, as every take is now. A few unusual sample rates
stay WAV.

**The Watches folder** holds every watch and take:

```text
Timegrapher Data/
  library.toml
  Two-Tone Diver/
    watch.toml
    photos/
    takes/
      2026-10-08 11.31/
  Unsorted/
    takes/
```

Nothing in it records where it is, so it can be moved, synced or backed
up whole. Chapter 24 gives where it is and how to move it.

Two things are kept in the app's settings folder, not the Watches
folder: each sound input's stored clock correction (`clocks.json`, M3),
used for a recording with no clock log of its own or too short a one, and the calibres you
added (`calibres.json`, chapter 24). Back up that folder too, and copy
it with the Watches folder to a new computer. Chapter 27 gives where it
is on each system.

## What to Look For

| What you see | What it can mean |
| --- | --- |
| A take marked Incomplete | Some of its sound files are missing, often a copy or sync not finished. The app changes nothing in it. |
| The window naming a file out of date order | A segment named out of its place in the run. |
| Unsaved Take Found at start | A test's sound, or a Power Reserve Test's analysis with Analysis Only, from a run that didn't end normally. |

## What It Can't Tell You

- **A take that lost its sound can't be measured again.** Keep Analysis
  Only can't be undone.
- **Whether a copy elsewhere is whole.** A take copied in part shows as
  Incomplete only where its listed files are missing.

---

Previous: [The Watches View](22-watches-view.md) ·
Next: [Settings and Calibres](24-settings-and-calibres.md)
