# The timegrapher in a chat app (MCP)

`timegrapher-mcp` lets an AI chat app that cannot run a command line, such
as Claude Desktop, use the timegrapher. The chat app can then read your
recordings, explain the numbers and guide you through testing a watch. It
speaks the [Model Context Protocol](https://modelcontextprotocol.io) over
stdio. Agents that do have a command line (Claude Code, Codex and the like)
should use the `timegrapher` program and the [watchmaker
skill](../../skills/watchmaker/SKILL.md) directly instead; see
[agent-interface.md](agent-interface.md).

Every tool runs the `timegrapher` program with `--json` and returns its
document unchanged, so the chat app sees exactly what the command line
prints; some tools put a few plain lines before it (see
[below](#charts)). The two programs must be installed side by side.

## Install

### Claude Desktop (Mac and Windows)

The macOS DMG and the Windows zip on each
[release](https://github.com/peterhudson/timegrapher/releases) each have the
extension in their **Claude Desktop** folder, as `Open Timegrapher.mcpb` (Apple
silicon and Intel on macOS). It holds both programs, so nothing else needs
installing. The Linux zip has no extension.

1. Open the download for your computer: `timegrapher-VERSION-macos.dmg` or
   `timegrapher-VERSION-windows-x64.zip` (extract the whole folder first).
   The extension is in **Open Timegrapher VERSION/Claude Desktop**.
2. Double-click `Open Timegrapher.mcpb` or drag it into Claude Desktop's window.
   Or open Claude Desktop's settings, choose **Extensions**, then **Advanced settings**,
   then **Install Extension...**, and pick the file.
3. Choose **Install**. The timegrapher's tools appear in the chat's tools
   menu.
4. Start a chat with the **Test My Watch** prompt from the same menu, or
   just ask, e.g. "Here is a recording of my watch, dial up:
   /Users/you/Recordings/watch_DU.flac. What do the figures say?"

Claude Desktop asks before running a tool. The extension is not signed, so
Claude Desktop says so when installing it; that is expected.

### From source

To build both programs yourself, use the supported Rust 1.90.0 or later
([package and platform requirements](../developer/building.md)):

```sh
git clone https://github.com/peterhudson/timegrapher
cd timegrapher
cargo build --release --locked -p timegrapher-cli -p timegrapher-mcp
```

Both programs are then in `target/release/`. Copy `timegrapher` and
`timegrapher-mcp` (on Windows `timegrapher.exe` and `timegrapher-mcp.exe`)
together into a folder of your choice. The server looks for `timegrapher`
beside itself first, then on your PATH. To point it elsewhere, set
`TIMEGRAPHER_CLI` to the program's full path.

To make a Claude Desktop extension from your own build, run
`crates/timegrapher-mcp/packaging/mcpb.sh target/release timegrapher.mcpb`.
Or add the server to Claude Desktop by hand:

1. Open Claude Desktop's settings, choose **Developer**, then **Edit Config**.
   This opens `claude_desktop_config.json`, which is
   `~/Library/Application Support/Claude/claude_desktop_config.json` on a Mac
   and `%APPDATA%\Claude\claude_desktop_config.json` on Windows.
2. Add the server under `mcpServers`, with the full path to where you put it:

   ```json
   {
     "mcpServers": {
       "timegrapher": {
         "command": "/Users/you/timegrapher/timegrapher-mcp"
       }
     }
   }
   ```

   On Windows, write the path with doubled backslashes, e.g.
   `"C:\\Users\\you\\timegrapher\\timegrapher-mcp.exe"`.
3. Quit Claude Desktop completely and open it again.

### Other chat apps and editors

Any app that runs local MCP servers over stdio works the same way: give it
the full path of `timegrapher-mcp` as the command, with no arguments. VS
Code, Goose and LM Studio are examples.

ChatGPT reaches only servers on the internet, or a local server through
OpenAI's Secure MCP Tunnel
([Connect from ChatGPT](https://developers.openai.com/apps-sdk/deploy/connect-chatgpt)).
That route has not been tried with this server yet.

## What the chat app can do

| Tool | Runs | What for |
|---|---|---|
| `analyze_recording` | `analyze` | Rate, amplitude and beat error of one recording in one position, and whether a regular beat was found |
| `run_session` | `session` | A multi-position test (DU, DD, CU, CD, CL, CR) with Witschi's characteristic values, and a Power Reserve take's run in `power_reserve`; writes `report.html` |
| `check_steadiness` | `series` | How the rate, amplitude and beat error move over a long recording, with the statistics; with `maps`, the time-frequency maps too |
| `long_run` | `long` | Rate and amplitude over hours and the periodic changes that point at a wheel of the train; writes `report.html` |
| `tick_tock_profile` | `profile` | The Tick and Tock sounds with the marks the engine measured |
| `beat_shape` | `shape` | Unlock, impulse and drop of each side's beat |
| `record_position` | `record` | Records the watch in one position into a test folder, or a new one among a library watch's takes, and checks the take; **uses the microphone** |
| `check_microphone` | `doctor` | Listens a few seconds and states the level, clipping, automatic gain and noise, with the sound card's controls; **uses the microphone**, changes nothing |
| `check_recording` | `doctor --file` | A recording's level, clipping, automatic gain and noise |
| `list_calibres` | `calibres` | A calibre's beat rate, lift angle and train, or with `search` the calibres that answer some words |
| `work_out_train` | `train` | Each wheel's turn worked out from tooth and leaf counts, a calibre's or typed: the beat rate where only a period is known, and each mesh's period; saves nothing |
| `list_watches` | `watches list` | The watches in the app's library: name, calibre, beat rate, lift angle, how many takes and the newest's start, and the Quick Listen takes in Unsorted; every watch (`all` is still accepted and changes nothing) |
| `show_watch` | `watches show` | One watch (any case, spaces at either end ignored), or `Unsorted`: its details and fields, and each take, newest first, with its folder `path` for `run_session`, `long_run` or `check_steadiness`, whether it kept its sound, and the readings the app showed at its end |
| `list_sound_inputs` | `devices` | The computer's sound inputs |
| `make_report_bundle` | `report` | A zip for a GitHub issue, saved in your home folder unless told otherwise |
| `read_guide` | (none) | The watchmaker skill and its pages, for the chat app to read before guiding you, and the [user guide](../user-guide/README.md), read or searched, for what the app shows and does |

`analyze_recording`, `tick_tock_profile`, `beat_shape`, `long_run` and
`check_steadiness` accept the custom calibre names/aliases and wheel
overrides returned by `list_calibres`. `analyze_recording`,
`tick_tock_profile` and `beat_shape` use the catalogue's beat rate and lift
angle unless they are given. For a take, or one of its sound files, a lift
angle the take was given comes before the calibre's (the one given, or the
take's own), and one the take only assumed comes after it. `long_run` and
`check_steadiness` use the catalogue's train to name periodic changes and
its lift angle unless one is given; their beat rate comes only from `bph` or
the sound. Where the catalogue has no lift angle for a calibre, 52° is used.
`record_position` and `run_session` also resolve the same custom catalogue.
Existing session numeric settings and lift context retain precedence; an
unknown manifest label stays descriptive, while an explicit unknown calibre
is an error. That error suggests `timegrapher calibres --search` with the
name, which is `list_calibres` with `search`; `run_session`'s also lists the
known names. A name given that several calibres share is an error too, and
lists them. `list_calibres` with no name or search lists the common
calibres and the user's own.

`list_watches` and `show_watch` only read the library (`Timegrapher Data` in
the home folder unless `library` names another, as it must for one moved
elsewhere in the app's Settings, #3907), so they work while the app has it
open. A take's
`reading` is its own reading, its last position as `run_session` reads it,
worked out once (about a minute for a 9 h take) and kept in the user's
settings folder (null for a take a stand turned through positions, where
`run_session` gives each one's reading); `at_end` is what the app showed when the take was saved,
to be retired; a take with `audio` false kept only its analysis, which
its reading is read from. A take's `wind_h` is its hours from full wind
to its start, null where the wind was not given, which is never taken as
full wind (#1665); its `temperature` is the one it was made at, `source`
`logged` where a sensor measured it as the take was recorded, `typed` where a person typed it in, or null (#739); its `notes` is the person's own note on it, or null
(#2222); the watch's `full_wind` is when it was last fully wound, UTC,
or null.

For a multi-position test, the chat app records each position into one
folder with `record_position` and then reads the folder with `run_session`.
Without a `folder`, `watch` names a watch in the app's library (as
`show_watch` finds it): the first take makes a new test folder among that
watch's takes, the watch's calibre, beat rate and lift angle fill in those
not given (the calibre's own as they are now where it has them), and the lead names the folder, which the next positions take as
`folder`. Recording into the library, or into a folder that is one of its
takes, is refused while the app has the library open.
Before each take it tells you how to place the watch and waits for you; your
chat app also asks you to allow each tool call. Every take is added to the
test, unless the session file changed while it recorded and now gives another
calibre, escapement, beat rate or lift; then the take is kept on its own and the tool fails, naming
the take's folder. The check says when no regular beat was found or beats were clipped.

`check_steadiness` preserves the CLI series document's top-level `clock`
context in its structured result: `ppm` (positive when the sound card runs fast), `rate_error_s_per_day`, `from`,
and `tracks_drift`, or `null` when no correction was applied. Its text lead
states that same basis. This tool uses the recording's automatic stored/USB
resolution and exposes no explicit clock-log or card-correction input.
Older CLI documents without this field keep their existing lead.

`check_steadiness`'s structured result is a compact form of the CLI's
`series` document: the arrays only the charts draw go to the view, and the
walk becomes its outline. It keeps the CLI's `schema` and names itself in
`projection`: `schema` (`timegrapher.mcp.series_compact/1`), `of` (the CLI
document's schema) and the paths it `removed`, `replaced` and `added`
(`[]` stands for every item of an array). For the full document, run the
CLI's `series --views --json`.

Three more tools give a compact form, named the same way in `projection`,
so one call does not put hundreds of kB in front of the model (#2097):

- `beat_shape` (`timegrapher.mcp.shape_compact/1`) leaves out `windows`,
  every 2 s window's figures (about 470 kB on a 10 min recording); each
  side's `whole`, `spread` and window counts stay. `windows: true` gives the
  CLI's document unchanged.
- `tick_tock_profile` (`timegrapher.mcp.profile_compact/1`) moves each
  side's `median`, `p10` and `p90` curves to the view, in the result's
  `_meta`; each side's marks and beats stay. `curves: true` gives the
  CLI's document unchanged.
- `list_calibres`, for a list (the common calibres, or more than one
  match of a `search`), gives each calibre's `calibre`, `maker`, `family`,
  `bph`, `lift_angle_deg`, `escape_teeth`, `confidence` and `common` (its
  `projection` lists them as `kept`), at most 100 calibres in the CLI's
  order, with `calibres_listed`, how many the CLI listed. One calibre, by
  `name` or as a search's only match, is the CLI's entry unchanged, train,
  sources and notes included.

The CLI's own documents are unchanged: `timegrapher shape`, `profile` and
`calibres --json` give them whole.

`analyze_recording`'s lead and view give the rate the CLI chose: the rate
in its `clock` block where it applied a correction (stored, given, or the
recording's USB lines, in that order), else the rate on the sound card's
clock. They do not choose `rate_corrected_s_per_day` themselves. The lead's
beat error is core's: the unlock's where it was found, else the drop's, as
a size. The Beat Error chart over time draws the same choice reading by
reading (`session::chosen_beat_error`): the unlock's line wherever core read
it, and the drop's only where it fell back, as the app's strip does.

### Repeated and overlapping calls

Each tool tells the chat app whether it changes anything (`readOnlyHint`)
and whether calling it again with the same arguments is harmless
(`idempotentHint`). Two tools are not harmless to repeat, because each call
makes something new:

- `record_position` adds a take to the folder and to its `session.toml`.
- `make_report_bundle` writes a new, time-stamped zip.

All the others are. `run_session` and `long_run` write `report.html`, but
the same call writes the same file again.

A chat app that retries a recording, for example after a lost answer, can
pass the same `take_id` with the same folder and position. The take
already made then comes back, marked as such, instead of a second
recording. The server remembers takes only while it runs.

For `record_position`, retry identity uses the resolved physical destination,
`take_id` and the position as core reads it (DU and CH are one
position); with no folder, the library as given (resolved the
same way) and the watch's name in any case, without spaces at either end,
stand in for the destination. Existing directory aliases (including symbolic links,
`~`, `.` and `..`) share an identity; missing destination components are retained
under the resolved existing ancestor, so creating the folder does not invalidate
a retry. Symbolic links are resolved before applying `..`. Relative paths remain
invalid. An inaccessible, non-directory or unresolvable destination returns a
clear tool error before starting the CLI; it does not silently disable retry.

The same resolved native path is passed to the recording child, so MCP recording
results name resolved physical paths. Ordinary CLI/save path spelling is
unchanged. Native paths retain OS encoding internally; JSON request strings must
be valid UTF-8. This is path identity at resolution time, not an atomic directory
handle or a filesystem security guarantee: external directory/link replacement
can change the filesystem while a call runs. Retry memory lasts only for the
server process, and different positions or take IDs remain separate takes.

Acquisition lengths (`seconds` on `record_position` and `check_microphone`)
must be finite, positive and representable. Invalid lengths fail before a CLI
child starts. The CLI applies the same checks to `record --seconds`,
`doctor --seconds` and `clock measure --minutes`, before device lookup.
After selecting the input format, it also checks the sample count against the
actual sample rate before opening the stream. A length that rounds to zero
samples is rejected. Buffered microphone checks additionally validate their
buffer capacity and two-second delivery deadline, and report allocation
failure as an error. Defaults remain 120 seconds for recording, 10 seconds for
a microphone check and 20 minutes for clock measurement. These acquisition
rules do not change analysis offsets or spans.

CLI children have wall-clock execution deadlines. Offline tools allow six hours
by default, independently of the recording's duration. Acquisition allows the
requested length (120 seconds for `record_position`, 10 for `check_microphone`
when omitted; twice it for `check_microphone`, which listens again where sound
is lost) plus 120 seconds for setup and processing. When the microphone of
`record_position` falls silent or is unplugged, it is opened again and the take
goes on, but only within that time: with no sound by then, the call ends with
the error "execution deadline exceeded" and the last line the command said,
such as that no sound is arriving (#4541, #4788). When the input fails in
another way after some sound, the call succeeds with the shorter take, and says
that the input failed and why (`check.input_failed`, #4755). The optional
Tick/Tock profile allows 60 seconds, capped by the original call's remaining
budget. Configure these limits in the MCP server's environment before starting
it:

| Variable | Default seconds | Applies to |
| --- | ---: | --- |
| `TIMEGRAPHER_MCP_PROCESSING_TIMEOUT_SECONDS` | 21600 | Offline tool execution |
| `TIMEGRAPHER_MCP_ACQUISITION_GRACE_SECONDS` | 120 | Additional acquisition setup/processing time |
| `TIMEGRAPHER_MCP_PROFILE_TIMEOUT_SECONDS` | 60 | Auxiliary Tick/Tock profile ceiling |

Values must be finite, positive and representable; invalid configuration prevents
server startup with a named error. Increase the processing budget for slower
machines or longer analyses. These are execution safeguards, not limits on audio
length or measurement settings. A deadline stops and reaps the direct CLI child
before returning an error. Cancellation or stdio disconnect stops either child;
request progress and temporary live files are cleaned up. A five-second cleanup
ceiling reports a fatal error if the operating system cannot reap the child.
This does not supervise arbitrary descendant processes launched by a substituted
CLI.

An auxiliary profile timeout, unsuccessful exit or malformed JSON output preserves the
completed primary analysis and adds a factual warning, with no profile attached.
Cancellation/disconnect or failed child cleanup stops the entire call. Failed or
cancelled recording calls are not saved in the server's successful-retry cache;
a partially written recording on disk is not rolled back by this process guard.

The embedded chart view sends the MCP Apps `ui/initialize` request with
`appInfo`, and announces readiness and its size only after a successful host
response. Rejection or a transport-send failure during initialization shows a connection-unavailable
message instead of announcing readiness. A host that never responds leaves the
view waiting; this handshake has no additional timeout or retry policy. Text and
structured tool results remain available without the embedded view. Executable
bridge tests cover these messages with a simulated host; actual chart mounting
and live updates still depend on the host's MCP Apps support.

Only one tool uses the microphone at a time. While `record_position` or
`check_microphone` runs, another call to either one gets an error saying
so, and records nothing.

Recordings made elsewhere work too. They are given by their full path on
your computer (`~` for your home folder works). For a multi-position test,
put the position in each file name (`watch_DU.flac`, `watch_DD.flac`, ...)
or keep them in a folder with a `session.toml` ([sessions.md](sessions.md)).

## Charts

In chat apps that support [MCP Apps](https://apps.extensions.modelcontextprotocol.io/api/)
(Claude on the web and desktop, ChatGPT, VS Code, Goose and others), five
tools show their results as charts right in the conversation, drawn the way
the timegrapher app draws them:

- `analyze_recording`: the rate, amplitude and beat error, those three over
  time, and the Tick and Tock profiles over the stretch `session` measures the
  beat shape on: the first minute after the watch has settled. For a file
  its take's `session.toml` lists, that is where `session` measured the
  first entry naming the file, its settling and masks included. The lead
  gives what `session` reads of the file, entry by entry, before the whole
  file read alone; the view's figures are the take's, a row of them for
  each entry, and what limits them is said of the take's readings. The
  rate, amplitude and beat error over time stay the whole file's, each
  point the reading over the seconds before it as the app's charts over
  time read it, averaged over `average_s` (the app's Average Over: 2, 4,
  8, 10, 12, 20, 30 or 60 s; 10 if left out), which each chart states.
  Under 10 s the amplitude and the unlock beat error are read over the
  last 10 s, and their charts say so; the rate and the drop beat error
  keep the average chosen. A point whose amplitude or unlock was found in
  fewer than 60% of its 2 s windows reads that figure over the last minute,
  and gives none from fewer than 3 windows (#3977). As in the app, no reading reaches across the
  take's breaks, moves, settling ends or masks, and the rates are on the
  take's clock where it corrects them, which the rate chart states.
- `run_session`: the characteristic values (with the largest beat error
  and its position, `beat_error_max`, where core gives one), then a Positions Test pane
  for each state of wind, headed in core's words ("Full wind", "24 h
  after winding", "Wind not given"), laid out as the app's test panes
  (#1729): the table on the left (each position's rate, amplitude and
  beat error, then the Average, Vertical and Horizontal rows) and the
  charts on the right, or under the table where they would be narrower
  than 320 px; only the table scrolls. Each chart is core's position line
  for one measure (`report.position_lines`): the value along the axis, a
  lane per position, Horizontal then Vertical, the three averages as grey
  dashed lines named in one row above the plot, with leaders, and on a
  later state each position's full-wind figure as a hollow dot with an
  arrow to this test's, keyed "This test" and "Full wind test", where the
  two compare as the table's change goes by (#4890). No
  position is joined to another. The Rate, Amplitude and Beat Error
  buttons show or hide each chart, all on at first. One hover: a lane in
  any chart or a row of the table rings that position in every chart,
  outlines its row and gives its figures in each chart's title. A
  session with a Power Reserve run adds a Power Reserve pane in the same
  layout: the table of each hour's rate, amplitude, beat error, temperature
  (where a USB sensor logged it, #739) and Read %
  (each whole round's, where a stand's round takes an hour or more, #4637),
  and a chart per measure of the levels as steps, one line broken
  only where a row has no figure (a mean's row says why in its hover); a figure read from too few of its
  windows is grey. Hours far off the rest are left off a chart's scale,
  marked at its edge and counted in its title row, as with the app's Hide
  Outliers on; the table gives their figures. The server gives that pane its figures and words in
  `_meta["timegrapher/reserve"]`. Each state of wind with a Dynamic
  Poise fit adds a Dynamic Poise pane: the upright positions' rates and
  the Mean in the table, and core's picture (`poise[].picture`) beside
  it, along a line or round a watch face as the Plot and Dial buttons
  choose, with core's words on the fit and the heavy spot. It sets no limits: the server does not
  judge the readings against a tolerance, so `run_session` takes no
  tolerance class.
- `tick_tock_profile`: the Tick and Tock profiles with the unlock and drop.
- `record_position`: a **Live** view while it records, like the app's
  live screen. It shows the rate, amplitude, beat error and beats heard,
  the paper strip of the last 30 seconds (Tick blue, Tock orange), and the
  three readings over time, about once a second. Once the take has been
  checked, the same view shows what the check found. The view gets the
  readings with `recording_status`, a tool for the view alone that the
  model never sees. It reads a file the recording keeps and never opens
  the microphone. Chat apps without views, and any that ask for progress,
  get the latest reading in the progress messages instead, for example
  "Recording CD: 72 of 120 s · +4.1 s/d · 268° · 0.3 ms".
- `check_steadiness`: the app's Steadiness pane (each plot titled with its
  series and that series' `summary`, the headline in a few words; the Info
  switch shows the view's description and each series' full headline, as
  `series` words it, and its statistics; the Readings view's key says what
  a dot is and how many are drawn, and on a long series, where core gives
  the readings in chunks, each dot is a chunk's mean over a filled band
  from its lowest reading to its highest, as the app draws it, and the key
  still counts the readings, over its Readings, Periods,
  Cycle, Autocorrelation, Allan Deviation, CUSUM or FFT view, picked with
  the buttons above it; each view keeps its own switches, so turning one
  on in one view leaves the others as they were; Periods has a Log Scale switch, and the FFT draws
  the rate as the swing it makes in the rate readings, peak to peak in
  s/d, or with Timing as the beat timing in ms), the readings on
  probability paper as the app's Distribution panes draw them (one steady
  state falls on the dashed straight line, two states bend it). The chart
  data rides beside the result, so the model reads the headlines and not the
  thousands of numbers behind the plots. With `maps`, the STFT Map and
  Wavelet Map views draw each series' size at each period and time, as the
  app's panes do: viridis from the core's table, on the colour scale the
  document gives each map (Log Scale switches it to the log one), empty
  where nothing was read, with the named wheels' turns (or 1 min and 1 h) dotted across them;
  pointing at a map reads a cell under it. The model reads each map's
  outline in `time_frequency_maps` (its periods, times, cells read and
  scale) rather than its cells, and the coherences without their
  `coherence` and `phase_deg` grids, which no view draws; the CLI's
  `series --maps --json` gives both whole. After Steadiness, the
  Isochronism card draws the rate against the amplitude as the take runs
  (#741), as the app's pane draws it (look C): core's walk merged to at
  most 250 points, each dot coloured by its time since the take's start
  and saying its time, amplitude and rate on hover, joined in time order
  by a trail shading from one dot's colour to the next, with a ring at
  the start, a large dot at the end and a ring every 12 h, each named,
  under the curve's headline a fact a line. The walk, its key and the
  Cycle view's dots are coloured on core's time colour map, viridis
  lifted into each theme so both ends stand off the plot. The model reads the
  walk's outline in `walk` (how many points, at what width, the first and
  last); `series --json` gives every 5 min point.

The charts use the app's colours for each reading (rate red, amplitude
purple, beat error yellow, Tick blue, Tock orange) and its scales, which
the core works out for both: a chart over time holds every point of its
lines, padded a little, and the steadiness views leave out the 1% at each
end and lone wild values, so one knock doesn't flatten them. The tiles and the chart of a
recording as it runs show the beat error as a size, without a sign, because
which beat counts as the Tick can change between runs of the same recording;
a saved recording's beat error over time keeps its sign, because it compares
readings within one run.
A period axis is marked, as in the app, at times a watchmaker reads (5 s,
1 min, 1 h, 24 h), as many as have room, from the same list in the core.
The Periods and FFT views and the maps mark the named wheels' turns
with a grey dotted line, from the core's palette, as the app does, and
the Periods and FFT views mark half a turn fainter (a wheel off centre
shows twice a turn). With no calibre, no wheel is named, and they mark
1 min and 1 h instead, the document's `reference_lines`, with a solid
grey line on Periods and FFT: periods alone, named after no wheel. The lines are named by the
app's rules for named lines: above the Periods and FFT plots in a lane of
two rows, a wheel's name placed first, a name that would touch another a
row out and slid along with a leader where that row is taken, or inside
along the plot's top when it is short; beside a map, at its right, a word to
a line. The app's tests and the view's run the
same cases for these rules. A marked point (the period found, the lag
the readings repeat at, the tallest peak) keeps its dot on the trace, and
its note sits in the nearest clear space the trace doesn't cross, above
right first, on a plate with a thin leader to the dot, as in the app;
Periods and FFT keep a row clear above the trace's highest point for it.
On a short plot, or with nowhere clear, the note is the dot's hover. A Wheel Periods switch beside each of those views' own switch
turns the marks off and on, as in the app. The calibre's meshes
(`input.settings.named_meshes`) are marked with them, faint and loosely
dashed, as in the app.
Nothing but the lines' names is drawn outside a chart's plot. Hover over a chart over time to read its
values. The charts follow the chat app's light or dark look. They are one page served by this program, so they load
nothing from the internet. Chat apps without MCP Apps show the same results
as text.

The server also gives the chat app the watchmaker skill and the reference
pages behind it, and instructions to read the skill before guiding anyone.
The model reads them with the `read_guide` tool, because many chat apps
leave resources for you to attach yourself. The same pages are also
resources (`timegrapher://skill/...` and `timegrapher://docs/...`).

`read_guide` also holds the user guide of the version installed, and needs
no internet. `search` takes the words on the person's screen and gives up
to eight sections, best first, each with its page, its headings and its
closest passage. `page` takes that page
(`07-profile-and-scope#the-scope`), a chapter's number (`7`, `m8`), or
`user-guide` for the contents. A link in the guide to another chapter is
a page it takes too. `timegrapher guide` gives the same from the command line.

Some results begin with a few plain lines for the model, before the
document, about what the numbers alone do not say:

- `analyze_recording`: the rate, amplitude and beat error, each with its
  standard error (±) where the result gives one, then one plain fact for
  each of the result's `caveats` (for example the lift angle assumed, how
  many seconds of beats were heard, the share of beats clipped, or that
  the sound card's clock was not checked). These lines give facts, not
  grades or verdicts.
- `run_session`: each position's readings with their standard errors, the
  characteristic values each named by what it compares (so the largest
  amplitude difference between any two positions, `d_amplitude`, is not
  mistaken for vertical minus horizontal, `dvh_amplitude`), and what limits
  the readings. A sentence names the positions it is about, unless it is
  about every one. A Power Reserve take's folder leads with its run: how
  long the watch ran, in which position, how the run ended (the watch
  stopping, stopped by hand, the recording running out, the 80 h limit, a stop the saved sound
  doesn't show, the recording failing, the sound input failing, or the
  stand unable to turn the watch back after Set Up; after
  any of the last four the run is "at least" as long as heard), how many
  times the beats stopped for 30 s or more and came back, and how many
  hours `hours` measures.
- `record_position`: what was recorded, what the take's check measured,
  the lift angle and whether it was given, the calibre's or the default,
  how many of the expected beats were found and clipped (or that no
  regular beat was found, with the timing scatter), and the test the take
  was added to: every take is added, unless the session file changed while it
  recorded and now gives another calibre, escapement, beat rate or lift (then the take is kept on its
  own and the tool fails, naming the take's folder).
- `check_steadiness`: each series' headline with its number of readings,
  median, SD and reading-to-reading scatter, then the titles of the
  findings, then what limits the readings, one fact for each of the take's
  `caveats`; the Long Recording view lists the same under its Steadiness
  card.
- `long_run`: what limits the readings, one fact for each of the take's
  `caveats`, and nothing when it has none; its figures are the JSON's.
- `check_microphone`: its rate and beat error come from a few seconds of
  sound, so they are not the watch's readings.

The charts list the same facts under **What Limits These Readings**.

The **Test My Watch** prompt is the skill's own
(`prompt-test-my-watch.md`): the step-by-step test an experienced
watchmaker would run, from the calibre and the microphone through the six
positions to a plain answer, with the watch you name added at the end.

## Using the watchmaker skill at the bench

At the bench, the agent uses the case-closed reasoning loop in [bench-hypothesis-testing.md](../../skills/watchmaker/references/bench-hypothesis-testing.md): it checks the measured figures, `±` uncertainties, and caveats (`no_watch`, `beats_missing`, `clipped`, `clock_unknown`, `clock_sources_disagree`), ranks candidate causes from set-up and settling down to the oscillator, and proposes the cheapest case-closed change—or the app's built-in **Positions Test**, **Dynamic Poise Test**, or **Complication Test**—to tell them apart. When an internal fault is confirmed, it maps what was measured to the inspection points in [diagnosis.md](../../skills/watchmaker/references/diagnosis.md#once-the-case-is-open-what-to-inspect).

Example prompts you can use directly:

- *"Analyse my last [Watch Name] recording."*
- *"My watch loses time when the chrono is on—what are the hypotheses and how do we test it?"*
- *"I just ran a 3-position test on my [Watch Name]. What looks off?"*
- *"What should a watchmaker inspect once the case is open?"*
- *"Walk me through a full 6-position test on a new watch."*
- *"Check my microphone levels with doctor."*
- *"What do you make of this QC video?"* (with an image or video of another timegrapher screen)

## What it never does

- It never uploads anything. A report bundle is a file on your computer
  that you attach to an issue yourself, and only you can say that you
  listened to the excerpt or offer it to the public test corpus.
- It never changes your computer's sound settings: `check_microphone` states
  the level, clipping, automatic gain and noise it measured, and any change is
  yours to make.
- It uses the microphone only for `record_position` and `check_microphone`,
  and only for the seconds asked.

## When it does not work

- **"could not run timegrapher"**: `timegrapher` is not beside
  `timegrapher-mcp` or on your PATH. Put the two together, or set
  `TIMEGRAPHER_CLI`.
- **"is not a full path"**: the chat app passed a bare file name. Give it
  the whole path.
- **No tools in the chat app**: check the path in the config file, and that
  you quit and reopened the app. Running `timegrapher-mcp --version` in a
  terminal shows whether the program starts at all; `timegrapher-mcp --help`
  lists the settings it reads.

FFT charts show available/total input-grid sample counts and qualify missing-data
peak heights. The structured result retains compact `spectrum_support` when large
spectrum arrays move to chart metadata; its text lead carries the same qualification.
These counts describe the FFT grid, not acoustic coverage or percentage of beats
heard. Legacy spectra without counts state that support was not recorded.

Explicit measurement `bph` must be a whole number from 12000 to 72000 (core
`input_domain::BPH_RANGE`; the inputSchema gives it as an integer with that
`minimum` and `maximum`, and a decimal is refused, never rounded), so an
off-standard rate such as 17570 can be given; measurement lift must be from
10 to 90 degrees (core `input_domain::LIFT_RANGE_DEG`). Each is one range
every surface uses. Invalid values are rejected before a CLI child is started.
Apart from those two ranges, this adds no empirical operating ranges or new
defaults. The documents a tool returns give `bph_set_from` beside `bph_set`
(see [agent-interface.md](agent-interface.md)). `make_report_bundle` uses these domains too, because its settings are forwarded
to analysis subprocesses. These checks do not validate settings loaded
inside the CLI from manifests, catalogues or clock stores; see the explicit scalar
input inventory in [agent-interface.md](agent-interface.md#explicit-scalar-input-domains).
