# Guide figures

The screenshots in the user guide (`docs/user-guide/images/`) are made by
`make.py` from the figure descriptions in `figures/`, so they can be made
again whenever the app changes.

    cargo build --release -p timegrapher-app
    python3 guide-figures/make.py              # every figure
    python3 guide-figures/make.py paper-strip  # one figure

Each figure is a TOML file:

- `output`: the image's name in `docs/user-guide/images/`.
- `layout`: the panes and where they sit, as `["row" | "column", [share, child], ...]`,
  `["tabs", "Pane", ...]` or `"Pane"`. Panes left out are hidden.
- `[data]`: the recording. `corpus` and `file` name a take in
  [timegrapher-corpus](https://github.com/peterhudson/timegrapher-corpus);
  `start` and `seconds` cut a clip of it, kept in `data/<figure>/` so the
  figure builds without a download; a clip over 5 MB stays in `.cache/` and
  is cut again from a downloaded take. `[data.session]` sets the watch,
  calibre, beat rate, lift angle and position when the take has no
  session file. With no `seconds` the whole take is
  fetched and linked in, its `clock.csv` too; `files` then keeps only
  those of its files, such as a long take's first hours. The beats the
  app finds are kept in `.cache/app-cache` between figures, so a long
  take is read once for every figure that opens it. On a long take,
  start `actions` with a `sleep` long enough for the analysis to finish:
  the screen can look settled while it runs. `mode = "replay"` replays it instead of analysing it;
  `mode = "microphone"` plays it into a virtual microphone (a PulseAudio
  server of the figure's own) for the app to listen to, looping, with
  `[data.stand]` naming a file for each position (the clip is Dial Up),
  or a clip of another take as `DD = { corpus = ..., file = ..., start = ..., seconds = ... }`.
  `[data.second]` (`corpus`, `file`, `start`, `seconds`) adds a second
  virtual microphone with that clip playing on it, looping: the two
  inputs are the ALSA devices `alsa:stand1` and `alsa:stand2` ("Stand Mic
  1" and "Stand Mic 2"), for `[settings]` to give two stations
  (`stations = [{ name = "Station 1", mic = "alsa:stand1", mic_set_up = true }, ...]`).
  With no `[data]` the app opens on its welcome screen.
- `[[watch]]`: a Watches folder for the app to open on, each watch with
  `name`, `calibre`, `bph`, `lift`, `notes` and `[[watch.fields]]`
  (`label`, `kind`, `value`); the name `Unsorted` is the Unsorted takes.
  Each `[[watch.take]]` is a whole corpus take (`corpus`), its sound
  linked from `.cache/audio`, in a take folder named `folder`
  ("2026-10-08 11.31 Dial Up", its start read as UTC), at `position`.
  A take with `path` in place of `corpus` is one that is not in the
  corpus, copied in as it was saved; `source` says where to get it.
  The sound is hard-linked, so a step that rewrote a sound file in place
  would change the cached corpus file too; replace a file, never edit it.
- `[[clock]]`: kept clocks, written to the app's `clocks.json` as
  Settings' Quartz Correction lists them: `device`, `ppm`, `ppm_sd`,
  `span_s`, `measured_utc` and `source`, as `timegrapher clock list`
  shows each.
- `[config]`: files written to the app's settings folder before it
  starts, each key a file name and its value the file's JSON, such as
  `plans.json` for the Test Plan pane's plans.
- `[env]`: more variables for the app's environment, such as
  `OTG_SIM_STAND = "1"` for one simulated motorised stand, and with it
  `OTG_SIM_STAND_PACED = "1"` for one that takes as long over a turn as a
  real stand does.
- `crop`: `[x, y, w, h]` in the screen's pixels, to keep only that part
  of the screen, such as one drawing, in place of the whole window.
- `[window]`: `size` in points, on a 1920x1080 screen.
- `[settings]`: the app's settings, over the base ones: light, the strip
  across, the microphone already set up, no listening at launch, Keep
  Awake and the update check off.
- `marks`: numbered marks drawn on the finished picture, each
  `[number, x, y]` in its pixels, for the text under it to cite.
  `[number, x, y, tx, ty]` adds a thin line from the mark to `(tx, ty)`,
  for a control too crowded to put the mark beside.
- `actions`: steps before the picture: `["click", x, y]` (in the window,
  below its title bar), `["drag", x1, y1, x2, y2]`, `["hover", x, y]` (the
  pointer left there, to show a hover), `["scroll", x, y, n]` (n wheel
  steps down at that point, up when negative), `["key", "ctrl+o"]`, `["type", "text"]`,
  `["sleep", s]`, and with a microphone `["stand", "DD"]` to turn the
  watch or `["stand", "off"]` to take it off. A figure whose actions use
  the stand starts with the stand empty.
- `[wait]`: `at_least` and `at_most` seconds for the screen to settle, or
  `exact` seconds for a live screen, which never settles.

The script starts Xvfb with a white background and openbox with a light
title bar (`openbox-themerc`, `openbox-rc.xml`), opens the app on the
recording with the settings in a fresh home folder, waits until the screen
stops changing, and saves the window with a soft shadow.

`--clips` cuts the clips again from the corpus; `--keep` leaves the raw
screen and the app's log in `.cache/`; `--marks` draws a figure's marks
again on its last shot, without running the app.

Needs Linux, a built `timegrapher-app` (or `APP_BIN`), Xvfb, openbox,
xdotool, ImageMagick and pngquant; ffmpeg for `--clips`; PulseAudio
(`pulseaudio`, `paplay`) for a microphone figure, and ALSA's PulseAudio
plugin (`libasound2-plugins`) for `[data.second]`. One run at a time:
the screen is display :42.
