//! The longer explanations behind the "?" buttons, one per part of the
//! window, so they read alike and live in one place.

use std::sync::LazyLock;
use timegrapher_core::distribution::{self, STRETCH_S};
use timegrapher_core::figure_text::duration_text;
use timegrapher_core::live::MIN_SNR;
use timegrapher_core::measure::{RATE_SE_MIN_S, RATE_WINDOW_S, SHORT_SPAN_S};
use timegrapher_core::position_cursor;
use timegrapher_core::steadiness::{ISO_BIN_DEG, ISO_MIN_BINS, ISO_MIN_READINGS};
use timegrapher_core::take::{DEFAULT_LIFT_DEG, SETTLE_S};

use crate::steady;
use timegrapher_core::position_names::PositionNames as Names;

/// Lines that state a number core or the app sets, worded once with it,
/// for the "?" that takes plain text.
fn worded(lines: Vec<String>) -> Vec<&'static str> {
    lines.into_iter().map(|p| &*p.leak()).collect()
}

/// A share as the percent the help states it in.
fn percent(share: f64) -> f64 {
    share * 100.0
}

/// How one line of a "?" text is drawn (#1520). The first line is the
/// answer, which hovering shows alone; after it, the line's start sets its
/// kind: `## ` a group's heading, `- ` a bullet, `1. ` a step, anything
/// else a short paragraph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line<'a> {
    Answer(&'a str),
    Heading(&'a str),
    Bullet(&'a str),
    /// The step's number with its point ("1."), then its words.
    Step(&'a str, &'a str),
    Paragraph(&'a str),
}

/// The kind of the `i`th line of a "?" text, and its words.
pub fn line(i: usize, text: &str) -> Line<'_> {
    if i == 0 {
        return Line::Answer(text);
    }
    if let Some(t) = text.strip_prefix("## ") {
        return Line::Heading(t);
    }
    if let Some(t) = text.strip_prefix("- ") {
        return Line::Bullet(t);
    }
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 && text[digits..].starts_with(". ") {
        return Line::Step(&text[..=digits], &text[digits + 2..]);
    }
    Line::Paragraph(text)
}

pub const STATIONS: &[&str] = &[
    "A card for each station: its name, microphone, level, stand, Reduce USB Whine and clock, \
     whichever tab is on show.",
    "## Stations",
    "- A station is one microphone and the watch on it.",
    "- Add Station adds another, with a microphone no station has yet. Each microphone \
     serves one station: another station's is greyed out in the menu.",
    "- A station's name is yours to change. Empty, it is called by its number.",
    "- Its colour is yours to pick, beside its name: put tape of that colour on its stand. \
     Its icon is a mic stand with servos once a servo stand is paired, else a mic stand.",
    "- Remove Station forgets its name and microphone choice. Nothing recorded is touched.",
    "- Each station listens in its own tab. + in the row of tabs opens a station's tab.",
    "## Finding Microphones",
    "- The app looks for microphones only when a microphone menu opens, Rescan in it is \
     picked or listening starts.",
    "- At launch it looks only when Listen When the App Opens is on (Settings > General).",
    "## Level",
    "- Each card's meter is its own microphone's, with plain marks at -10 and -6 dBFS for \
     reference. At 0 dBFS the sound clips, and the words under it say so.",
    "- The latest peak, in dBFS (decibels below the most the input can carry), is the \
     loudest sample in the last half second.",
    "- Input Level is the microphone's gain. It is the input volume the sound \
     server keeps, which it puts back on the microphone by itself; for some direct \
     devices, the card's own capture level.",
    "## Clock",
    "- A sound card's quartz clock runs a little fast or slow, so every rate read on it is \
     off by the same amount.",
    "- While a station listens, its microphone's clock is timed against the computer's. \
     After 20 minutes (70 on Windows), Keep stores that error, and rates read on it are \
     corrected as True Clock.",
    "- It is only right if the computer's clock is kept by internet time.",
    "- Forget asks first, then removes it, here, on the command line and in the MCP server.",
    "- Clocks kept for microphones no station has are listed under the cards.",
];

pub static RATE: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    worded(vec![
        "How many seconds a day the watch would gain (+) or lose (−) if it kept running \
     exactly as it did over the beats the reading was fitted to."
            .into(),
        "## What It Shows".into(),
        "- It comes from a straight line fitted to the time of every beat. A watch on time \
     beats exactly as often as its beat rate says, a gaining one a little more often."
            .into(),
        "- The fit takes the tick and the tock together, so beat error doesn't move it.".into(),
        "- Under it: how many beats the reading used over how many seconds, and the jitter."
            .into(),
        "- The jitter is how far single beats land from a straight line within 10 s windows, \
     as a robust standard deviation in microseconds (millionths of a second)."
            .into(),
        "- The jitter is the spread of the dots across the paper strip; smaller means less \
     scatter. tg doesn't show it."
            .into(),
        "- Background noise, a muffled sound and the stand add to it as well as the watch, \
     so figures from different stands and microphones differ."
            .into(),
        "## The ± Figure".into(),
        "- The ± is roughly how far the rate could be off from the scatter of the beats \
     alone. It shrinks with a longer averaging time."
            .into(),
        format!(
            "- The ± is how far the figure could be off from the scatter of {RATE_WINDOW_S:.0}-second \
     rates over the run so far: a property of the measurement, not of the watch."
        ),
        format!(
            "- It needs about {RATE_SE_MIN_S:.0} s of beats in the take; a shorter reading \
     takes the scatter from the beats nearest it."
        ),
        "- Anything the ± can't show (a short stretch, missing beats) is named beside the \
     title."
            .into(),
        format!(
            "- Stopped after a long run, a line under the figure gives the whole take as the \
     command line reads it, with the 5th to 95th percentile of its {RATE_WINDOW_S:.0}-second \
     rates."
        ),
        "## True Clock".into(),
        "- True Clock, when shown, is the rate corrected for the sound card's own clock. A \
     card's crystal runs a steady 10 to 50 parts per million off."
            .into(),
        "- That moves every rate read on it by 1 to 4 seconds a day. The app times the \
     card's clock against the computer's while it listens."
            .into(),
        "- After 20 minutes (70 on Windows), once the timing is known to half a part per \
     million, a chip on this card and the station's card in Settings > Stations offer the result with a Keep \
     button."
            .into(),
        "- A busy computer delivers sound less evenly, so the offer can come later. The \
     result is only right if the computer's clock is kept by internet time."
            .into(),
        "- Once the error is kept (by Keep, or from the command line, which can also measure \
     it from a recording's clock log), the readings are put on it while listening (see \
     Reading It)."
            .into(),
        "- Each station's card in Settings > Stations shows its microphone's. Until then \
     the rate is read on the card's clock alone, as tg reads it."
            .into(),
        "## Reading It".into(),
        "- While listening, the big figure is put on the recording's own clock, as it would \
     be if the take were saved and opened again: the kept error, then the USB microphone's \
     lines once they are read. The hover says which."
            .into(),
        "- With neither, it stays on the card's clock, as tg reads it."
            .into(),
    ])
});

/// The rest of a "Clipped" chip's hover.
pub const CLIPPING: &str = "The loudest part of each tick reaches the top of the input's \
     range and is cut flat. That moves where the drop seems to be, so the amplitude and \
     the beat error read wrong; the rate comes from when the beats arrive, which clipping \
     doesn't change. Input Level is in Settings > Stations. If this stays with the level \
     turned down, the sound is cut before it: lower the microphone's boost in the \
     computer's sound settings.";

pub const AMPLITUDE: &[&str] = &[
    "How far the balance swings each way from rest, in degrees, averaged over the ticks and \
     tocks of the averaging time.",
    "## What It Shows",
    "- It is worked out from the time between the unlock and the drop of each beat (the \
     solid Unlock and dashed Drop lines on the Tick Tock Profile) and the lift angle.",
    "- So it is only as right as the lift angle, the Lift on the Calibre card.",
    "- Tick and Tock are the amplitude measured from each kind of beat alone.",
    "## The ± Figure",
    "- The ± is roughly how far the amplitude could be off from the scatter of its 2-second \
     pieces alone. It is precision, not accuracy.",
    "- The amplitude moves with the lift angle in proportion: 1° of lift moves it about 5° \
     at 260° with a 52° lift, less at lower amplitudes.",
    "- So a lift angle that is a little out matters more.",
    "- Anything the ± can't show (a lift angle assumed, clipped beats, a short stretch) is \
     named beside the title.",
];

pub const BEAT_ERROR: &[&str] = &[
    "How unevenly the tick and the tock are spaced, in milliseconds: zero when the balance's \
     rest point sits exactly midway between the pallet stones' lifting.",
    "## What It Shows",
    "- The big figure is timed from the unlock, the first sound of each beat, as tg \
     measures it (checked against tg in the regression tests).",
    "- The smaller one is timed from the beat as a whole, nearer the drop. It is the gap \
     between the two lines of dots on the strip.",
    "## Reading It",
    "- It is shown as a size. Which beat is the tick depends on where the analysis first \
     locks on, so which side is longer can flip from one run to the next.",
    "- The ± is the scatter of its 2-second pieces. Anything it can't show (clipped beats, \
     a short stretch) is named beside the title.",
];

pub static POSITION: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    worded(vec![
        "The position the watch is in on the stand: Dial Up, Dial Down, or standing on its \
     edge with the crown up, down, left or right."
            .into(),
        "## What It Shows".into(),
        "- The picture shows the watch as it lies, the hour that points up at the top, with \
     its name beside it. Under the name, with a servo stand: Held by the stand, or Turning."
            .into(),
        "- The 6 | 10 in the title adds the four stops halfway between the standing ones, \
     1:30 Up (1H30), 4:30 Up, 7:30 Up and 10:30 Up, for a stand that stops every 45°."
            .into(),
        "## Controls".into(),
        "- The picker under the name sets the position: pick from its menu to set it at once, \
     or step with ‹ and ›. With a servo stand, the stand turns the watch there, listening or \
     not."
            .into(),
        "- Cmd + arrows on a Mac, Ctrl + arrows elsewhere, step the same way, on the Bench and \
     not while typing: → and ↓ forward, ← and ↑ back, Dial Up, Dial Down, then round the \
     dial from 6 Down."
            .into(),
        format!(
            "- A step is set {} after the last one (the picker flashes from {}), or at once \
     with Enter.",
            duration_text(position_cursor::SET_S),
            duration_text(position_cursor::FLASH_S)
        ),
        "- Looking at a take, or during a Positions Test or a Power Reserve Test, the card \
     only shows the position: the one at the strip's latest beat on show, or the one the \
     test set."
            .into(),
        "- To correct a stretch, use the Paper Strip's Position Brush. Removing the painted \
     stretch reveals its recorded position."
            .into(),
        "- The brush is unavailable during a Power Reserve Test and during or after a \
     Positions Test."
            .into(),
        "## Changing It".into(),
        "- Changing it while listening marks a new stretch on the strip and the charts. The \
     readings, profile, distributions and Steadiness then use only this position's beats."
            .into(),
        format!(
            "- The settling after a move, the guided tests' Settle ({} unless set), is left \
     out of the readings. A saved take notes each position.",
            duration_text(SETTLE_S)
        ),
    ])
});

pub const LISTEN: &[&str] = &[
    "Listen starts the microphone; Stop lets go of it and keeps everything on show.",
    "## Controls",
    "- Listen with a watch picked in Watches: a new take of it, saved into it as it goes.",
    "- Listen with none, or Unsorted Takes picked: Quick Listen, kept only if you Save it, \
     and from then saved as it goes.",
    "- A watch picked from Save or the Watch line while Quick Listen listens takes the take. \
     Listening goes on, and it is saved into that watch as it goes.",
    "- Save: keeps what is on show in one of your watches or in a folder.",
    "- Headphones: hear the microphone, on the output and at the volume set in Settings > \
     General > Headphones.",
    "- Average: how many seconds of beats each reading is worked out over. Longer is \
     steadier, shorter follows changes sooner.",
];

pub static CALIBRE: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    worded(vec![
        "What the readings are worked out for: the watch's calibre, its beat rate and its \
     lift angle, the three in one place."
            .into(),
        "## Controls".into(),
        "- The title is the watch on the microphone, or No Watch (Quick Listen). Click it to \
     pick another, add one, or find one in Watches; the figure under it is its calibre."
            .into(),
        "- Calibre: pick it from the table and it sets the beat rate and the lift angle, \
     which then show here as text."
            .into(),
        "- Beat Rate: with no calibre set it is Auto, the standard rate nearest to the beats \
     of the first few seconds, shown beside it."
            .into(),
        format!("- Lift: with no calibre set, Lift is the default {DEFAULT_LIFT_DEG:.0}°."),
        "- Set either here, for a watch that beats at an unusual rate or runs far off, or \
     whose lift angle you know. For a watch with no calibre, what you set here is saved to \
     the watch."
            .into(),
        "## Words".into(),
        "- A beat rate is how many beats the watch makes an hour, ticks and tocks counted \
     alike."
            .into(),
        "- 28,800 is a balance swinging 4 times a second each way, 21,600 is 3, and 18,000 \
     is 2.5."
            .into(),
        "- The lift angle is what Amplitude is worked out from.".into(),
    ])
});

/// The group every pane toolbar's "?" ends with: how its icons work.
pub const TOOLBAR: &[&str] = &[
    "## The Toolbar",
    "- Hovering an icon names it, with what it does, and the key below draws each one beside \
     its name.",
    "- A switch stays pressed and tinted while it is on. A choice of two shows the one in \
     use, and a click changes it.",
    "- Of a row of icons, the tinted one is picked. A setting that holds a value shows its \
     name in words before its field.",
    "- When the pane is too narrow for them all, the last ones fold into the … menu at the \
     row's end, in words. They come back out when the pane is wide enough.",
];

pub const STRIP: &[&str] = &[
    "One dot for every beat, tick and tock in their colours, as a printing timegrapher draws \
     it on paper.",
    "## What It Shows",
    "- Along the strip is time; across it is how early or late each beat came.",
    "- Early and late are measured against a perfect clock beating exactly at the beat rate \
     (every 125 ms at 28,800 bph). Witschi and other timegraphers use the same words.",
    "- A beat that comes before that clock's beat is early; after it, late. A watch on time \
     keeps the same distance, so its dots run parallel to the edges.",
    "- A gaining watch beats a little early each time, so its dots drift steadily towards \
     the early side; a losing one towards late. The steeper the drift, the bigger the rate.",
    "- The ticks and the tocks make two lines; the gap between them is the beat error. A \
     line that runs off one edge comes back on the other, so the width is a zoom.",
    "- The track along the top (down the right when the strip runs down) shows each position \
     in teal, solid while the watch settles after a change, then fading. Masked stretches \
     are grey on it.",
    "## Lines Over It",
    "- The magenta rate line is the Rate reading drawn over the beats it was fitted to: if \
     the dots follow it, the reading describes them well.",
    "- The faint magenta lines beside it (Parallel Guides) run at the same slope across the \
     whole strip, one per grid step.",
    "- They show at a glance whether the dots everywhere run parallel to the rate or bend \
     away from it. Each can be shown without the other.",
    "- Amplitude, rate and beat error can be drawn over the strip as lines against the same \
     time, each on its own scale.",
    "- The scale's ends are written in the line's colour above the strip (or beside it when \
     the strip lies across).",
    "- Seeing amplitude beside the dots shows at once whether a wobble in the rate comes \
     with a change in amplitude.",
    "## Mouse",
    "- The wheel or a swipe moves along the time, as dragging along it does.",
    "- Cmd or Ctrl and the wheel (or a pinch) changes the length, out to the whole take. \
     Live, the newest beat stays at the edge; looking back, the time under the pointer stays \
     put.",
    "- Alt (Option on a Mac) and the wheel changes the width.",
    "- Drag across to slide the trace; double-click for the newest beats, centred.",
    "## Still Paper",
    "- Still Paper (the sheet with a wrapping trace, after Direction) keeps the paper put \
     while the pen sweeps along it.",
    "- It starts again at the start every Length, wiping the last lap just ahead of it, as \
     a scope draws. Off, the paper slides along under the pen, the newest beats at its edge.",
    "- The time under each stretch of ink is written beside it. On still paper, dragging \
     moves the pen through time the same way it moves moving paper.",
    "## Time of Day",
    "- Time of Day writes the time of day on this computer's clock under each of the \
     strip's time labels, and beside the cursor's time.",
    "- It counts from when the take began, each break in its sound moving it on. A take \
     with no start time shows its own time only.",
    "## Mask",
    "- Mask leaves stretches out of the readings, such as a bump of the stand. With it on, \
     drag along the strip over the beats to mask them (the pointer is a cross).",
    "- Drag a masked stretch's edge to move it (a two-way arrow at the edge), drag with the \
     right button to look back, and click a masked stretch to bring it back.",
    "- A right click brings one back with Mask on or off. While Mask is on, dragging masks \
     instead of sliding the trace.",
    "- Its beats stay on the strip, faint under the hatching. Nothing is read inside a \
     masked stretch and no reading reaches across one.",
    "- The charts, the steadiness tests and a Positions Test leave it out too. A take saved \
     from the app keeps them, and a recording opened from disk keeps them when it is saved.",
    "- Each point on the strip's line is the reading over the Average Over that ends there. \
     Just after a masked stretch the line is blank for about one Average Over.",
    "## Position Brush",
    "- Position Brush marks a stretch as one position: pick the position from its menu, then \
     drag along the strip.",
    "- Drag a change of position along the track to move it. Stop Painting in its menu puts \
     the brush down.",
];

pub const PROFILE: &[&str] = &[
    "The typical sound of a tick (blue) and a tock (deep orange).",
    "## What It Shows",
    "- The line is the beats' typical loudness, the band where the middle 80% fall. Time \
     runs in ms from the drop.",
    "- On a take kept without its sound, the line is the average of the 2 s profiles kept \
     in the Average Over window and the band the range of their bands.",
    "- A line from the top is an edge: Unlock, Drop or Peak. Amplitude comes from unlock to \
     drop, the beat error from the unlocks.",
    "- A bar across the curve marks where an edge meets it; a ring on the curve is a sound: \
     Unlock, Impulse or Drop Sound.",
    "- Hover a name, line or ring for its time; on a short plot, sound names show on hover.",
    "## Facts",
    "- Each plot's top-left gives its side's facts, at the same place on both. Hover it for \
     all four when it shows fewer.",
    "- The dashed line is the noise floor.",
    "## Controls",
    "- dB Scale: shows the level in decibels below the loudest point, so the quiet unlock \
     shows.",
    "- Time From: Shared puts Tick and Tock on one clock, the drops a beat error apart; Own \
     Drop puts both drops at 0 ms.",
];

pub const CHARTS: &[&str] = &[
    "Rate, amplitude and beat error over the whole take, one chart above the other, each \
     point a reading over the averaging time.",
    "## What It Shows",
    "- The charts' time axes move together.",
    "- With the pointer over a chart, each chart's strip above its plot reads every line's \
     value at that time.",
    "## Controls",
    "- The hare, the swing and the seesaw in the toolbar show or hide the Rate, Amplitude \
     and Beat Error charts.",
    "- The charts shown share the pane's height, and at least one stays on.",
    "- Fit in the toolbar shows the whole session again.",
    "## Mouse",
    "- The wheel, a swipe or dragging pans time within the take.",
    "- Cmd or Ctrl and the wheel (or a pinch) zooms it around the pointer, out to the whole \
     session.",
    "- A double-click fits the whole session again (and follows new beats while listening).",
    "- Clicking a moment shows it on the strip and in the readings.",
];

/// The Controls bullets every Steadiness view's "?" ends with (Hugh,
/// #1986): what the series switches do, then Info.
const STEADY_SERIES: &str = "- Series: Rate, Amplitude and Beat Error, each on or off. Turning \
     the others off gives one the whole pane.";
const STEADY_MAP: &str = "- Map: Rate, Amplitude or Beat Error, one map at a time, so it has room.";
const STEADY_INFO: &str =
    "- Info, the i at the right, gives what the tests found and their statistics.";

const STEADY_READINGS: &[&str] = &[
    "Every reading in time order: the steps, slides and two-state flips the tests look for.",
    "## What It Shows",
    "- A rate dot is a 10 s reading; an amplitude or beat error dot is a 2 s window.",
    "- On a long take each dot is the mean of a few readings, over a pale band from their \
     lowest to highest; pointing at it says how many.",
    "- Solid lines are stretches of constant level, drawn where the headline names a level \
     change or a slide.",
    "- Dashed lines are the two levels, where the readings flip between two states.",
    "- The tests need about 5 minutes of beats.",
];

const STEADY_PERIODS: &[&str] = &[
    "How strongly the readings repeat at each period, from the period search.",
    "## What It Shows",
    "- Across: the period, the time one repeat takes. Up: the search's score, how strongly \
     the readings repeat at that period.",
    "- The score has no unit; only its height against the dashed line matters.",
    "- The dashed line is the score a period needs for the search to list it.",
    "- The strongest listed period is labelled, with the wheel whose turn it matches, if any.",
    "- The headline's cycle is marked as the headline's.",
    "## Controls",
    "- dB Scale shows the scores in decibels; off, linear.",
    "- Wheel Periods and Mesh mark the wheels' turns and where their teeth meet.",
];

const STEADY_CYCLE: &[&str] = &[
    "The readings folded at the cycle the tests found, as if every turn were laid on top of \
     the first.",
    "- With no cycle found, they are folded at the turn of the longest wheel that fits, and \
     the note says so: that is not a cycle found.",
    "## What It Shows",
    "- Each turn's readings as dots, coloured by when the turn came: purple first, \
     yellow-green last.",
    "- A box round the middle half of each phase's readings, and their median shape as the \
     line.",
    "- The note gives the size beside a box's median height: the cycle's own peak to peak at \
     the headline's cycle, otherwise as the note says.",
];

const STEADY_AUTOCORRELATION: &[&str] = &[
    "How much each reading resembles the one a given time later.",
    "## What It Shows",
    "- Across: the lag. Up: the correlation, from −1 to +1.",
    "- Independent readings stay inside the dashed band at about 95 lags in 100. A rise back \
     to a peak outside it can mean the readings repeat at that lag.",
    "- The first clear repeat is marked with its lag: a peak well outside the band, after the \
     curve fell well below it, that comes back near twice its lag.",
    "- A lone peak isn't marked, since a cycle repeats and a chance bump doesn't.",
    "- When no peak repeats like that, but the autocorrelation found the headline's cycle, that \
     cycle's lag is marked.",
    "- The note gives the Ljung–Box p-value: under 0.01, the readings are not independent.",
];

const STEADY_ALLAN: &[&str] = &[
    "How much an average scatters as it is taken over longer and longer times: lower is \
     steadier.",
    "## What It Shows",
    "- Both axes are logarithmic: across, the averaging time; up, the scatter.",
    "- The dashed line is what independent readings would give. On or below it, the reading \
     only jitters; above it towards the right, it wanders or drifts.",
    "- A cycle puts a bump near 0.37 of its period.",
    "- The averaging time of least scatter is labelled: the most repeatable average this \
     take gives.",
    "- Hollow dots rest on too few differences to judge, and are never the least scatter.",
];

const STEADY_CUSUM: &[&str] = &[
    "The running sum of each reading's distance from the mean: a change of level bends it.",
    "## What It Shows",
    "- Scaled by the readings' long-run spread, so readings with no change of level stay \
     inside the dashed lines in about 95 takes in 100, correlated or not.",
    "- A step in the level bends the line into a V or a tent. Its corner is marked only where \
     the headline names a level change.",
];

const STEADY_FFT: &[&str] = &[
    "The size of the sine wave at each period, like Witschi's FFT.",
    "## What It Shows",
    "- Both axes are logarithmic: across, the period; up, a sine's amplitude, half its peak \
     to peak.",
    "- The rate's size is the swing it makes in 10 s rate readings, in s/d.",
    "- The wheels' periods are dotted, and twice a turn more loosely.",
    "## Controls",
    "- Timing draws the rate as the beat timing's spectrum, in ms, at every period. It needs \
     Rate on.",
    "- Wheel Periods and Mesh mark the wheels' turns and where their teeth meet.",
];

const STEADY_STFT: &[&str] = &[
    "Each period's size through the session, so a line that comes and goes shows where it is.",
    "## What It Shows",
    "- Across: the time in the session. Up: the period, on a log scale.",
    "- Colour: the size, with its key.",
    "- Each column is read from 20 minutes of readings, stepped 5 minutes, every period over \
     the same window, so this is the map to read a line's size from.",
    "- The rate's map is of the beat timing, in ms. A window with a reading missing is left \
     empty.",
    "## Controls",
    "- dB Scale shows the sizes in decibels; off, linear.",
    "- Wheel Periods and Mesh mark the wheels' turns and where their teeth meet.",
];

const STEADY_WAVELET: &[&str] = &[
    "Each period's size through the session, sharpened so a line shows exactly where and \
     when it is.",
    "## What It Shows",
    "- Across: the time in the session. Up: the period, on a log scale.",
    "- Colour: the size, with its key.",
    "- Short periods are read over short times and long ones over long, each moved to the \
     period it really turns at.",
    "- Under noise a line reads smaller here than it is: read its size from the STFT Map.",
    "- Each unbroken stretch is read alone, and its ends, which a long period's wavelet \
     can't reach, are left empty.",
    "## Controls",
    "- dB Scale shows the sizes in decibels; off, linear.",
    "- Wheel Periods and Mesh mark the wheels' turns and where their teeth meet.",
];

/// The "?" of one Steadiness view (Hugh's words, #1986): its own lines,
/// then the Controls every view shares, Series (Map, on the maps) and
/// Info, under the view's own Controls heading when it has one.
pub fn steadiness(view: steady::View) -> Vec<&'static str> {
    use steady::View;
    let own = match view {
        View::Readings => STEADY_READINGS,
        View::Periods => STEADY_PERIODS,
        View::Cycle => STEADY_CYCLE,
        View::Autocorrelation => STEADY_AUTOCORRELATION,
        View::Allan => STEADY_ALLAN,
        View::Cusum => STEADY_CUSUM,
        View::Fft => STEADY_FFT,
        View::Stft => STEADY_STFT,
        View::Wavelet => STEADY_WAVELET,
    };
    let mut out = own.to_vec();
    if !own.contains(&"## Controls") {
        out.push("## Controls");
    }
    let maps = matches!(view, View::Stft | View::Wavelet);
    out.push(if maps { STEADY_MAP } else { STEADY_SERIES });
    out.push(STEADY_INFO);
    out
}

pub const SCOPE: &[&str] = &[
    "The sound of the latest beats as it came in, high-passed so hum and rumble don't hide \
     it: what an oscilloscope on the microphone would show.",
    "## What It Shows",
    "- While listening it shows the last few seconds; stopped, or for a recording, the last \
     beats.",
    "## Controls",
    "- Span 20 ms shows one sound in detail, from before the unlock to after the drop, with \
     the Tick above the Tock and the unlock and drop marks from the Tick Tock Profile.",
    "- Span 5 and 10 ms show the drop closer still, and 50 ms the sound and what rings on \
     after it, with the same marks.",
    "- Span One Beat (the drum) runs from just before one beat to just before the next, at \
     the watch's beat rate.",
    "- Span 200 ms shows the whole beat and the quiet after it, the Tick above the Tock. \
     400 ms shows a Tick, the Tock after it and the next Tick in one row.",
    "- Beats: how many of the latest beats are drawn over each other, the older ones \
     fainter.",
    "- One beat shows exactly what was heard; several show how much the beats vary, which \
     the Tick Tock Profile averages away.",
];

pub static POSITIONS_TEST: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    worded(vec![
        "Leads the watch through the positions ticked in the menu beside New Test, and \
         measures each in turn."
            .into(),
        "## Steps".into(),
        "1. New Test sets the test up on a clear Bench. Start Test on the Listen card \
     starts it."
            .into(),
        "2. Turn the watch to the position the banner names. They come in one fixed order, \
     which that menu's hover gives."
            .into(),
        format!(
            "3. It settles for the time under Settle ({} unless set otherwise).",
            duration_text(SETTLE_S)
        ),
        format!(
            "4. Then it's measured for the time under Each Position ({} unless set \
     otherwise). Start Measurement goes on once the watch is turned.",
            duration_text(crate::guided::MEASURE_S)
        ),
        "5. After the last position the test ends by itself and keeps the take.".into(),
        "## What It Shows".into(),
        "- The table fills in as each position is measured: its rate, its difference from \
     the mean, amplitude and beat error, the same figures the command line gives."
            .into(),
        "- Then the means, the largest difference between the rates, and vertical less \
     horizontal."
            .into(),
        "- The Paper Strip marks Before Test, Settling, each measured stretch and the time \
     Not Used for Positions Test."
            .into(),
        "## Controls".into(),
        "- Pause: holds the test. What the position measured so far isn't used, and Resume \
     settles and measures it again from the start."
            .into(),
        "- Restart Measurement: the same at once, as after a knock.".into(),
        "- Stop Test… (Listen card): asks, then ends the test. The session and its \
     positions stay."
            .into(),
        "## The 24 Hour Test".into(),
        "1. Run the test just after winding, and choose Save Results for 24 Hours… from Save \
     Results. Saving the session keeps them too, as positions-test.json."
            .into(),
        "2. Leave the watch unwound and off the wrist. 24 hours later, without winding or \
     wearing it in between, set Wind to 24 Hours After and pick that test in Compare With."
            .into(),
        "3. With no watch, load its results with Load Full Wind… instead. Then \
     press New Test and start the test."
            .into(),
        "- The pane shows the earlier results, this test's, and both side by side with the \
     change in each position."
            .into(),
        "- The largest change in rate with crown right left out is Im, and the change in \
     the mean rate Ie."
            .into(),
        "## Saving".into(),
        "- Open Save Results for CSV, Text, JSON and, after a full-wind test with figures, \
     Save Results for 24 Hours…. Copy stays beside it."
            .into(),
        "- Save as CSV… and Copy write the watch's name, its calibre, beat rate and lift \
     angle, when the test began and its times, then the table."
            .into(),
        "- The Standard Error columns give each figure's ±: one standard error.".into(),
        "- In the 24 hour half they write both tests side by side. Copy puts tabs between \
     the columns, for a spreadsheet."
            .into(),
        "- Save as Text… writes the same as a plain-text report, lined up to read, print or \
     send."
            .into(),
        "## Opened Takes".into(),
        "- With no test on the Bench, Save as CSV…, Save as Text… and Copy write an opened \
     take's This Take table, without a test's start and times."
            .into(),
        "- On an opened 24 hour half, all three write its saved table and the full-wind test \
     it's compared with."
            .into(),
        "## JSON".into(),
        "- Save as JSON… reads the saved take's measurements and session details for another \
     program. Save the take and its changes first; its settings must match those on show."
            .into(),
        "- The file can hold the owner's name, your notes and folder paths on this computer."
            .into(),
    ])
});

/// The Dynamic Poise pane's "?", one for each choice of Position Names
/// (#2978): in Hour Down it names no H code, as the pane doesn't (#2940).
static DYNAMIC_POISE: LazyLock<[Vec<&'static str>; 4]> =
    LazyLock::new(|| Names::ALL.map(dynamic_poise_in));

/// The Dynamic Poise pane's "?" in the position names chosen.
pub fn dynamic_poise(names: Names) -> &'static [&'static str] {
    let i = Names::ALL.iter().position(|n| *n == names).unwrap_or(0);
    &DYNAMIC_POISE[i]
}

/// What the Dynamic Poise banner says to do at each stop, as the help
/// and the pane's hover word it: "which hour to turn to the top", or in
/// Hour Down, which has no H, "which position to turn the watch to"
/// (#2940).
pub fn poise_turn(names: Names) -> &'static str {
    match names {
        Names::HourDown => "which position to turn the watch to",
        _ => "which hour to turn to the top",
    }
}

/// The eight stops of a Dynamic Poise test as `names` names them, from
/// where it begins: "from 9H at the top: 9H, 7H30 … and 10H30", or in Hour
/// Down "from 3 Down: 3 Down, 9 Down … and 10:30 Down".
fn poise_stops(names: Names) -> String {
    use timegrapher_core::position_names::hour_short_in;
    use timegrapher_core::session::Position;
    let deg = |p: Position| p.top_deg().expect("an upright stop");
    let codes: Vec<String> = Position::POISE_RUN
        .iter()
        .map(|p| hour_short_in(deg(*p), names))
        .collect();
    let (last, rest) = codes.split_last().expect("eight stops");
    format!(
        "from {}: {} and {last}",
        poise_first_stop(names),
        rest.join(", ")
    )
}

/// Where a Dynamic Poise test begins, the first of the stops in the order
/// the test turns them, as the help, the pane's about text and New Test's
/// hover name it: "9H at the top", or "3 Down" in Hour Down (core
/// `hour_at_top_in`, #2940).
pub fn poise_first_stop(names: Names) -> String {
    use timegrapher_core::session::Position;
    let first = Position::POISE_RUN[0].top_deg().expect("an upright stop");
    timegrapher_core::position_names::hour_at_top_in(first, names)
}

fn dynamic_poise_in(names: Names) -> Vec<&'static str> {
    use timegrapher_core::poise;
    worded(vec![
        "Leads the watch through the eight upright positions, 45° apart, and measures each in \
     turn."
            .into(),
        "## Steps".into(),
        "1. New Test sets the test up on a clear Bench. Start Test on the Listen card starts \
     it."
        .into(),
        format!(
            "2. Turn the watch half way round, then 45° on, and so on, {}.",
            poise_stops(names)
        ),
        "3. Each settles and is measured for the times under Settle and Each Position, which \
     the Positions Test shares."
            .into(),
        format!(
            "- The banner says {}, and before the first is in it gives the amplitude so far.",
            poise_turn(names)
        ),
        "- The Current Position card turns to 10 for the test.".into(),
        "## What It Shows".into(),
        "- The table gives each position's rate, its difference from the average, amplitude \
     and beat error, then the Average row."
            .into(),
        format!(
            "- The picture has each rate at the hour that was at the {}, with its ±.",
            match names {
                Names::HourDown => "bottom",
                _ => "top",
            }
        ),
        format!(
            "- Once {} positions or more are in with no gap over {}° round the dial, the wave \
     the rate makes once round is fitted to them and drawn in grey with its fastest hour.",
            poise::MIN_SHOWN,
            poise::MAX_STOP_GAP_DEG
        ),
        "- The line over the picture states its size and fastest hour.".into(),
        "## Reading It".into(),
        "- The heavy spot, in the row over the pictures, is inferred: where the balance's heavy \
     spot hangs when the wave is fastest, from each position's own amplitude."
            .into(),
        format!(
            "- Poise moves the rate least at {}° amplitude and the other way above it. So \
     where any position may be near it, the row says the heavy spot is not stated.",
            timegrapher_core::figure_text::fixed_text(poise::NULL_AMPLITUDE_DEG, 1)
        ),
        "## Controls".into(),
        "- View: draws the same as a plot or round a watch face, and the balance seen from \
     the back."
            .into(),
        "- Wind, with a watch picked: Full Wind sets the watch's wind to now; Let Down leaves \
     it."
        .into(),
        "- Compare With: one of the watch's tests at the other wind, drawn with this one.".into(),
        "- Info: gives the fit in full, with the wave's twice-round terms, why the heavy spot \
     isn't stated and its caveats, the amplitudes that show it, and the table's notes."
            .into(),
        "## Two Amplitudes".into(),
        "- The quick way: let the watch down and test it, then wind it fully and test again, \
     about 25 minutes."
            .into(),
        "- Each wave has a line over the picture: filled points and a solid wave for the \
     lower amplitude, hollow and dashed for the higher."
            .into(),
        "- The Two Amplitudes row, over the pictures, says whether one heavy spot fits both \
     waves; Info says why, and the possible causes where it doesn't."
            .into(),
        "## The Balance".into(),
        "- Place each screw with the balance at rest and in beat, as it sits in the watch.".into(),
        "## Saving".into(),
        "- Copy writes the watch, its calibre, the table and the fit in words, with tabs \
     between the columns for a spreadsheet."
            .into(),
        "- Save as Text… writes the same as a plain-text report, lined up to read, print or \
     send."
            .into(),
    ])
}

pub static NOTES: &[&str] = &[
    "Your own words and photos on this take: the work done, what you saw, the room.",
    "## Kept With the Take",
    "- They are kept as you write; there is nothing to save. Written before \
     Listen, they go with the take that starts next.",
    "- A Quick Listen's go with its sound: Save or Keep in a Watch keeps them.",
    "- Click a photo to open it. Right-click it to delete it.",
];

pub static TEST_PLAN: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    use timegrapher_core::plan::words::{AFTER_RUN_DOWN, BEFORE_START};
    worded(vec![
        "Runs several tests in turn, on a stand or by hand: each step keeps its own take.".into(),
        "## Steps".into(),
        "1. Choose a plan in the Plan menu; Edit Plans… there opens Settings › Test Plans, \
     where a card for each plan changes its name and its steps."
            .into(),
        "2. New Test sets the plan up on a clear Bench.".into(),
        format!("3. {BEFORE_START}"),
        "## Notes".into(),
        "- A plan turns the watch, so the station needs a stand set up. With none, it runs \
     where a Pause comes before each turn: you put the watch in each position."
            .into(),
        "- A Pause waits for you, recording nothing, and shows your message. Resume goes on; \
     with Full Wind, the hours after winding start again then."
            .into(),
        "- A 24 Hours After step is due 24 h after winding.".into(),
        format!("- {AFTER_RUN_DOWN}"),
        "- Each step keeps its own Settle and Each Position, the app's when the step was added."
            .into(),
    ])
});

pub const REPORTS: &[&str] = &[
    "Each card is a watch report, which one take or several are saved as: right-click the \
     take, the takes picked or the watch, then Save Watch Report.",
    "## Your Shop",
    "- Its details are at the top of every page of every report, and Footer Text at the foot.",
    "- Paper starts as the one your region uses.",
    "## A Report",
    "- Choose… lists the watch's fields, notes and photos, and the take's note and photos. What \
     you tick is printed where it is filled in.",
    "- The switches add the table of positions and the differences between them.",
    "- Pages for Each Take: Results adds a page with the take's rate and amplitude over its \
     whole length, and the results that aren't on the first page.",
    "- The small page shows what the report prints, for an example watch.",
];

pub static COMPLICATION: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    use timegrapher_core::complication::DIFFERENCE_NAME;
    worded(vec![
        "Measures the watch in one position with a complication, such as a chronograph, off, \
     then on, then off again: how much it lowers the amplitude and moves the rate and beat \
     error."
            .into(),
        "## Steps".into(),
        "1. Put the watch in the position you want and set the Current Position card to it. \
     New Test sets the test up on a clear Bench; Start Test on the Listen card starts it."
            .into(),
        "2. The first stretch has the complication off. The banner says when to turn it on, \
     then off again, and you press Start On Measurement, then Start Off Measurement."
            .into(),
        "3. Each settles and is measured for the times under Settle and Each Stretch, which \
     every guided test shares."
            .into(),
        "## What It Shows".into(),
        format!(
            "- The table gives each stretch's amplitude, rate and beat error, then \
     {DIFFERENCE_NAME}: the On stretch less the two Offs either side of it."
        ),
        "- Amplitude comes first: the drop in amplitude is usually what you are checking.".into(),
        "- The plots give each stretch at its middle, with its ±, on one time axis. The dashed \
     line joins the two Offs, and the ring is where On would sit with the complication off."
            .into(),
        "- Each plot's title gives its finding in words. A change is named only when it is \
     clear of zero by twice its ±."
            .into(),
        "## Controls".into(),
        "- Info: how the difference and its ± are worked out.".into(),
        "## Saving".into(),
        "- Copy writes the watch, its calibre, the table and the findings, with tabs between \
     the columns for a spreadsheet."
            .into(),
    ])
});

pub static ISOCHRONISM: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    worded(vec![
        "How the rate changes with the amplitude as the mainspring lets down: a watch whose \
     rate holds as the amplitude falls is isochronous."
            .into(),
        "## What It Shows".into(),
        "- Each dot is the median rate in a band of amplitude, with a bar over its middle \
     half."
            .into(),
        format!(
            "- The Curve view needs the amplitude to fall through at least {ISO_MIN_BINS} bands of \
     {ISO_BIN_DEG:.0}° with {ISO_MIN_READINGS} readings in each, which a session of some \
     hours from full wind gives."
        ),
        "- It comes from the same tests as Steadiness, which the command line runs too.".into(),
        "## The Walk".into(),
        "- View in the toolbar picks the curve or the walk.".into(),
        "- The walk shows the rate against the amplitude stretch by stretch through the \
     session, each dot coloured by its time from the start, from dark to bright as the key \
     says."
            .into(),
        "- A trail shading from each dot's colour to the next's joins them in time order. It \
     breaks wherever a stretch was masked or the session broke."
            .into(),
        "- A ring marks the start, a large dot the end, and a ring each 12 hours. Hover a dot \
     for its time, amplitude and rate."
            .into(),
        "## A Run-Down in Several Positions".into(),
        "- A Power Reserve run cycled through positions on a stand draws one curve and one \
     walk for each position, each from that position's own readings, on one amplitude axis."
            .into(),
        "- Each position has its own colour and marker, named in the key row under the plot. \
     In the walk, each dot is one visit."
            .into(),
        format!(
            "- In the curve, each position's bar is set a little apart within its \
     {ISO_BIN_DEG:.0}° step, so none hides another."
        ),
    ])
});

pub static HISTOGRAMS: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    worded(vec![
        "How the rate's, amplitude's and beat error's values spread over the whole session \
     (masked stretches left out), one plot above the other."
            .into(),
        "## Reading It".into(),
        "- An average gives one number; these show whether the values come from one steady \
     state or from two."
            .into(),
        "- Two states might be a high and a low amplitude as a rubbing part comes and goes, \
     which a single average hides."
            .into(),
        "- Neither plot keeps the time order, so a slow swing between two states shows only \
     as a bend. The strip and the charts show when it happens."
            .into(),
        "## Probability".into(),
        "- Show: Probability is probability paper, as in flood-frequency analysis. Each value \
     is plotted against its rank, on a scale spaced in standard deviations and labelled in \
     percent."
            .into(),
        "- Values from one steady state, scattered about one mean, fall along the dashed \
     straight line (drawn through the median, with a slope from the middle half of the \
     values)."
            .into(),
        "- Two states draw two straighter stretches joined by a bend, or an S across the \
     line; a gap between two clusters shows as a flat step."
            .into(),
        "- The ends curling away from the line are a few unusual readings.".into(),
        "## Cumulative".into(),
        "- Show: Cumulative draws the share of values at or below each value, on a plain \
     scale."
            .into(),
        "- One state rises in one steep stretch, two states rise twice with a flatter stretch \
     between."
            .into(),
        "## Controls".into(),
        "- The hare, the swing and the seesaw in the toolbar show or hide each one; at least \
     one stays on."
            .into(),
        "- Values: Readings counts each reading, averaged over Average Over as on the charts \
     and the strip, so states lasting longer than that stand out clearly."
            .into(),
        format!(
            "- Values: 2 s counts each {STRETCH_S:.0} seconds of beats, the finest the app \
     measures amplitude and beat error. It catches quicker changes, with more scatter."
        ),
        format!("- For the rate, 2 s is the rate over each {STRETCH_S:.0} seconds of beats."),
        "## The Scale".into(),
        format!(
            "- The scale leaves out the most extreme {}% at each end, so a few stray readings \
     can't squeeze the rest together.",
            percent(distribution::TRIM)
        ),
        "- Off the scale, in each plot's facts box, says how many were left off.".into(),
    ])
});

pub static SIGNAL: LazyLock<&'static str> = LazyLock::new(|| {
    format!(
        "How far the beats stand above the background noise: the \
     typical beat's peak over the typical level between beats. Noise alone reads under \
     {MIN_SNR:.0}×. Listening counts beats from sound at {MIN_SNR:.0}× or more, or sound \
     that clips. Below {MIN_SNR:.0}×, it counts them only once their timing over \
     {SHORT_SPAN_S:.0} s looks like a watch's.\n\
     It measures loudness, not the shape of the tick: hum, knocks or a holder that \
     smears the sound are not caught by it."
    )
    .leak()
});

/// The Power Reserve pane's "?", its limits from core's and the position
/// card named by its title at this width.
pub fn power_reserve(card: &str) -> Vec<String> {
    use timegrapher_core::power_reserve::STOP_AFTER_S;
    vec![
        "Measures how long the watch runs from full wind until it stops.".to_string(),
        "## Steps".to_string(),
        format!(
            "1. Wind the watch fully, set it to a minute marker, and put it on the stand in \
     the position set on the {card} card."
        ),
        "2. New Test sets the run up, and Start Test on the Listen card starts it.".to_string(),
        "3. The app starts a new session and listens until the watch stops.".to_string(),
        "## What It Shows".to_string(),
        format!(
            "- The run ends at the last beat heard before {} min with none.",
            STOP_AFTER_S / 60.0
        ),
        "- Beats that come back sooner join the run, and the pane says how many times they \
     stopped and came back."
            .to_string(),
        "- When a stand's round of positions takes an hour or more, each whole round is one row: \
     Settle and Each Position set how much time it covers."
            .to_string(),
        "- Hide Outliers scales each chart to the run. Hours far off the rest are marked at \
     the chart's edge and counted over it; the table still gives their figures."
            .to_string(),
        "## While It Runs".to_string(),
        "- The computer is kept awake whatever Keep Awake is set to. If the system refuses, \
     Settings > General says so under Keep Awake."
            .to_string(),
        "- The position can't change.".to_string(),
        "- Stop Test… on the Listen card asks, then ends the test, keeping the run so far."
            .to_string(),
        "- A closed lid or Sleep from a menu still stops the computer.".to_string(),
        format!(
            "- A run that hasn't stopped after {} ends there.",
            timegrapher_core::power_reserve::limit_text()
        ),
        "## Saving".to_string(),
        "- When it ends, the take is kept in the picked watch's history (or in Unsorted with \
     no watch picked), named by the date and time it started and \"Power Reserve\"."
            .to_string(),
        "- Its results are in power-reserve.json: the run time from the first beat heard to \
     the last, in true time, and how it ended."
            .to_string(),
        "- With Analysis Only, the take is kept as its analysis alone: the sound is never \
     saved. Every pane reads the take as any other."
            .to_string(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The "?" texts that give a default state the one core and the app
    /// use: the settle, the lift angle and a Positions Test's measure,
    /// under the control that sets it (#684).
    #[test]
    fn the_help_states_the_defaults_in_use() {
        let settle = format!("Settle ({} unless", duration_text(SETTLE_S));
        assert!(super::POSITION.concat().contains(&settle));
        let lift = format!("Lift is the default {DEFAULT_LIFT_DEG:.0}°");
        assert!(super::CALIBRE.concat().contains(&lift));
        let test = super::POSITIONS_TEST.concat();
        let measure = format!(
            "time under Each Position ({} unless",
            duration_text(crate::guided::MEASURE_S)
        );
        assert!(test.contains(&settle) && test.contains(&measure), "{test}");
        assert!(!test.contains("under Measure"), "{test}");
    }

    /// The "?" texts that state a limit core reads by give core's own
    /// figure: the rate's ± and its windows, the isochronism curve's
    /// bands, the Distributions scale's trim and its 2 s values, the
    /// no-watch scatter (#690) and the signal the live screen needs (#704).
    #[test]
    fn the_help_states_the_limits_core_reads_by() {
        let rate = RATE.concat();
        let window = format!("{RATE_WINDOW_S:.0}-second rates");
        let unbroken = format!("about {RATE_SE_MIN_S:.0} s of beats in the take");
        assert!(rate.contains(&window) && rate.contains(&unbroken), "{rate}");
        let iso = ISOCHRONISM.concat();
        let bands = format!(
            "at least {ISO_MIN_BINS} bands of {ISO_BIN_DEG:.0}° with {ISO_MIN_READINGS} readings"
        );
        assert!(iso.contains(&bands), "{iso}");
        let trim = format!(
            "the most extreme {}% at each end",
            percent(distribution::TRIM)
        );
        assert!(HISTOGRAMS.concat().contains(&trim));
        let window = format!("2 s counts each {STRETCH_S:.0} seconds of beats");
        assert!(HISTOGRAMS.concat().contains(&window));
        // The live floor, from core; the status and corpus tests check
        // both halves against live listening (#2545).
        let noise = format!("Noise alone reads under {MIN_SNR:.0}×.");
        let floor = format!(
            "Listening counts beats from sound at {MIN_SNR:.0}× or more, or sound that clips. \
             Below {MIN_SNR:.0}×, it counts them only once their timing over \
             {SHORT_SPAN_S:.0} s looks like a watch's."
        );
        assert!(
            SIGNAL.contains(&noise) && SIGNAL.contains(&floor),
            "{}",
            *SIGNAL
        );
    }

    /// The Power Reserve "?" names the position card as it is captioned
    /// and gives core's limits: ten minutes with no beat, and 80 h.
    #[test]
    fn the_power_reserve_help_names_the_card_and_core_limits() {
        for card in ["Current Position", "Position"] {
            let text = super::power_reserve(card).join(" ");
            assert!(text.contains(&format!("set on the {card} card")), "{text}");
            assert!(text.contains("before 10 min with none"), "{text}");
            assert!(text.contains("after 80 h ends there"), "{text}");
        }
    }

    /// The sentences in `text`: each ends at a `.`, `?` or `!` (after an
    /// optional closing quote or bracket) followed by a space and a
    /// capital or a digit, or at the end.
    fn sentences(text: &str) -> usize {
        let b: Vec<char> = text.trim_end().chars().collect();
        let mut n = 1;
        for i in 0..b.len() {
            if !matches!(b[i], '.' | '?' | '!') {
                continue;
            }
            let mut j = i + 1;
            while j < b.len() && matches!(b[j], '"' | ')' | '\u{201d}') {
                j += 1;
            }
            if j + 1 < b.len()
                && b[j] == ' '
                && (b[j + 1].is_uppercase() || b[j + 1].is_ascii_digit())
            {
                n += 1;
            }
        }
        n
    }

    /// Every "?" text, by name, as it is drawn.
    pub(crate) fn every_help_text() -> Vec<(&'static str, Vec<String>)> {
        let own = |t: &[&str]| t.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        vec![
            ("STATIONS", own(STATIONS)),
            ("RATE", own(&RATE)),
            ("AMPLITUDE", own(AMPLITUDE)),
            ("BEAT_ERROR", own(BEAT_ERROR)),
            ("POSITION", own(&POSITION)),
            ("LISTEN", own(LISTEN)),
            ("NOTES", own(NOTES)),
            ("CALIBRE", own(&CALIBRE)),
            ("STRIP", own(STRIP)),
            ("PROFILE", own(PROFILE)),
            ("CHARTS", own(CHARTS)),
            ("SCOPE", own(SCOPE)),
            (
                "steadiness(Readings)",
                own(&steadiness(steady::View::Readings)),
            ),
            (
                "steadiness(Periods)",
                own(&steadiness(steady::View::Periods)),
            ),
            ("steadiness(Cycle)", own(&steadiness(steady::View::Cycle))),
            (
                "steadiness(Autocorrelation)",
                own(&steadiness(steady::View::Autocorrelation)),
            ),
            ("steadiness(Allan)", own(&steadiness(steady::View::Allan))),
            ("steadiness(Cusum)", own(&steadiness(steady::View::Cusum))),
            ("steadiness(Fft)", own(&steadiness(steady::View::Fft))),
            ("steadiness(Stft)", own(&steadiness(steady::View::Stft))),
            (
                "steadiness(Wavelet)",
                own(&steadiness(steady::View::Wavelet)),
            ),
            ("TEST_PLAN", own(&TEST_PLAN)),
            ("REPORTS", own(REPORTS)),
            ("POSITIONS_TEST", own(&POSITIONS_TEST)),
            ("dynamic_poise(Crown)", own(dynamic_poise(Names::Crown))),
            ("dynamic_poise(HourUp)", own(dynamic_poise(Names::HourUp))),
            (
                "dynamic_poise(HourDown)",
                own(dynamic_poise(Names::HourDown)),
            ),
            ("dynamic_poise(Pendant)", own(dynamic_poise(Names::Pendant))),
            ("COMPLICATION", own(&COMPLICATION)),
            ("ISOCHRONISM", own(&ISOCHRONISM)),
            ("HISTOGRAMS", own(&HISTOGRAMS)),
            ("power_reserve", power_reserve("Current Position")),
            ("LIBRARY_HELP", own(crate::settings_window::LIBRARY_HELP)),
            ("MANAGE_HELP", own(crate::calibre_ui::MANAGE_HELP)),
            ("watches::HELP", own(crate::watches::HELP)),
            ("stand_pane::HELP", own(crate::app::stand_pane::HELP)),
        ]
    }

    fn has(t: &[&str], line: &str) -> bool {
        t.contains(&line)
    }

    /// Cycle's hover and "?" say what it is folded at when no cycle was
    /// found, so its chart isn't read as one (#3503).
    #[test]
    fn cycles_words_say_what_no_cycle_found_is_folded_at() {
        let hint = steady::View::Cycle.hint();
        let wheel = "at the turn of the longest wheel that fits";
        assert!(
            hint.contains(&format!("with none found, {wheel}")),
            "{hint}"
        );
        let line = format!(
            "- With no cycle found, they are folded {wheel}, and the note says so: that is not \
             a cycle found."
        );
        assert!(has(STEADY_CYCLE, &line), "{STEADY_CYCLE:#?}");
    }

    /// The Dynamic Poise "?" under Crown, Hour Up and Pendant reads as it
    /// did before it followed Position Names (#2978).
    #[test]
    fn the_dynamic_poise_help_is_unchanged_but_in_hour_down() {
        for names in [Names::Crown, Names::HourUp, Names::Pendant] {
            let t = dynamic_poise(names);
            for line in [
                "2. Turn the watch half way round, then 45° on, and so on, from 9H at the top: \
                 9H, 3H, 1H30, 7H30, 6H, 12H, 10H30 and 4H30.",
                "- The banner says which hour to turn to the top, and before the first is in \
                 it gives the amplitude so far.",
                "- The picture has each rate at the hour that was at the top, with its ±.",
            ] {
                assert!(has(t, line), "{names:?} lacks {line:?}: {t:#?}");
            }
        }
    }

    /// In Hour Down the Dynamic Poise "?" names its stops as the pane
    /// does (Hugh 131 on #2978), each line checked whole.
    #[test]
    fn the_dynamic_poise_help_names_hour_down_stops_as_the_pane_does() {
        let down = dynamic_poise(Names::HourDown);
        for line in [
            "2. Turn the watch half way round, then 45° on, and so on, from 3 Down: 3 Down, \
             9 Down, 7:30 Down, 1:30 Down, 12 Down, 6 Down, 4:30 Down and 10:30 Down.",
            "- The banner says which position to turn the watch to, and before the first is \
             in it gives the amplitude so far.",
            "- The picture has each rate at the hour that was at the bottom, with its ±.",
        ] {
            assert!(has(down, line), "Hour Down lacks {line:?}: {down:#?}");
        }
    }

    /// No line of the Dynamic Poise "?" in Hour Down has an H code
    /// (Hugh 121 on #2940: no H anywhere in Hour Down).
    #[test]
    fn the_dynamic_poise_help_has_no_h_code_in_hour_down() {
        for line in dynamic_poise(Names::HourDown) {
            let b = line.as_bytes();
            assert!(
                !b.windows(2).any(|w| w[0].is_ascii_digit() && w[1] == b'H')
                    && !line.contains("at the top"),
                "an H code in Hour Down: {line:?}"
            );
        }
    }

    /// Stations' "?" names what a kept clock gives as True Clock, the
    /// app's one name for a rate corrected for the card's clock (Hugh 127
    /// on #2971; Quartz Correction's moved into the station cards, #3240).
    #[test]
    fn quartz_correction_help_answers_in_true_clock() {
        assert!(STATIONS.iter().any(|l| l.contains(
            "After 20 minutes (70 on Windows), Keep stores that error, and rates read on it are \
             corrected as True Clock."
        )));
    }

    /// Every "?" text has the shape of the design guide's section 6
    /// (Hugh, #1520): a one-sentence answer, then headed groups of short
    /// bullets and steps, no group over six bullets; and the toolbar's
    /// group that every pane's "?" ends with keeps the same rules.
    #[test]
    fn every_help_text_has_its_shape() {
        let mut texts = every_help_text();
        let mut toolbar = vec!["The answer.".to_string()];
        toolbar.extend(own_toolbar());
        texts.push(("TOOLBAR", toolbar));
        for (name, text) in &texts {
            assert!(!text.is_empty(), "{name}");
            let Line::Answer(answer) = line(0, &text[0]) else {
                unreachable!()
            };
            let marked = answer.starts_with("## ")
                || answer.starts_with("- ")
                || matches!(line(1, answer), Line::Step(..));
            assert!(!marked, "{name}: the answer is plain: {answer}");
            assert_eq!(sentences(answer), 1, "{name}: one sentence: {answer}");
            let headed = text
                .iter()
                .enumerate()
                .any(|(i, t)| matches!(line(i, t), Line::Heading(_)));
            assert!(text.len() <= 2 || headed, "{name}: no group heading");
            let mut bullets = 0;
            for (i, t) in text.iter().enumerate().skip(1) {
                match line(i, t) {
                    Line::Heading(h) => {
                        assert!(!h.is_empty(), "{name}: empty heading");
                        bullets = 0;
                    }
                    Line::Bullet(w) | Line::Step(_, w) | Line::Paragraph(w) => {
                        if matches!(line(i, t), Line::Bullet(_)) {
                            bullets += 1;
                            assert!(bullets <= 6, "{name}: a group over six bullets at {w}");
                        }
                        assert!(sentences(w) <= 2, "{name}: over two sentences: {w}");
                        assert!(
                            w.chars().count() <= 220,
                            "{name}: over 220 characters ({}): {w}",
                            w.chars().count()
                        );
                    }
                    Line::Answer(_) => unreachable!(),
                }
            }
        }
    }

    fn own_toolbar() -> Vec<String> {
        TOOLBAR.iter().map(|s| s.to_string()).collect()
    }

    /// A line's start sets how it is drawn: the first is the answer,
    /// then headings, bullets, numbered steps and plain paragraphs.
    #[test]
    fn a_lines_start_sets_its_kind() {
        assert_eq!(
            line(0, "## Not a heading"),
            Line::Answer("## Not a heading")
        );
        assert_eq!(line(1, "## Controls"), Line::Heading("Controls"));
        assert_eq!(line(1, "- Span: 20 ms"), Line::Bullet("Span: 20 ms"));
        assert_eq!(line(2, "12. Turn it"), Line::Step("12.", "Turn it"));
        assert_eq!(line(2, "24 hours later"), Line::Paragraph("24 hours later"));
        assert_eq!(line(2, "1.5 s"), Line::Paragraph("1.5 s"));
        assert_eq!(sentences("One. Two 3.5 s. Three…"), 3);
        assert_eq!(
            sentences("Save as CSV… and Copy (Listen card). 24 hours"),
            2
        );
    }

    /// The app's source, outside the tests and the help's own files: each
    /// file's path and text.
    fn app_sources() -> Vec<(String, String)> {
        fn walk(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                let name = p.to_string_lossy().to_string();
                if p.is_dir() {
                    walk(&p, out);
                } else if name.ends_with(".rs") && !name.contains("tests") {
                    out.push((name, std::fs::read_to_string(&p).unwrap()));
                }
            }
        }
        let mut out = Vec::new();
        walk(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut out,
        );
        out
    }

    /// The third argument of each call to `f(` in `text`, as written.
    fn third_args(text: &str, f: &str) -> Vec<String> {
        let mut found = Vec::new();
        for (at, _) in text.match_indices(f) {
            let mut depth = 0;
            let mut args = vec![String::new()];
            for c in text[at + f.len()..].chars() {
                match c {
                    '(' | '[' | '{' => depth += 1,
                    ')' | ']' | '}' if depth == 0 => break,
                    ')' | ']' | '}' => depth -= 1,
                    ',' if depth == 0 => {
                        args.push(String::new());
                        continue;
                    }
                    _ => {}
                }
                args.last_mut().unwrap().push(c);
            }
            if let Some(a) = args.get(2) {
                found.push(a.trim().trim_start_matches(['&', '*']).to_string());
            }
        }
        found
    }

    /// No "?" text escapes the shape test (Trevor's review of #1552):
    /// every help text the app's source names is in
    /// [`every_help_text`], and every call that draws a "?" passes one
    /// by name, or a local fed only from those.
    #[test]
    fn every_help_call_passes_a_text_the_shape_test_covers() {
        let covered: Vec<&str> = every_help_text().iter().map(|t| t.0).collect();
        let named = |path: &str| {
            let last = path.rsplit("::").next().unwrap_or(path);
            covered.contains(&last) || covered.contains(&path)
        };
        // Hovers of one string, not "?" texts.
        let hovers = ["CLIPPING", "SIGNAL", "TOOLBAR"];
        // Locals that hold one of the texts above: the reading cards'
        // (RATE, AMPLITUDE, BEAT_ERROR, LISTEN), the sound panes'
        // (PROFILE, SCOPE) and Power Reserve's (`power_reserve`).
        let locals = ["help", "text", "paragraphs", "help_text"];
        let mut seen = 0;
        for (file, text) in app_sources() {
            if file.ends_with("help.rs") {
                continue;
            }
            for word in text.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == ':')) {
                let path = word.trim_matches(':');
                let is_help = path.starts_with("help::")
                    && path[6..]
                        .chars()
                        .all(|c| c.is_ascii_uppercase() || c == '_')
                    && path.len() > 6;
                let is_named_help = path.ends_with("HELP") && path.contains("::");
                if (is_help || is_named_help) && !hovers.iter().any(|h| path.ends_with(h)) {
                    assert!(named(path), "{file}: {path} isn't in every_help_text");
                    seen += 1;
                }
            }
            for f in [
                "theme::help(",
                "pane_toolbar(",
                "pane_toolbar_pinned(",
                "pane_toolbar_info(",
                "help_with_key(",
            ] {
                // A definition's parameter, not a call.
                for arg in third_args(&text, f)
                    .into_iter()
                    .filter(|a| !a.contains(": "))
                {
                    let ok = locals.contains(&arg.as_str()) || named(&arg) || arg == "[]";
                    assert!(ok, "{file}: {f}… passes {arg}");
                }
            }
        }
        assert!(seen > 15, "{seen}");
    }
}
