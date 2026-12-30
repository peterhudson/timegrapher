# Setting up: software, microphone and the test

A timegrapher is only a stopwatch with very good ears. If the ears are
deaf, deafened or listening to the fridge, every number after that is
rubbish. Get this right first and you'll save yourself a lot of puzzling.

**Ask before changing any setting on the person's computer.** Say what
you want to change, why, and how to put it back. Wait for a yes.

## 1. Getting the program

The program is a command-line tool, `timegrapher`, built from the Rust
source.

```sh
timegrapher --version          # already installed?
```

If not:

1. Install Rust if needed (https://rustup.rs; ask first, it installs into
   the user's home directory).
2. In the repository: `cargo build --release`.
3. The binary is `target/release/timegrapher`. Either use that path or copy
   it somewhere on the PATH (ask first).

Live sound input (`devices`, and `doctor` listening to a microphone) is
the default `live` feature. On Linux it needs the ALSA development package
and `pkg-config` (`libasound2-dev` on Debian/Ubuntu, `alsa-lib-devel` on
Fedora; ask before installing). If that can't be installed,
`cargo build --release --no-default-features` builds without live input:
`analyze`, `shape`, `long` and `doctor --file` still work on recordings
made with other tools. On Linux, `doctor` also uses `amixer` (package
`alsa-utils`) to read and set the mixer.

## 2. The microphone

### What works

- **A timegrapher microphone with a clamp** (the stand that comes with a
  Weishi, or one of the cheap USB stands). The watch is held in the clamp
  and the sound travels through the clamp into a contact pick-up. This is
  by far the best option.
- A contact (piezo) pick-up with a preamp, the case back pressed against it.
- A phone or laptop microphone will sometimes pick up a loud watch in a
  silent room, but rate is all you'll get with any confidence; the
  amplitude needs the faint unlock sound, which gets lost.

Sample rate: record at 44.1 or 48 kHz. The tick is a broadband impact
sound; tg, the open-source timegrapher this project is checked against,
samples at 44.1 kHz and filters around 3 kHz
([tg.h](https://raw.githubusercontent.com/vacaboja/tg/master/src/tg.h)).
A lower sample rate throws some of it away.

### Worked example: the cheap USB C-Media stand

A very common cheap USB timegrapher microphone is a C-Media USB audio
device. It only does **48 kHz, 16-bit, mono**, and it ships with
**automatic gain control on and the mic level at maximum**. Automatic gain
pumps the level up between ticks and squashes the ticks themselves; full
level clips every tick flat. You can still get a rate out of that, but the
amplitude and the tick shape are garbage.

The fix that worked on this project's own stand:

```sh
amixer -c <card> sset 'Auto Gain Control' off
amixer -c <card> sset Mic 10        # about 10 of 16 steps
```

`timegrapher doctor` on such a stand reports `agc_suspected` and
`clipping` and proposes exactly these commands.

### Finding the device

```sh
timegrapher devices          # every input, its sample rates, formats, channels, and the default
timegrapher devices --json
```

Pick the timegrapher stand, not the laptop's built-in microphone. A
USB stand usually shows up under the chip maker's name ("USB PnP Sound
Device", "C-Media", "USB Audio") rather than "timegrapher".

### Checking the signal with `doctor`

With the watch clamped, wound and running:

```sh
timegrapher doctor --device "USB PnP Sound Device" --seconds 10
timegrapher doctor --card 2 --json           # Linux: by ALSA card number
timegrapher doctor --file take.wav           # check an existing recording
timegrapher doctor --device NAME --save check.wav   # keep the few seconds it heard
```

It reports peak and RMS level (dBFS), clipped samples, the background
level between ticks, the **signal** (how many times louder the typical
beat is than the typical background, the same "signal N×" the desktop
app shows, with its band), whether the
background rises between ticks (the sign of automatic gain), the beat rate
it detected and beats found against expected, a quick rate and beat error
(a few seconds only; don't read the watch from it), and a list of what
it detected, each with a `code`. On Linux it also reads the card's mixer
(`amixer`) and shows the level and auto-gain controls.

It gives no verdict and always exits 0: the table says what each code
measures and what usually fixes it, and the signal table below what the
project found each level good for.

It changes nothing unless you give `--apply`, and **you only give
`--apply` after the person has agreed** to the specific fix it proposed.
Every proposed fix carries `requires_consent: true` for that reason.
`--apply` only runs commands (on Linux, `amixer`); on macOS and Windows
the fixes are instructions for the person to follow. After applying, a
live `doctor` checks again and reports the result under `after`.

| Code | What was measured | Usual fix |
| --- | --- | --- |
| `silent` | Nothing, or digital silence. | Wrong device; device muted; mic not plugged in; on macOS the terminal hasn't been given microphone permission. |
| `too_quiet` | Peaks below −30 dBFS. | Raise the mic level; clamp the watch firmly; make sure the case touches the pick-up. |
| `clipping` | Samples at full scale, or flat-topped peaks below it (clipping in the analogue stage). Amplitude and shape may be off; the rate is not. | Lower the mic level (it suggests about −6 dB and a re-check); turn off any "boost". With the peak well below 0 dBFS, the sound was probably cut before the level is set: lower the boost first, as a lower level alone just makes the cut sound quieter. |
| `hot` | Peaks above −6 dBFS, not yet clipping. | Lower the level a step or two; a fully wound watch at high amplitude is louder. |
| `agc_suspected` | The background rises by more than 3 dB through the gap between ticks: automatic gain turning down on each tick and back up in the gaps. | Turn off auto gain / AGC / "audio enhancements". |
| `no_ticks` | No regular beat found (as `analyze` finds it, with no rate or beat error given), or signal below 3×. | Watch stopped? Not touching the mic? Very noisy room? Wrong device? Wrong beat rate (give `--bph`)? |
| `sound_lost` | The computer fell behind reading the input, and some sound may be lost. The check reads the longest stretch without a loss (`duration_s`). | Close busy programs and the system's sound settings, then check again. |

The signal figure (`signal_x`) is how many times louder the typical
beat is than the background between beats. What each level is good for
is the project's rule of thumb, from its own added-noise tests of
2026-10-09 (not yet published), not a property of the microphone. Under
10×, press the watch more firmly against the pickup or raise the input
level a little; look for mains chargers near the mic, fans, or a hand on
the stand. `doctor` has no notch; the measuring commands (`analyze`,
`shape`, `profile`, `long`, `series`) take `--notch` for steady tones.

| Signal | What the project's tests found could be trusted |
| --- | --- |
| 10× and above | All readings |
| 5 to 10× | The rate; amplitude and beat error may be off on some watches |
| 3 to 5× | The rate only |
| Below 3× | Nothing. An empty stand can read up to about 3.5×, so trust `watch_heard`, not the figure, for whether a watch is there |

The signal measures loudness, not the shape of the tick: hum, knocks or a
holder that smears the sound are not caught by it. A movement in a plastic
holder can read 10× and still give amplitude and beat error that are
off; `profile` shows whether the marks sit on the right sounds.

What the project aims for: tick peaks around −10 dBFS (the level `doctor` aims for, with
room for a louder watch), no clipped samples, the background flat between
ticks, signal 10× or more, and all the expected beats found.
`suggested_gain_change_db` in the JSON says how far to move the level.

### Per-OS mixer advice

Always ask before changing any of these, and tell the person how to undo it.

**Linux (ALSA, PipeWire, PulseAudio)**

```sh
arecord -l                         # list capture cards; note the card number
amixer -c 2 scontrols              # the controls this card has
amixer -c 2 sget Mic               # current level
amixer -c 2 sset 'Auto Gain Control' off
amixer -c 2 sset Mic 10            # set a level (steps or a percentage, e.g. 60%)
alsamixer -c 2                     # interactive: F4 for capture controls, M to mute/unmute
```

PipeWire and PulseAudio sit on top of ALSA, and on most desktops one of
them is running. For a USB microphone with a hardware capture control,
their source volume *is* that control: PipeWire (WirePlumber) and
PulseAudio drive the ALSA level from it, and WirePlumber writes its saved
volume back to the card whenever the microphone is opened, and whenever
headphones or a microphone are plugged into or out of a built-in sound
card, even during a recording. So a level set
with `amixer` lasts only until then; a saved 100% comes
back as full gain (16/16 on the C-Media). Make the change that lasts in
the sound server instead: find the source with `wpctl status` and set it
with `wpctl set-volume <id> 60%` (PipeWire), or
`pactl set-source-volume <name> 60%` (PulseAudio), or the desktop's
sound settings, then run `doctor` again to see which ALSA level it
produced and adjust until the peaks sit near −10 dBFS. Use `amixer` for
a quick test, or on a system with no sound server, where
`alsactl store` makes the level survive a reboot (ask first; it may need
root).

If the person uses the desktop app (`timegrapher-app`), its **Input
level** slider under the device menu does this for them: for the system
default input it sets the sound server's volume, for a direct device the
volume PipeWire keeps for that input (or the card's own control, without
PipeWire, or for an input with no gain of its own there), with a peak meter marked at the −10 dBFS target and the
−6 dBFS limit. Point them to that before any command line.

**macOS**

- *Audio MIDI Setup* (Applications › Utilities): select the USB microphone
  in the left list, choose the Input tab, set the format to 48,000 Hz and
  bring the input volume slider down until `doctor` stops reporting
  clipping. macOS shows no setting for a USB microphone's own automatic
  gain (the C-Media stands turn it on at every plug-in);
  `timegrapher devices --agc-off` turns it off over USB, and the desktop
  app's Automatic Gain switch (Settings › Stations) does the same each
  time it opens the microphone. On the project's stand it took the Mac
  from clipping on every beat at the lowest input volume to a clean
  signal.
- *System Settings › Sound › Input* has a second input level slider.
- *System Settings › Privacy & Security › Microphone*: the Terminal (or
  whichever app runs `timegrapher`) must be allowed, or the input is
  silent.
- Turn off *Voice Isolation* / *Mic Mode* effects if offered; they're
  processing, and processing destroys tick shape. A plain recording may
  not pass through them, but turning them off costs nothing.

**Windows**

- *Settings › System › Sound › Input*: choose the device, then its
  *Properties*. Set the input volume, and turn **off "Audio enhancements"**
  (on Windows 11 this is a drop-down; on older versions an "Enhancements"
  tab with "Disable all enhancements").
- A USB microphone's own automatic gain is an "AGC" box on the *Levels*
  or *Custom* tab below; `timegrapher devices --agc-off` and the desktop
  app's Automatic Gain switch turn it off too.
- In the older *Sound control panel* (`mmsys.cpl`), Recording tab ›
  device › Properties: the *Levels* tab (level and any "Microphone Boost"),
  *Enhancements* (disable all), *Advanced* (set 1 channel, 16 bit, 48000 Hz
  if offered, and untick "Allow applications to take exclusive control" only
  if another app is grabbing the device).
- *Settings › Privacy & security › Microphone*: let desktop apps use the
  microphone.
- Some USB mics also expose "AGC" in the *Levels* or *Custom* tab.

## 3. Physical set-up

- **Clamp the watch firmly** in the stand's jaws, case against the
  microphone. A watch that can rattle in the clamp gives a scattered trace
  and odd tick shapes. Don't over-tighten on a thin case or crystal.
- Strap or bracelet out of the way so it doesn't rest on the desk or touch
  the stand.
- **Quiet room.** No fans, no fridge compressor, no washing machine. Put
  the stand on a soft mat, not directly on a desk that hums.
- **Mains-powered gear causes hum.** Laptop chargers, monitors, LED lamp
  drivers near the stand or on the same USB hub. Try the laptop on battery.
  `--notch 50,100,150` (or 60, 120, 180 in North America) for steady hum;
  steady high whines can be notched too.
- **Don't touch anything** while it records. Every knock is a false tick.
- Quartz watches won't work; there's no escapement to hear.

## The test

### Wind and settle

- **Fully wind.** A manual-wind watch: wind until you feel it stop, gently,
  never force. An automatic: the maker's manual gives the number of crown
  turns where it says; otherwise this skill's rule of thumb is 30–40 turns,
  or a session on a winder. A
  fully wound watch gives the reference figures; a run-down one reads low
  and is a different test.
- **Let it settle.** After winding or handling, give it a few minutes
  running before the first reading. After each position change, amplitude
  takes a while to settle, especially going from horizontal to vertical;
  `record` leaves the first 20 s of each take out of its readings for this
  (`settle_s`).
- Note the time of winding. The 24-hour test is the same positions a day
  later without winding again.

### Positions

| Name | Witschi | Orientation |
| --- | --- | --- |
| Dial up | CH | Lying flat, face up |
| Dial down | CB | Lying flat, face down |
| Crown down | 9H | Standing on edge, crown at the bottom (9 o'clock up) |
| Crown left | 6H | 6 o'clock up |
| Crown up | 3H | 3 o'clock up |
| Crown right | 12H | 12 o'clock up |

(For a watch with the crown at 3 o'clock; for a left-hand-crown or 4 o'clock
crown, name the position by the dial number that's up.) COSC tests five
positions: 3, 6 and 9 o'clock up, dial up and dial down
([COSC](https://www.cosc.swiss/en/certification/mechanical-movements)),
that is CU, CL, CD, DU and DD; the `session` report uses all six.

### How long to record

| Purpose | Length |
| --- | --- |
| Quick health check | 60 s dial up after settling |
| Positions | 60–120 s per position, after 30–60 s settling |
| Fourth-wheel (once a minute) faults | 30 min or more; an hour or two is better |
| Centre wheel (once an hour) | 6 hours or more |
| Barrel, isochronism | 24 hours or the whole power reserve |

### Recording

`timegrapher record FOLDER --position DU --seconds 120` records one
position into a session folder and checks it (see
[guided-test.md](guided-test.md) and
[cli-reference.md](cli-reference.md#record)). For a plain file, or in a
build without `record`, use the system's tools and analyse the file. 48 kHz, 16-bit, mono, WAV or FLAC.

```sh
# Linux (ALSA): card 2, 2 minutes
arecord -D plughw:2,0 -f S16_LE -r 48000 -c 1 -d 120 dialup.wav

# macOS or Linux with SoX installed: default input, 2 minutes
sox -d -r 48000 -c 1 -b 16 dialup.wav trim 0 120

# Windows or macOS with ffmpeg (list devices first)
ffmpeg -list_devices true -f dshow -i dummy                         # Windows
ffmpeg -f dshow -i audio="Microphone (USB PnP Sound Device)" -ac 1 -ar 48000 -t 120 dialup.wav
ffmpeg -f avfoundation -list_devices true -i ""                     # macOS
ffmpeg -f avfoundation -i ":1" -ac 1 -ar 48000 -t 120 dialup.wav
```

Audacity also works: set the project rate to 48000, mono, record, export
as WAV (16-bit PCM).

`timegrapher doctor --save` keeps the few seconds it checked; that's for
checking the signal, not for measuring.

**For a long run, keep a clock log** so the sound card's own clock error
can be removed (see [long-runs.md](long-runs.md)). On Linux:

```sh
arecord -D plughw:2,0 -f S16_LE -r 48000 -c 1 run.wav &
while sleep 60; do echo "$(date +%s%N),$(stat -c %s run.wav)"; done > run-clock.csv
```

(One line a minute of nanosecond time against bytes written; only the
slope matters, so the WAV header doesn't hurt. The system clock must be
NTP-synchronised. A WAV file is limited to 4 GB, about 12 hours at
48 kHz 16-bit mono; for longer runs record in segments or to
FLAC.)

