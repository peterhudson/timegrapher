//! The pictures on the pane buttons. Each is a small drawing on a 24 by 24
//! grid, kept as the SVG it was designed in and drawn with egui's painter:
//! the few SVG elements and path commands the drawings use, read once and
//! flattened into lines.

use crate::theme::Icon;
use eframe::egui::{self, epaint, Color32, Pos2, Rect, Shape, Stroke};
use std::sync::OnceLock;

/// Every icon, in the order of [`drawing`]'s arms.
const ALL: [Icon; 95] = [
    Icon::Readings,
    Icon::Watch,
    Icon::Strip,
    Icon::Profile,
    Icon::Scope,
    Icon::Isochronism,
    Icon::Positions,
    Icon::Poise,
    Icon::Complication,
    Icon::Rate,
    Icon::Amplitude,
    Icon::BeatError,
    Icon::Charts,
    Icon::Distributions,
    Icon::Steadiness,
    Icon::Periods,
    Icon::Cycle,
    Icon::Autocorrelation,
    Icon::Allan,
    Icon::Cusum,
    Icon::Fft,
    Icon::Stft,
    Icon::Wavelet,
    Icon::Reserve,
    Icon::Plan,
    Icon::Microphone,
    Icon::Settings,
    Icon::Listen,
    Icon::Stop,
    Icon::Save,
    Icon::Headphones,
    Icon::Pencil,
    Icon::DialUp,
    Icon::DialDown,
    Icon::CrownUp,
    Icon::CrownDown,
    Icon::CrownLeft,
    Icon::CrownRight,
    Icon::Export,
    Icon::Bucket,
    Icon::Wheel,
    Icon::Mesh,
    Icon::Copy,
    Icon::SaveTable,
    Icon::Calipers,
    Icon::Tape,
    Icon::RateLine,
    Icon::Rails,
    Icon::Truing,
    Icon::AutoCentre,
    Icon::Masks,
    Icon::ArrowDown,
    Icon::ArrowRight,
    Icon::Stacked,
    Icon::Beside,
    Icon::Db,
    Icon::PalletFork,
    Icon::OneClock,
    Icon::TwoClocks,
    Icon::Notes,
    Icon::Trace,
    Icon::Drum,
    Icon::Traces,
    Icon::Stopwatch,
    Icon::Pin,
    Icon::Gears,
    Icon::Roll,
    Icon::ProbLine,
    Icon::SCurve,
    Icon::TwoSeconds,
    Icon::BarrelIn,
    Icon::Barrel24,
    Icon::BarrelOut,
    Icon::Hourglass,
    Icon::Wave,
    Icon::Sheet,
    Icon::Search,
    Icon::Sort,
    Icon::WatchBox,
    Icon::NewWatch,
    Icon::Back,
    Icon::Screwdriver,
    Icon::NewPhoto,
    Icon::Funnel,
    Icon::Fit,
    Icon::Highlighter,
    Icon::Info,
    Icon::IsoCurve,
    Icon::IsoWalk,
    Icon::StillPaper,
    Icon::TimeOfDay,
    Icon::Cradle,
    Icon::ServoStand,
    Icon::OnDrawing,
    Icon::HideOutliers,
];

/// The drawing behind each icon, with the pun it makes.
#[expect(
    clippy::too_many_lines,
    reason = "one arm per icon, each its SVG data: the match is how the compiler checks every Icon has a drawing (#514)"
)]
fn drawing(icon: Icon) -> &'static str {
    match icon {
        // A speedometer: The three big numbers you glance at, like a car's dials.
        Icon::Readings => {
            r#"<path d="M3.5 17a8.5 8.5 0 0 1 17 0"/><path d="M12 17l4.2-5.6"/><circle cx="12" cy="17" r="1.3" fill="currentColor"/><path d="M6.2 11.3l1 .9M12 8.5v1.3M17.8 11.3l-1 .9"/>"#
        }
        // A wristwatch on its strap: Your watches, and the take of one running or on show. Drawn in brass.
        Icon::Watch => {
            r#"<path d="M8.6 7.2L9.4 2h5.2l.8 5.2M8.6 16.8L9.4 22h5.2l.8-5.2"/><circle cx="12" cy="12" r="5.6"/><path d="M17.6 11h1.4v2h-1.4"/><path d="M12 12V8.8M12 12l2.2 1.2"/>"#
        }
        // A pole dancer: The strip, as in stripper. Family friendly: long hair, a dress, and a pole.
        Icon::Strip => {
            r#"<path d="M5 2v20"/><circle cx="12.6" cy="4.4" r="1.9"/><path d="M14.3 3.3c2.4-.2 4 1.4 4.8 3.6-.8-.3-1.6-.2-2.2.2 1.4.8 2.2 2.4 2.4 4.2-1.2-.8-2.4-1-3.4-.8.6 1 .8 2 .6 3"/><path d="M11.6 6.4L5 3.6"/><path d="M11.6 8.6L5 10.6"/><path d="M12.2 6.4l-.2 3.2"/><path d="M11.4 9.4L7.6 16.6c3 1.2 6.4 1.1 9.4-.4L13 9.4z"/><path d="M9.4 17.3L5 20"/><path d="M14.4 17.1l2 4.9"/>"#
        }
        // A stethoscope: Listening closely to one beat, the way a doctor listens to a heart.
        Icon::Profile => {
            r#"<path d="M5.5 3v5a4.5 4.5 0 0 0 9 0V3"/><path d="M10 12.5v2.5a4.5 4.5 0 0 0 9 0v-1"/><circle cx="19" cy="12" r="2"/>"#
        }
        // A magnifying glass on a beat: One beat's sound, looked at up close.
        Icon::Scope => {
            r#"<circle cx="10" cy="10" r="6.5"/><path d="M14.8 14.8L20.5 20.5"/><path stroke-width="1.3" d="M4 10h1.6l1-4.4 1 8.6 1-6.6 1 5 1-3.2.9 2 .8-1h2.6"/>"#
        }
        // A metronome: Keeping the same time however wide the swing.
        Icon::Isochronism => {
            r#"<path d="M7.5 21h9L14 4h-4z"/><path d="M12 17.5L16.5 6"/><circle cx="15.2" cy="9.4" r="1.4" fill="currentColor"/>"#
        }
        // A die showing six: Six faces, six positions: DU, DD, CU, CD, CL and CR.
        Icon::Positions => {
            r#"<rect x="3.5" y="3.5" width="17" height="17" rx="3.5"/><g fill="currentColor" stroke="none"><circle cx="8.5" cy="8" r="1.4"/><circle cx="8.5" cy="12" r="1.4"/><circle cx="8.5" cy="16" r="1.4"/><circle cx="15.5" cy="8" r="1.4"/><circle cx="15.5" cy="12" r="1.4"/><circle cx="15.5" cy="16" r="1.4"/></g>"#
        }
        // A Ferris wheel: Each seat comes to the top in turn, as each hour does in a Dynamic Poise test.
        Icon::Poise => {
            r#"<circle cx="12" cy="10" r="7"/><path d="M12 3v14M5 10h14M7 5l10 10M17 5L7 15"/><path d="M12 10l-4.5 11.5M12 10l4.5 11.5M5 21.5h14"/><g fill="currentColor" stroke="none"><circle cx="12" cy="3" r="1.3"/><circle cx="17" cy="5" r="1.3"/><circle cx="19" cy="10" r="1.3"/><circle cx="17" cy="15" r="1.3"/><circle cx="12" cy="17" r="1.3"/><circle cx="7" cy="15" r="1.3"/><circle cx="5" cy="10" r="1.3"/><circle cx="7" cy="5" r="1.3"/></g>"#
        }
        // A light switch: Off, on, then off again, as the Complication Test turns it.
        Icon::Complication => {
            r#"<rect x="6.5" y="2.5" width="11" height="19" rx="2.5"/><rect x="9.5" y="6.5" width="5" height="11" rx="1.5"/><path d="M10.2 12h3.6"/><path d="M10.8 12l-1.4-4.6h5.2L13.2 12" fill="currentColor"/>"#
        }
        // A leaping hare: Gaining or losing: how fast the watch runs.
        Icon::Rate => timegrapher_core::icons::RATE,
        // A swing: How far the balance swings, like a child on a swing.
        Icon::Amplitude => timegrapher_core::icons::AMPLITUDE,
        // Two children on a seesaw: Tick and tock out of balance: one up, one down.
        Icon::BeatError => timegrapher_core::icons::BEAT_ERROR,
        // A camel: The charts plot a course across the take, as a camel crosses a desert.
        Icon::Charts => {
            r#"<path d="M4 10.5C4 8 5.6 7.4 7 6.6 8.2 3 12 3 13 6.6c.6 1.8 1.8 2.2 3 2.6L18.2 6.8c.4-1 1.4-1.6 2.6-1.4l1.2.6-.4 1-1.2.2-1.8 4.2c-.6 1.6-1.8 2.6-3.6 2.6H6.6C5 14 4 12.6 4 10.5z"/><path d="M6.6 14v7.5M8.6 14v7.5M14.2 14v7.5M16.2 13.8v7.7"/><path d="M4 10.4l-1 3.6"/><circle cx="20.4" cy="6.6" r=".5" fill="currentColor" stroke="none"/>"#
        }
        // A jellyfish: A jellyfish's body is called its bell, like a normal distribution's curve.
        Icon::Distributions => {
            r#"<path d="M4.5 12.5a7.5 7.5 0 0 1 15 0c-1.25.9-2.5.9-3.75 0-1.25.9-2.5.9-3.75 0-1.25.9-2.5.9-3.75 0-1.25.9-2.5.9-3.75 0z"/><path d="M7.4 14c-.8 2 .8 3.4 0 5.4M10.8 14.2c-.8 2.1.8 3.9 0 6.6M13.2 14.2c.8 2.1-.8 3.9 0 6.6M16.6 14c.8 2-.8 3.4 0 5.4"/>"#
        }
        // A spirit level: Is it holding level, or drifting?
        Icon::Steadiness => {
            r#"<rect x="2.5" y="8.5" width="19" height="7" rx="2"/><rect x="8.5" y="10.3" width="7" height="3.4" rx="1.7"/><circle cx="12.6" cy="12" r=".9" fill="currentColor"/><path d="M10.2 9v6M13.8 9v6"/>"#
        }
        // A steam train: The periods of the train wheels, which turn up in the rate.
        Icon::Periods => {
            r#"<path d="M3 17V7.5h5V11h10.5a2.5 2.5 0 0 1 2.5 2.5V17z"/><path d="M2 7.5h7"/><path d="M15.5 11V7.6h2.6V11"/><rect x="4.4" y="9" width="2.2" height="2.2" rx=".4"/><circle cx="6" cy="19" r="2.2"/><circle cx="11.8" cy="19" r="2.2"/><circle cx="17.4" cy="19" r="2.2"/><path d="M6 19h11.4"/>"#
        }
        // A bicycle: One cycle's shape. A cycle.
        Icon::Cycle => {
            r#"<circle cx="6" cy="16" r="4"/><circle cx="18" cy="16" r="4"/><path d="M6 16l4-7h6.5L18 16M10 9l3 7H6M13 16l3.5-7"/><path d="M8.6 7h2.8M16.5 9l.6-2.5h2.2"/>"#
        }
        // A parrot: Something that repeats itself.
        Icon::Autocorrelation => {
            r#"<path d="M3 18.2h14"/><circle cx="11" cy="6.2" r="3.2"/><path d="M14 4.6c2.4-.6 4.2.8 4 3.2-.1 1.2-.8 2.2-1.8 2.4.3-.9-.1-1.8-1.6-1.8"/><circle cx="11.8" cy="5.6" r=".7" fill="currentColor" stroke="none"/><path d="M9.4 3.2c-.6-1.2-.4-2.2.4-2.8M11 3c.1-1.2.7-2 1.7-2.2"/><path d="M8.4 8.4c-2 2.4-2.4 6-.8 9.8h3.4c1.8-2.6 2.4-6 1.4-9.2"/><path d="M8.8 11c1.4 1.6 1.8 3.8 1.2 6.4"/><path d="M8.2 18.2l-2.6 4.4M10 18.2l-.6 4.6"/>"#
        }
        // An Allen key and its bolt: Allan, Allen. Sorry.
        Icon::Allan => {
            r#"<path d="M4 6.2v9.6a5.2 5.2 0 0 0 5.2 5.2h7.2v-3.2H9.2a2 2 0 0 1-2-2V6.2"/><path d="M4 6.2l.8-1.4h1.6l.8 1.4"/><path d="M17.5 2.6l3.4 2v3.9l-3.4 2-3.4-2V4.6z"/><path d="M17.5 4.9l1.4.8v1.6l-1.4.8-1.4-.8V5.7z"/>"#
        }
        // An abacus: A running sum, kept on beads.
        Icon::Cusum => {
            r#"<rect x="3" y="4.5" width="18" height="15" rx="2"/><path d="M3 9.5h18M3 14.5h18"/><g fill="currentColor" stroke="none"><ellipse cx="6.4" cy="9.5" rx="1.6" ry="2.3"/><ellipse cx="10.8" cy="9.5" rx="1.6" ry="2.3"/><ellipse cx="17.4" cy="9.5" rx="1.6" ry="2.3"/><ellipse cx="6.4" cy="14.5" rx="1.6" ry="2.3"/><ellipse cx="13.4" cy="14.5" rx="1.6" ry="2.3"/><ellipse cx="17.4" cy="14.5" rx="1.6" ry="2.3"/></g>"#
        }
        // A prism: Splitting the rate into its frequencies, as a prism splits light.
        Icon::Fft => {
            r#"<path d="M11 4l7.5 14h-15z"/><path d="M1.5 13.4l6.4-1.6"/><path d="M14.6 11.6l7.9-3M14.9 12.2l7.6 0M15.2 12.8l7.3 3.4"/>"#
        }
        // A window: The STFT reads the readings a window at a time.
        Icon::Stft => {
            r#"<rect x="4.5" y="3.5" width="15" height="15" rx="1.5"/><path d="M12 3.5v15M4.5 11h15"/><path d="M2.5 21h19"/>"#
        }
        // A little breaking wave: A wavelet.
        Icon::Wavelet => {
            r#"<path d="M2 18.5c2.6 0 4-1.6 5-4.6 1.2-3.8 3.8-6.4 7.4-6.4 3 0 5.1 2 5.1 4.4 0 1.8-1.3 3-2.9 3-1.4 0-2.4-1-2.4-2.2 0-1 .7-1.8 1.6-1.8"/><path d="M2 21.5h20"/>"#
        }
        // A fuel gauge near empty: The power reserve, run down to the last.
        Icon::Reserve => {
            r#"<path d="M3.5 17a8.5 8.5 0 0 1 17 0"/><path d="M12 17l-5.2-4.4"/><circle cx="12" cy="17" r="1.3" fill="currentColor"/><path d="M5.2 9.6l1.2 1M18.8 9.6l-1.2 1M12 6.8v1.6"/><path d="M3 20.5h18"/>"#
        }
        // A run of dominoes: each test of a plan sets off the next, with nobody there to push.
        Icon::Plan => {
            r#"<path d="M2.5 21.5h19"/><rect x="3" y="9" width="4" height="12" rx=".8"/><path d="M9.2 21.3l1.6-11.4 3.9.6-1.6 11.4"/><path d="M14.8 21.4l4.6-9.6 3.4 1.7"/><g fill="currentColor" stroke="none"><circle cx="5" cy="12" r=".8"/><circle cx="5" cy="17.5" r=".8"/></g>"#
        }
        // An old studio microphone on its stand: Where the watch is heard. Drawn in brass, like the watch.
        Icon::Microphone => {
            r#"<rect x="8.5" y="2.5" width="7" height="11" rx="3.5"/><path d="M8.5 6.5h2.2M8.5 9.5h2.2M13.3 6.5h2.2M13.3 9.5h2.2"/><path d="M5.5 10.5a6.5 6.5 0 0 0 13 0"/><path d="M12 17v4M8 21.5h8"/>"#
        }
        // A gear: The works behind the dial, set once and left to run.
        Icon::Settings => {
            r#"<circle cx="12" cy="12" r="6.5"/><circle cx="12" cy="12" r="2.4"/><path stroke-width="2.6" d="M18.5 12h2.6M16.6 16.6l1.8 1.8M12 18.5v2.6M7.4 16.6l-1.8 1.8M5.5 12H2.9M7.4 7.4L5.6 5.6M12 5.5V2.9M16.6 7.4l1.8-1.8"/>"#
        }
        // A play mark: Listen.
        Icon::Listen => r#"<path fill="currentColor" d="M7.5 4.8L19 12 7.5 19.2z"/>"#,
        // A square: Stop.
        Icon::Stop => r#"<rect x="6" y="6" width="12" height="12" rx="2" fill="currentColor"/>"#,
        // A floppy disk, its body, label and shutter: Save.
        Icon::Save => {
            r#"<path d="M5 4h11l3 3v13H5z"/><path d="M8 4v5h7V4"/><path d="M8 20v-6h8v6"/>"#
        }
        // Headphones: a headband arc and two ear cups, to hear the
        // microphone as a bench timegrapher's headphones do (#2236).
        Icon::Headphones => {
            r#"<path d="M4 15v-3a8 8 0 0 1 16 0v3"/><rect x="3" y="14" width="4.5" height="7" rx="1.5"/><rect x="16.5" y="14" width="4.5" height="7" rx="1.5"/>"#
        }
        // A pencil, its point down to the left: a name you can change
        // (#3258).
        Icon::Pencil => r#"<path d="M16.5 3.5l4 4L8 20H4v-4z"/><path d="M14 6l4 4"/>"#,
        // The positions, the watch head on a timegrapher's stand: lying,
        // tilted so its top shows, the crystal's dome and 12 o'clock's
        // mark for dial up, the case back's ring and the dome below for
        // dial down; standing, face-on, its 12 o'clock mark and crown
        // where they are. The crown is the solid block, bigger than the
        // 12's thin mark; no lugs.
        Icon::DialUp => {
            r#"<ellipse cx="12" cy="9.5" rx="8" ry="3.4"/><path d="M4 9.5v1.6a8 3.4 0 0 0 16 0V9.5"/><path d="M6.6 8.6a6 2.2 0 0 1 10.8 0" stroke-width="1.1"/><path d="M12 6.9v1.1"/><rect x="20.4" y="8.6" width="2.4" height="3.2" rx=".7" fill="currentColor" stroke="none"/><path d="M8.5 15.2L9.5 17.4H14.5L15.5 15.2"/><path d="M12 17.4V21M7.5 21.5H16.5"/>"#
        }
        Icon::DialDown => {
            r#"<ellipse cx="12" cy="8.5" rx="8" ry="3.4"/><path d="M4 8.5v1.6a8 3.4 0 0 0 16 0V8.5"/><ellipse cx="12" cy="8.5" rx="4.6" ry="1.8" stroke-width="1.1"/><path d="M7 12.6Q12 16.4 17 12.6" stroke-width="1.1"/><rect x="1.2" y="7.6" width="2.4" height="3.2" rx=".7" fill="currentColor" stroke="none"/><path d="M8.5 16.2L9.5 18H14.5L15.5 16.2"/><path d="M12 18V21M7.5 21.5H16.5"/>"#
        }
        Icon::CrownUp => {
            r#"<circle cx="12" cy="8.4" r="5.2"/><path d="M8 8.4L9.6 8.4"/><rect x="10.2" y="0.7" width="3.6" height="2" rx=".7" fill="currentColor" stroke="none"/><path d="M8.8 17.6L9.6 19H14.4L15.2 17.6"/><path d="M12 19V21M7.5 21.5H16.5"/>"#
        }
        Icon::CrownDown => {
            r#"<circle cx="12" cy="8.4" r="5.2"/><path d="M16 8.4L14.4 8.4"/><rect x="10.2" y="14.1" width="3.6" height="2" rx=".7" fill="currentColor" stroke="none"/><path d="M8.8 17.6L9.6 19H14.4L15.2 17.6"/><path d="M12 19V21M7.5 21.5H16.5"/>"#
        }
        Icon::CrownLeft => {
            r#"<circle cx="12" cy="8.4" r="5.2"/><path d="M12 12.4L12 10.8"/><rect x="4.3" y="6.6" width="2" height="3.6" rx=".7" fill="currentColor" stroke="none"/><path d="M8.8 17.6L9.6 19H14.4L15.2 17.6"/><path d="M12 19V21M7.5 21.5H16.5"/>"#
        }
        Icon::CrownRight => {
            r#"<circle cx="12" cy="8.4" r="5.2"/><path d="M12 4.4L12 6"/><rect x="17.7" y="6.6" width="2" height="3.6" rx=".7" fill="currentColor" stroke="none"/><path d="M8.8 17.6L9.6 19H14.4L15.2 17.6"/><path d="M12 19V21M7.5 21.5H16.5"/>"#
        }
        // An arrow rising out of an open-topped box: Export, as Share is
        // drawn on a Mac.
        Icon::Export => {
            r#"<path d="M9 9.5H6v11.5h12V9.5h-3"/><path d="M12 15V2.8M8.3 6.5L12 2.8l3.7 3.7"/>"#
        }
        // A bucket the beats are gathered into: Average Over, each reading
        // what one bucket of time holds.
        Icon::Bucket => {
            r#"<path d="M4.5 8.5h15l-1.8 12h-11.4z"/><path d="M5.5 8.5a6.5 6.5 0 0 1 13 0" stroke-width="1.3"/><g fill="currentColor" stroke="none"><circle cx="9.5" cy="13" r="1.2"/><circle cx="13.5" cy="12.5" r="1.2"/><circle cx="11.5" cy="16.5" r="1.2"/></g>"#
        }
        // A train wheel: thin rim, 30 fine teeth, five crossings and a
        // hub: the calibre's wheels, each turning in its own period.
        Icon::Wheel => {
            r#"<circle cx="12" cy="12" r="8.6"/><path stroke-width="1" d="M20.60 12.00L22.60 12.00M20.41 13.79L22.37 14.20M19.86 15.50L21.68 16.31M18.96 17.05L20.58 18.23M17.75 18.39L19.09 19.88M16.30 19.45L17.30 21.18M14.66 20.18L15.28 22.08M12.90 20.55L13.11 22.54M11.10 20.55L10.89 22.54M9.34 20.18L8.72 22.08M7.70 19.45L6.70 21.18M6.25 18.39L4.91 19.88M5.04 17.05L3.42 18.23M4.14 15.50L2.32 16.31M3.59 13.79L1.63 14.20M3.40 12.00L1.40 12.00M3.59 10.21L1.63 9.80M4.14 8.50L2.32 7.69M5.04 6.95L3.42 5.77M6.25 5.61L4.91 4.12M7.70 4.55L6.70 2.82M9.34 3.82L8.72 1.92M11.10 3.45L10.89 1.46M12.90 3.45L13.11 1.46M14.66 3.82L15.28 1.92M16.30 4.55L17.30 2.82M17.75 5.61L19.09 4.12M18.96 6.95L20.58 5.77M19.86 8.50L21.68 7.69M20.41 10.21L22.37 9.80"/><path d="M12.00 9.80L12.00 3.40M14.09 11.32L20.18 9.34M13.29 13.78L17.05 18.96M10.71 13.78L6.95 18.96M9.91 11.32L3.82 9.34"/><circle cx="12" cy="12" r="2.2"/>"#
        }
        // One wheel tooth going in between two pinion leaves: Mesh, where a
        // wheel drives a pinion (Peter's pick, A, on #1764).
        Icon::Mesh => timegrapher_core::icons::MESH,
        // Two sheets, one over the other: Copy.
        Icon::Copy => {
            r#"<rect x="8.5" y="8.5" width="12" height="12.5" rx="2"/><path d="M15.5 8.5V5a2 2 0 0 0-2-2H5.5a2 2 0 0 0-2 2v9.5a2 2 0 0 0 2 2h3"/>"#
        }
        // A table with an arrow down: A table saved for a spreadsheet.
        Icon::SaveTable => {
            r#"<rect x="2.5" y="3" width="12.5" height="12.5" rx="1.5"/><path d="M2.5 7.2h12.5M2.5 11.3h12.5M6.7 3v12.5M10.8 3v12.5" stroke-width="1.1"/><path d="M19 10.5V21M15.8 17.8L19 21l3.2-3.2"/>"#
        }
        // Vernier calipers: How wide the strip is.
        Icon::Calipers => {
            r#"<rect x="2.5" y="4" width="19" height="4" rx="1"/><path d="M5 8v11.5l3-3V8"/><path d="M14.5 8v8.5l3 3V8"/><path d="M11 5.4v1.2M13 5.4v1.2M15 5.4v1.2M17 5.4v1.2M19 5.4v1.2" stroke-width="0.9"/>"#
        }
        // A tape measure: How much time the strip covers.
        Icon::Tape => {
            r#"<circle cx="9" cy="10.5" r="6.5"/><circle cx="9" cy="10.5" r="2"/><path d="M9 17h13v3H9"/><path d="M13 17v1.4M16 17v1.4M19 17v1.4" stroke-width="1"/>"#
        }
        // Dots with a line through them: The rate line over the beats it was fitted to.
        Icon::RateLine => {
            r#"<g fill="currentColor" stroke="none"><circle cx="5" cy="16.5" r="1.4"/><circle cx="8.5" cy="14.5" r="1.4"/><circle cx="12.5" cy="12" r="1.4"/><circle cx="15.5" cy="8.5" r="1.4"/><circle cx="19.5" cy="7" r="1.4"/></g><path d="M3 19.5L21 4.5"/>"#
        }
        // Railway tracks: Parallel lines all the way.
        Icon::Rails => {
            r#"<path d="M8.5 3L4.5 21M15.5 3l4 18"/><path d="M7.6 6.5h8.8M6.7 10.5h10.6M5.8 14.5h12.4M4.9 18.5h14.2" stroke-width="1.3"/>"#
        }
        // Two arrows meeting on a dashed line: Bring the beats to the centre line.
        Icon::Truing => {
            r#"<path d="M3 12h18" stroke-dasharray="2.2 2.2"/><path d="M12 2.5v6.5M9 6.5l3 3 3-3"/><path d="M12 21.5V15M9 17.5l3-3 3 3"/>"#
        }
        // A pushpin on the dashed line: Keep the beats pinned to the centre line.
        Icon::AutoCentre => {
            r#"<path d="M8.5 2.5h7M10 2.5v5.5l-3 3h10l-3-3V2.5"/><path d="M12 11v6.5"/><path d="M3 19.5h18" stroke-dasharray="2.2 2.2"/>"#
        }
        // Scissors: Cut a stretch out of the readings (the beats stay, hatched).
        Icon::Masks => {
            r#"<circle cx="6" cy="6.5" r="3"/><circle cx="6" cy="17.5" r="3"/><path d="M8.6 8L20 18.5M8.6 16L20 5.5"/>"#
        }
        // An arrow down: Time running down the strip.
        Icon::ArrowDown => r#"<path d="M12 4v15M6 13l6 6 6-6"/>"#,
        // An arrow right: Time running across the strip.
        Icon::ArrowRight => r#"<path d="M4 12h15M13 6l6 6-6 6"/>"#,
        // Two bars, one above the other: Tick above tock.
        Icon::Stacked => {
            r#"<rect x="4" y="4" width="16" height="7" rx="1.5"/><rect x="4" y="13" width="16" height="7" rx="1.5"/>"#
        }
        // Two bars side by side: Tick beside tock.
        Icon::Beside => {
            r#"<rect x="3" y="5" width="8" height="14" rx="1.5"/><rect x="13" y="5" width="8" height="14" rx="1.5"/>"#
        }
        // "dB" in bold strokes: The level in decibels.
        Icon::Db => {
            r#"<g stroke-width="2.3"><circle cx="6.6" cy="14.6" r="3.4"/><path d="M10 5.5v12.6"/><path d="M13.6 5.8v12.4h4.2a3.1 3.1 0 0 0 0-6.2h-4.2M13.6 12h3.6a3.1 3.1 0 0 0 0-6.2h-3.6"/></g>"#
        }
        // A pallet fork: The unlock and the drop come from the pallets.
        Icon::PalletFork => {
            r#"<path d="M12 21.5V12"/><path d="M12 12L5.5 6M12 12l6.5-6"/><path d="M3.8 7.6l3.4-3.2M16.8 4.4l3.4 3.2" stroke-width="2.6"/><path d="M9.8 21.5h4.4"/><circle cx="12" cy="14.5" r="1.2" fill="currentColor"/>"#
        }
        // One clock: Tick and tock timed on the same clock.
        Icon::OneClock => {
            r#"<circle cx="12" cy="12" r="8"/><path d="M12 12V7.5M12 12l3 2"/><path d="M12 4v1.4M20 12h-1.4M12 20v-1.4M4 12h1.4" stroke-width="1.2"/>"#
        }
        // Two clocks: Each side timed from its own drop.
        Icon::TwoClocks => {
            r#"<circle cx="8" cy="9.5" r="5.5"/><path d="M8 9.5V6.5M8 9.5l2 1.2"/><circle cx="16.5" cy="15" r="5.5"/><path d="M16.5 15v-3M16.5 15l2 1.2"/>"#
        }
        // Three notes: The three sounds of a beat.
        Icon::Notes => {
            r#"<g fill="currentColor"><ellipse cx="4.5" cy="18.5" rx="2" ry="1.5"/><ellipse cx="11.5" cy="16.5" rx="2" ry="1.5"/><ellipse cx="18.5" cy="14.5" rx="2" ry="1.5"/></g><path d="M6.5 18.5V7M13.5 16.5V5M20.5 14.5V3"/><path d="M6.5 7l7-2 7-2"/>"#
        }
        // An oscilloscope's trace: How much time each trace covers.
        Icon::Trace => {
            r#"<rect x="2.5" y="4" width="19" height="16" rx="2"/><path d="M4.5 12h3l1.5-4 2 8 2-6 1.5 3 1-1h4" stroke-width="1.4"/>"#
        }
        // A drum and its sticks: One beat at the watch's own rate. The metronome is Isochronism's.
        Icon::Drum => {
            r#"<ellipse cx="12" cy="13" rx="8" ry="3"/><path d="M4 13v5c0 1.7 3.6 3 8 3s8-1.3 8-3v-5"/><path d="M7.5 15.8v3.4M12 16v4M16.5 15.8v3.4" stroke-width="1.2"/><path d="M5 3l6 8.5M19 3l-6 8.5"/><circle cx="5" cy="3" r="1" fill="currentColor"/><circle cx="19" cy="3" r="1" fill="currentColor"/>"#
        }
        // Traces stacked: How many beats are drawn over each other.
        Icon::Traces => {
            r#"<path d="M2.5 6h4.5l1.5-3 2 6 2-4 1 2h8M2.5 12.5h4.5l1.5-3 2 6 2-4 1 2h8M2.5 19h4.5l1.5-3 2 6 2-4 1 2h8" stroke-width="1.3"/>"#
        }
        // A stopwatch: Time measured.
        Icon::Stopwatch => {
            r#"<circle cx="12" cy="13.5" r="7.5"/><path d="M12 13.5V9M10 2.5h4M12 2.5V6M18 6.5l1.5-1.5"/>"#
        }
        // A push pin, head up: Keep the readings' cards open.
        Icon::Pin => r#"<path d="M8.5 3h7M10 3v6.5L6.5 14h11L14 9.5V3M12 14v7.5"/>"#,
        // Two wheels in mesh: The calibre's wheel periods.
        Icon::Gears => {
            r#"<circle cx="8.5" cy="9.5" r="4.5"/><circle cx="8.5" cy="9.5" r="1.2"/><circle cx="16.5" cy="16.5" r="3.2"/><circle cx="16.5" cy="16.5" r="1"/><path d="M13 9.5h1.9M11.7 12.7l1.3 1.3M8.5 14v1.9M5.3 12.7L4 14M4 9.5H2.1M5.3 6.3L4 5M8.5 5V3.1M11.7 6.3L13 5M19.3 18l1.5.8M16.6 19.7v1.7M13.8 18.2l-1.5.8M16.4 13.3v-1.7M19.2 14.8l1.5-.8" stroke-width="1.5"/>"#
        }
        // A whole roll of paper: The whole session.
        Icon::Roll => {
            r#"<ellipse cx="7" cy="9" rx="3" ry="5"/><ellipse cx="7" cy="9" rx="1" ry="1.8"/><path d="M7 4h11a3 5 0 0 1 0 10"/><path d="M18 14v7H8.5"/>"#
        }
        // A straight line on graph paper: Probability paper.
        Icon::ProbLine => {
            r#"<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M9 3v18M15 3v18M3 9h18M3 15h18" stroke-width="0.8"/><path d="M5.5 18.5l13-13"/>"#
        }
        // An S: The cumulative share.
        Icon::SCurve => {
            r#"<path d="M3.5 20.5h17M3.5 20.5V3.5" stroke-width="1.2"/><path d="M5 18.5C9.5 18.5 9.5 6 13 6s4.5-.5 7.5-.5"/>"#
        }
        // A 2 s badge: Two-second pieces.
        Icon::TwoSeconds => {
            r#"<rect x="2.5" y="5.5" width="19" height="13" rx="3"/><path d="M6.5 10a2 2 0 0 1 4 0c0 1.5-4 2.8-4 5h4"/><path d="M17.2 10.4c-.5-.9-3.4-1-3.4.6 0 1.6 3.6 1.1 3.6 2.6 0 1.6-3 1.6-3.8.6"/>"#
        }
        // A mainspring barrel with an arrow in: The results from just after winding, loaded.
        Icon::BarrelIn => {
            r#"<circle cx="14" cy="12" r="7.5"/><path d="M14 12a1.5 1.5 0 1 1 1.5 1.5 3 3 0 1 1-3-3 4.5 4.5 0 1 1 4.5 4.5" stroke-width="1.2"/><path d="M1.5 12h6M4.5 9l3 3-3 3"/>"#
        }
        // A mainspring barrel marked 24: Kept for the test 24 hours later.
        Icon::Barrel24 => {
            r#"<circle cx="12" cy="12" r="9"/><path d="M6.8 10a2 2 0 0 1 4 0c0 1.5-4 2.8-4 5h4"/><path d="M16.2 8.5l-3.4 4.6h5M16.2 8.5V15"/>"#
        }
        // A mainspring barrel with an arrow out: Let down (#2672).
        Icon::BarrelOut => {
            r#"<circle cx="10" cy="12" r="7.5"/><path d="M10 12a1.5 1.5 0 1 1 1.5 1.5 3 3 0 1 1-3-3 4.5 4.5 0 1 1 4.5 4.5" stroke-width="1.2"/><path d="M17.5 12h5M19.5 9l3 3-3 3"/>"#
        }
        // An hourglass: Time left to settle.
        Icon::Hourglass => {
            r#"<path d="M5.5 2.5h13M5.5 21.5h13"/><path d="M7.5 2.5c0 5 4 6.4 4 9.5s-4 4.5-4 9.5M16.5 2.5c0 5-4 6.4-4 9.5s4 4.5 4 9.5"/><path d="M8.4 21.4c1.8 0 2.2-3.6 3.6-3.6s1.8 3.6 3.6 3.6z" fill="currentColor"/>"#
        }
        // A sound wave: The sound kept.
        Icon::Wave => r#"<path d="M2 12h2l1.5-5 2 10 2-14 2 18 2-14 2 10 1.5-5H22"/>"#,
        // A sheet of figures: The analysis only.
        Icon::Sheet => {
            r#"<path d="M6 2.5h8.5l4 4v15H6z"/><path d="M14.5 2.5v4h4"/><path d="M8.5 11h7M8.5 14.5h7M8.5 18h4.5" stroke-width="1.3"/>"#
        }
        // A magnifying glass: Search.
        Icon::Search => r#"<circle cx="10.5" cy="10.5" r="6.5"/><path d="M15.2 15.2L21 21"/>"#,
        // Arrows up and down: The order of the list.
        Icon::Sort => r#"<path d="M8 4v16M4.5 7.5L8 4l3.5 3.5M16 20V4M12.5 16.5L16 20l3.5-3.5"/>"#,
        // A watch box with its lid shut: Put away.
        Icon::WatchBox => {
            r#"<rect x="3" y="9" width="18" height="11" rx="1.5"/><path d="M2.5 9h19L20 5H4z"/><path d="M10 13h4"/>"#
        }
        // A wristwatch and a plus: Add a watch.
        Icon::NewWatch => {
            r#"<path d="M6.6 7.4l.6-3.9h4.6l.6 3.9M6.6 16.6l.6 3.9h4.6l.6-3.9"/><circle cx="9.5" cy="12" r="4.8"/><path d="M9.5 12V9.6"/><path d="M19.5 8v8M15.5 12h8"/>"#
        }
        // A back chevron: Back to the list.
        Icon::Back => r#"<path d="M15 4l-8 8 8 8"/>"#,
        // Dots on a curve that dips and rises: Isochronism the classic way.
        Icon::IsoCurve => {
            r#"<path d="M3.5 20.5h17M3.5 20.5V3.5" stroke-width="1.2"/><path d="M6 7c3 10 9 10 13 3"/><circle cx="6.6" cy="9" r="1.1" fill="currentColor"/><circle cx="12.2" cy="14.4" r="1.1" fill="currentColor"/><circle cx="17.6" cy="11.6" r="1.1" fill="currentColor"/>"#
        }
        // Dots joined in time order: The walk through the run-down.
        Icon::IsoWalk => {
            r#"<path d="M3.5 20.5h17M3.5 20.5V3.5" stroke-width="1.2"/><path d="M19 5l-4 6-3-1-3 6-3 1" stroke-width="0.8"/><circle cx="19" cy="5" r="1.1" fill="currentColor"/><circle cx="15" cy="11" r="1.1" fill="currentColor"/><circle cx="12" cy="10" r="1.1" fill="currentColor"/><circle cx="9" cy="16" r="1.1" fill="currentColor"/><circle cx="6" cy="17" r="1.1" fill="currentColor"/>"#
        }
        // A sheet with a rising trace that runs off its right edge and
        // carries on from the left: Still paper, the pen wrapping every
        // Length.
        Icon::StillPaper => {
            r#"<rect x="3.5" y="3.5" width="17" height="17" rx="1.5"/><path d="M7 17L20.5 12M3.5 12L12 8.85" stroke-width="1.4"/><circle cx="12" cy="8.85" r="1.2" fill="currentColor"/>"#
        }
        // A clock face over a ticked line: the time axis with the time of
        // day under it.
        Icon::TimeOfDay => {
            r#"<circle cx="12" cy="9" r="6"/><path d="M12 9V5.5M12 9l2.5 1.5"/><path d="M3 20h18M6 18v4M12 18v4M18 18v4" stroke-width="1.2"/>"#
        }
        // A watchmaker's screwdriver: Change the watch's details.
        Icon::Screwdriver => {
            r#"<path d="M15 2.5l6.5 6.5-3 3L12 5.5z"/><path d="M13.5 10.5L5 19"/><path d="M5 19l-2 2"/>"#
        }
        // A camera and a plus: Add photos.
        Icon::NewPhoto => {
            r#"<rect x="2.5" y="8" width="15" height="11" rx="2"/><path d="M6.5 8l1.5-2.5h4L13.5 8"/><circle cx="10" cy="13.5" r="3"/><path d="M20.5 2v6M17.5 5h6"/>"#
        }
        // A spreadsheet's funnel: Show only the values ticked in a column.
        Icon::Funnel => r#"<path d="M3.5 4.5h17l-6.5 8v6.5l-4-2v-4.5z"/>"#,
        // Arrows out to two edges: the whole take fits between them.
        Icon::Fit => r#"<path d="M3 5v14M21 5v14M7 12h10M10 9l-3 3 3 3M14 9l3 3-3 3"/>"#,
        // A highlighter over the stroke it laid down: The Position Brush
        // paints a stretch of the strip as one position.
        Icon::Highlighter => {
            r#"<path d="M15 3l6 6-8.5 8.5-6-6z"/><path d="M6.5 11.5L5 16l3 3 4.5-1.5"/><path d="M3 21.5h9" stroke-width="2.6"/>"#
        }
        // A station's icon (#3225), in its colour, with no stand paired
        // (Hugh 205): a grey cradle mic, its slot for the watch, the clamp
        // under it and its cable.
        Icon::Cradle => {
            r#"<rect x="6" y="3" width="12" height="18" rx="2.2"/><rect x="10.5" y="5.5" width="3" height="7" rx="1"/><path d="M8.8 15v1.5a1.2 1.2 0 0 0 1.2 1.2h4a1.2 1.2 0 0 0 1.2-1.2V15"/><path d="M10 3c0-1.3-1.4-1.9-3.2-1.5"/>"#
        }
        // A mic stand with the servo upgrade: two servos where the arm was.
        Icon::ServoStand => {
            r#"<path d="M4 21h16"/><path d="M18 21V8"/><rect x="15.5" y="2.5" width="5" height="5.5" rx="1.2" fill="currentColor" stroke="none"/><path d="M15.5 5.2h-2"/><rect x="8.5" y="2.5" width="5" height="5.5" rx="1.2" fill="currentColor" stroke="none"/><circle cx="11" cy="13.5" r="4.8"/><path d="M11 13.5v-2.4M11 13.5l1.7 1.1"/>"#
        }
        // Lines of words over a picture: the Stand pane's Details on its
        // drawing (Hugh 212 on #3510).
        Icon::OnDrawing => {
            r#"<rect x="2.5" y="3.5" width="19" height="17" rx="2"/><path d="M6 11.2h7M6 14.2h5M6 17.2h7"/><circle cx="16.8" cy="8.2" r="1.7"/>"#
        }
        // A level line with an arrow leaving it: the hours far off the rest
        // go off the scale.
        Icon::HideOutliers => r#"<path d="M3 15h9V6M9 8.5L12 5l3 3.5M16 15h5M3 20h18"/>"#,
        // The standard "i" in a circle: Info, the findings in full.
        Icon::Info => timegrapher_core::icons::INFO,
    }
}

/// The line width the drawings were designed with, in grid units.
const WIDTH: f32 = timegrapher_core::icons::WIDTH;

/// One run of line in a drawing, in grid units.
#[derive(Debug, Clone, PartialEq)]
struct Part {
    points: Vec<Pos2>,
    closed: bool,
    fill: bool,
    stroke: Option<f32>,
    dash: Option<(f32, f32)>,
}

/// Draw `icon` in the square `r`, in colour `c`.
pub fn draw(painter: &egui::Painter, r: Rect, icon: Icon, c: Color32) {
    let scale = r.width().min(r.height()) / 24.0;
    let at = |p: Pos2| r.left_top() + p.to_vec2() * scale;
    for part in parts(icon) {
        let pts: Vec<Pos2> = part.points.iter().map(|&p| at(p)).collect();
        if part.fill && pts.len() >= 3 {
            painter.add(fill(&pts, c));
        }
        let Some(w) = part.stroke else { continue };
        let stroke = Stroke::new(w * scale, c);
        let runs = match part.dash {
            Some((on, off)) => dashes(&pts, part.closed, on * scale, off * scale),
            None => vec![pts.clone()],
        };
        for run in runs {
            if run.len() < 2 {
                continue;
            }
            if part.closed && part.dash.is_none() {
                painter.add(Shape::closed_line(run, stroke));
            } else {
                // Round ends, as the drawings have.
                for &end in [run[0], run[run.len() - 1]].iter() {
                    painter.circle_filled(end, stroke.width / 2.0, c);
                }
                painter.add(Shape::line(run, stroke));
            }
        }
    }
}

/// The parts of `icon`, read from its drawing the first time it is asked for.
fn parts(icon: Icon) -> &'static [Part] {
    static PARTS: OnceLock<Vec<Vec<Part>>> = OnceLock::new();
    let all = PARTS.get_or_init(|| ALL.iter().map(|&i| parse(drawing(i))).collect());
    ALL.iter()
        .position(|&i| i == icon)
        .map(|n| all[n].as_slice())
        .unwrap_or(&[])
}

/// A filled outline, cut into triangles so a dent in it stays a dent.
fn fill(pts: &[Pos2], c: Color32) -> Shape {
    let mut mesh = epaint::Mesh::default();
    for &p in pts {
        mesh.colored_vertex(p, c);
    }
    for [a, b, t] in triangles(pts) {
        mesh.add_triangle(a, b, t);
    }
    Shape::mesh(mesh)
}

/// Ear clipping: the outline's corners in threes, each triangle inside it.
fn triangles(pts: &[Pos2]) -> Vec<[u32; 3]> {
    let cross = |o: Pos2, a: Pos2, b: Pos2| (a - o).x * (b - o).y - (a - o).y * (b - o).x;
    let area: f32 = (0..pts.len())
        .map(|i| cross(Pos2::ZERO, pts[i], pts[(i + 1) % pts.len()]))
        .sum();
    let turn = area.signum();
    let mut left: Vec<usize> = (0..pts.len()).collect();
    let mut out = Vec::new();
    while left.len() > 3 {
        let n = left.len();
        let ear = (0..n).find(|&i| {
            let (a, b, c) = (left[(i + n - 1) % n], left[i], left[(i + 1) % n]);
            let (pa, pb, pc) = (pts[a], pts[b], pts[c]);
            if cross(pa, pb, pc) * turn <= 0.0 {
                return false;
            }
            !left.iter().any(|&k| {
                k != a && k != b && k != c && {
                    let p = pts[k];
                    let (d1, d2, d3) = (cross(pa, pb, p), cross(pb, pc, p), cross(pc, pa, p));
                    d1 * turn >= 0.0 && d2 * turn >= 0.0 && d3 * turn >= 0.0
                }
            })
        });
        // A tangle with no ear left: take a corner anyway rather than stop.
        let i = ear.unwrap_or(0);
        out.push([
            left[(i + n - 1) % n] as u32,
            left[i] as u32,
            left[(i + 1) % n] as u32,
        ]);
        left.remove(i);
    }
    if left.len() == 3 {
        out.push([left[0] as u32, left[1] as u32, left[2] as u32]);
    }
    out
}

/// A line cut into dashes `on` long with gaps `off` long.
fn dashes(pts: &[Pos2], closed: bool, on: f32, off: f32) -> Vec<Vec<Pos2>> {
    let mut path = pts.to_vec();
    if closed && !pts.is_empty() {
        path.push(pts[0]);
    }
    let mut out = Vec::new();
    let mut run = vec![path[0]];
    let (mut drawing, mut left) = (true, on);
    for w in path.windows(2) {
        let (mut a, b) = (w[0], w[1]);
        let mut len = a.distance(b);
        while len > left {
            let p = a + (b - a) * (left / len);
            if drawing {
                run.push(p);
                out.push(std::mem::take(&mut run));
            } else {
                run = vec![p];
            }
            len -= left;
            a = p;
            drawing = !drawing;
            left = if drawing { on } else { off };
        }
        left -= len;
        if drawing {
            run.push(b);
        }
    }
    if drawing && run.len() > 1 {
        out.push(run);
    }
    out
}

/// How a part is painted, as set on it or on the group around it.
#[derive(Clone, Copy)]
struct Paint {
    fill: bool,
    stroke: bool,
    width: f32,
    dash: Option<(f32, f32)>,
}

/// Read a drawing's elements into parts.
fn parse(svg: &str) -> Vec<Part> {
    let mut out = Vec::new();
    let mut groups = vec![Paint {
        fill: false,
        stroke: true,
        width: WIDTH,
        dash: None,
    }];
    let mut rest = svg;
    while let Some(start) = rest.find('<') {
        let end = rest[start..].find('>').map_or(rest.len(), |e| start + e);
        let tag = rest[start + 1..end].trim_end_matches('/').trim();
        rest = &rest[(end + 1).min(rest.len())..];
        if tag.starts_with('/') {
            if groups.len() > 1 {
                groups.pop();
            }
            continue;
        }
        let (name, attrs) = tag.split_once(' ').unwrap_or((tag, ""));
        let attr = |key: &str| attribute(attrs, key);
        let num = |key: &str| attr(key).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
        let outer = *groups.last().unwrap_or(&groups[0]);
        let paint = Paint {
            fill: attr("fill").map_or(outer.fill, |v| v != "none"),
            stroke: attr("stroke").map_or(outer.stroke, |v| v != "none"),
            width: attr("stroke-width")
                .and_then(|v| v.parse().ok())
                .unwrap_or(outer.width),
            dash: attr("stroke-dasharray")
                .map(|v| {
                    let n = numbers(v);
                    (
                        n.first().copied().unwrap_or(1.0),
                        n.get(1).copied().unwrap_or(1.0),
                    )
                })
                .or(outer.dash),
        };
        let shapes: Vec<(Vec<Pos2>, bool)> = match name {
            "g" => {
                if !tag.ends_with('/') {
                    groups.push(paint);
                }
                continue;
            }
            "path" => path(attr("d").unwrap_or("")),
            "circle" => vec![(ellipse(num("cx"), num("cy"), num("r"), num("r")), true)],
            "ellipse" => vec![(ellipse(num("cx"), num("cy"), num("rx"), num("ry")), true)],
            "rect" => vec![(
                rounded(num("x"), num("y"), num("width"), num("height"), num("rx")),
                true,
            )],
            _ => continue,
        };
        for (points, closed) in shapes {
            out.push(Part {
                points,
                closed,
                fill: paint.fill,
                stroke: paint.stroke.then_some(paint.width),
                dash: paint.dash,
            });
        }
    }
    out
}

fn attribute<'a>(attrs: &'a str, key: &str) -> Option<&'a str> {
    let mut rest = attrs;
    while let Some(i) = rest.find('=') {
        let name = rest[..i].trim();
        let after = rest[i + 1..].trim_start().strip_prefix('"')?;
        let close = after.find('"')?;
        if name == key {
            return Some(&after[..close]);
        }
        rest = &after[close + 1..];
    }
    None
}

/// The numbers in a list like `1.6-2.2.4 .9`, where a sign or a second
/// point starts the next one.
fn numbers(s: &str) -> Vec<f32> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut Vec<f32>| {
        if let Ok(v) = cur.parse() {
            out.push(v);
        }
        cur.clear();
    };
    for ch in s.chars() {
        match ch {
            '-' if !cur.is_empty() && !cur.ends_with('e') => {
                flush(&mut cur, &mut out);
                cur.push(ch);
            }
            '.' if cur.contains('.') => {
                flush(&mut cur, &mut out);
                cur.push(ch);
            }
            '0'..='9' | '.' | '-' | 'e' => cur.push(ch),
            _ => flush(&mut cur, &mut out),
        }
    }
    flush(&mut cur, &mut out);
    out
}

/// Points around an ellipse.
fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<Pos2> {
    let n = 40;
    (0..n)
        .map(|i| {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            Pos2::new(cx + rx * a.cos(), cy + ry * a.sin())
        })
        .collect()
}

/// Points around a rectangle with round corners of radius `r`.
fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Vec<Pos2> {
    let r = r.min(w / 2.0).min(h / 2.0);
    let corners = [
        (x + w - r, y + r, -90.0_f32),
        (x + w - r, y + h - r, 0.0),
        (x + r, y + h - r, 90.0),
        (x + r, y + r, 180.0),
    ];
    let mut out = Vec::new();
    for (cx, cy, from) in corners {
        for i in 0..=6 {
            let a = (from + 90.0 * i as f32 / 6.0).to_radians();
            out.push(Pos2::new(cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    out.dedup();
    out
}

/// The runs of a path's `d`, each with whether it was closed.
fn path(d: &str) -> Vec<(Vec<Pos2>, bool)> {
    let cmds = commands(d);

    let mut out = Vec::new();
    let mut run: Vec<Pos2> = Vec::new();
    let mut cur = Pos2::ZERO;
    let mut begin = Pos2::ZERO;
    // The last control point, for S and smooth curves.
    let mut last_ctrl: Option<Pos2> = None;
    let finish = |run: &mut Vec<Pos2>, out: &mut Vec<(Vec<Pos2>, bool)>, closed: bool| {
        if run.len() > 1 {
            out.push((std::mem::take(run), closed));
        } else {
            run.clear();
        }
    };
    for (cmd, n) in cmds {
        let rel = cmd.is_ascii_lowercase();
        let base = |cur: Pos2| if rel { cur.to_vec2() } else { egui::Vec2::ZERO };
        let mut ctrl = None;
        match cmd.to_ascii_uppercase() {
            'M' => {
                finish(&mut run, &mut out, false);
                for (k, xy) in n.as_chunks::<2>().0.iter().enumerate() {
                    cur = Pos2::new(xy[0], xy[1]) + base(cur);
                    if k == 0 {
                        begin = cur;
                    }
                    run.push(cur);
                }
            }
            'L' => {
                for xy in n.as_chunks::<2>().0 {
                    cur = Pos2::new(xy[0], xy[1]) + base(cur);
                    run.push(cur);
                }
            }
            'H' => {
                for &x in &n {
                    cur.x = x + if rel { cur.x } else { 0.0 };
                    run.push(cur);
                }
            }
            'V' => {
                for &y in &n {
                    cur.y = y + if rel { cur.y } else { 0.0 };
                    run.push(cur);
                }
            }
            'C' | 'S' => {
                let k = if cmd.eq_ignore_ascii_case(&'C') { 6 } else { 4 };
                for v in n.chunks_exact(k) {
                    let b = base(cur);
                    let (c1, c2, to) = if k == 6 {
                        (
                            Pos2::new(v[0], v[1]) + b,
                            Pos2::new(v[2], v[3]) + b,
                            Pos2::new(v[4], v[5]) + b,
                        )
                    } else {
                        let c1 = last_ctrl.map_or(cur, |c| cur + (cur - c));
                        (c1, Pos2::new(v[0], v[1]) + b, Pos2::new(v[2], v[3]) + b)
                    };
                    run.extend(cubic(cur, c1, c2, to));
                    cur = to;
                    last_ctrl = Some(c2);
                }
                ctrl = last_ctrl;
            }
            'Q' => {
                for v in n.as_chunks::<4>().0 {
                    let b = base(cur);
                    let (c, to) = (Pos2::new(v[0], v[1]) + b, Pos2::new(v[2], v[3]) + b);
                    run.extend(quadratic(cur, c, to));
                    cur = to;
                }
            }
            'A' => {
                for v in n.as_chunks::<7>().0 {
                    let to = Pos2::new(v[5], v[6]) + base(cur);
                    run.extend(arc(cur, to, v[0], v[1], v[2], v[3] != 0.0, v[4] != 0.0));
                    cur = to;
                }
            }
            'Z' => {
                cur = begin;
                finish(&mut run, &mut out, true);
                run.push(cur);
            }
            _ => {}
        }
        last_ctrl = ctrl;
    }
    finish(&mut run, &mut out, false);
    out
}

/// A path's `d` split into its commands, each with its numbers.
fn commands(d: &str) -> Vec<(char, Vec<f32>)> {
    let mut cmds: Vec<(char, Vec<f32>)> = Vec::new();
    let mut start = None;
    for (i, ch) in d.char_indices() {
        if ch.is_ascii_alphabetic() && ch != 'e' {
            if let Some((c, s)) = start {
                cmds.push((c, numbers(&d[s..i])));
            }
            start = Some((ch, i + 1));
        }
    }
    if let Some((c, s)) = start {
        cmds.push((c, numbers(&d[s..])));
    }
    cmds
}

/// Twelve points along the cubic Bézier from `from` through `c1` and
/// `c2` to `to`, `to` included.
fn cubic(from: Pos2, c1: Pos2, c2: Pos2, to: Pos2) -> impl Iterator<Item = Pos2> {
    (1..=12).map(move |i| {
        let t = i as f32 / 12.0;
        let u = 1.0 - t;
        let p = from.to_vec2() * (u * u * u)
            + c1.to_vec2() * (3.0 * u * u * t)
            + c2.to_vec2() * (3.0 * u * t * t)
            + to.to_vec2() * (t * t * t);
        p.to_pos2()
    })
}

/// Eight points along the quadratic Bézier from `from` through `c` to
/// `to`, `to` included.
fn quadratic(from: Pos2, c: Pos2, to: Pos2) -> impl Iterator<Item = Pos2> {
    (1..=8).map(move |i| {
        let t = i as f32 / 8.0;
        let u = 1.0 - t;
        let p = from.to_vec2() * (u * u) + c.to_vec2() * (2.0 * u * t) + to.to_vec2() * (t * t);
        p.to_pos2()
    })
}

/// Points along an SVG arc from `from` to `to`, `to` included.
fn arc(from: Pos2, to: Pos2, rx: f32, ry: f32, rot: f32, large: bool, sweep: bool) -> Vec<Pos2> {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx == 0.0 || ry == 0.0 || from == to {
        return vec![to];
    }
    let (sin, cos) = rot.to_radians().sin_cos();
    let h = (from - to) / 2.0;
    let x1 = cos * h.x + sin * h.y;
    let y1 = -sin * h.x + cos * h.y;
    let grow = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if grow > 1.0 {
        rx *= grow.sqrt();
        ry *= grow.sqrt();
    }
    let num = (rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1).max(0.0);
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut k = (num / den).sqrt();
    if large == sweep {
        k = -k;
    }
    let (cx1, cy1) = (k * rx * y1 / ry, -k * ry * x1 / rx);
    let mid = (from.to_vec2() + to.to_vec2()) / 2.0;
    let (cx, cy) = (cos * cx1 - sin * cy1 + mid.x, sin * cx1 + cos * cy1 + mid.y);
    let angle = |ux: f32, uy: f32| uy.atan2(ux);
    let a1 = angle((x1 - cx1) / rx, (y1 - cy1) / ry);
    let mut da = angle((-x1 - cx1) / rx, (-y1 - cy1) / ry) - a1;
    let tau = std::f32::consts::TAU;
    if sweep && da < 0.0 {
        da += tau;
    } else if !sweep && da > 0.0 {
        da -= tau;
    }
    let steps = ((da.abs() / tau) * 40.0).ceil().max(2.0) as usize;
    let mut out: Vec<Pos2> = (1..steps)
        .map(|i| {
            let a = a1 + da * i as f32 / steps as f32;
            let (x, y) = (rx * a.cos(), ry * a.sin());
            Pos2::new(cos * x - sin * y + cx, sin * x + cos * y + cy)
        })
        .collect();
    out.push(to);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_drawing_is_read_and_stays_on_its_grid() {
        for icon in ALL {
            let svg = drawing(icon);
            let parts = parts(icon);
            let elements = svg.matches("<path").count()
                + svg.matches("<circle").count()
                + svg.matches("<ellipse").count()
                + svg.matches("<rect").count();
            assert!(parts.len() >= elements, "{icon:?}: {} parts", parts.len());
            for p in parts {
                assert!(p.points.len() >= 2, "{icon:?}: a part with one point");
                for q in &p.points {
                    assert!(
                        (0.0..=24.0).contains(&q.x) && (0.0..=24.0).contains(&q.y),
                        "{icon:?}: {q:?} is off the grid"
                    );
                }
            }
        }
    }

    #[test]
    fn numbers_split_where_svg_runs_them_together() {
        assert_eq!(numbers("1.6-2.2.4 .9"), vec![1.6, -2.2, 0.4, 0.9]);
        assert_eq!(numbers("-.8-.3-1.6"), vec![-0.8, -0.3, -1.6]);
    }

    #[test]
    fn a_path_follows_its_commands() {
        let runs = path("M3 4h2v3H3zM10 10l1 1");
        assert_eq!(runs.len(), 2);
        let (square, closed) = &runs[0];
        assert!(closed);
        assert_eq!(
            square,
            &vec![
                Pos2::new(3.0, 4.0),
                Pos2::new(5.0, 4.0),
                Pos2::new(5.0, 7.0),
                Pos2::new(3.0, 7.0),
            ]
        );
        assert_eq!(
            runs[1],
            (vec![Pos2::new(10.0, 10.0), Pos2::new(11.0, 11.0)], false)
        );
    }

    #[test]
    fn a_half_circle_arc_bulges_the_right_way() {
        // The speedometer's dial: from left to right over the top.
        let pts = arc(
            Pos2::new(3.5, 17.0),
            Pos2::new(20.5, 17.0),
            8.5,
            8.5,
            0.0,
            false,
            true,
        );
        let top = pts.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        assert!((top - 8.5).abs() < 0.1, "top at {top}");
        assert_eq!(*pts.last().unwrap(), Pos2::new(20.5, 17.0));
    }

    #[test]
    fn a_dented_outline_is_filled_without_its_dent() {
        // An arrowhead pointing up, with a notch cut into its base.
        let pts = [
            Pos2::new(0.0, 0.0),
            Pos2::new(2.0, 1.0),
            Pos2::new(4.0, 0.0),
            Pos2::new(2.0, 4.0),
        ];
        let tris = triangles(&pts);
        assert_eq!(tris.len(), 2);
        let area: f32 = tris
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| pts[i as usize]);
                ((b - a).x * (c - a).y - (b - a).y * (c - a).x).abs() / 2.0
            })
            .sum();
        // The outline's own area: 8 for the triangle less 2 for the notch.
        assert!((area - 6.0).abs() < 1e-4, "area {area}");
    }

    #[test]
    fn dashes_keep_their_lengths() {
        let line = [Pos2::new(0.0, 0.0), Pos2::new(10.0, 0.0)];
        let runs = dashes(&line, false, 2.0, 2.0);
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[1], vec![Pos2::new(4.0, 0.0), Pos2::new(6.0, 0.0)]);
    }
}

/// How the watch lies on the Current Position card.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lying {
    /// Flat, dial up: the face in perspective, its side wall below.
    DialUp,
    /// Flat, dial down: the case back, crown on the left.
    DialDown,
    /// Standing, the hour at the top as its angle clockwise from 12,
    /// degrees: 90 for Crown Up (3H), 45 for 1H30.
    Top(f32),
}

/// The watch itself, no stand, filling the square `r`: the case in
/// `position_ink` with its crown at 3 in the dial's own frame, the numbers 12, 3,
/// 6 and 9 and the hour ticks in `position_ink`, the hands at 10:10 in `ink`.
/// Standing, the whole watch is turned so the hour named is at the top,
/// numbers and all, as the watch in the hand would be. Lying, it is
/// squashed to 60% with a side wall below in `card`; dial down shows
/// only the case back's fluted ring. Drawn on a 100 by 100 grid.
pub fn watch(
    painter: &egui::Painter,
    r: Rect,
    lying: Lying,
    position_ink: Color32,
    ink: Color32,
    card: Color32,
) {
    let k = r.width().min(r.height()) / 100.0;
    let origin = r.center() - egui::vec2(50.0, 50.0) * k;
    let turn = match lying {
        Lying::Top(deg) => -deg.to_radians(),
        _ => 0.0,
    };
    let flat = !matches!(lying, Lying::Top(_));
    let (sin, cos) = turn.sin_cos();
    // A point on the grid, turned about the centre or squashed flat.
    let at = |x: f32, y: f32| -> Pos2 {
        let (x, y) = if flat {
            (x, 20.0 + 0.6 * y)
        } else {
            let (dx, dy) = (x - 50.0, y - 50.0);
            (50.0 + dx * cos - dy * sin, 50.0 + dx * sin + dy * cos)
        };
        origin + egui::vec2(x, y) * k
    };
    let ring = |cx: f32, cy: f32, rad: f32, n: usize| -> Vec<Pos2> {
        (0..n)
            .map(|i| {
                let a = i as f32 / n as f32 * std::f32::consts::TAU;
                at(cx + rad * a.cos(), cy + rad * a.sin())
            })
            .collect()
    };
    if flat {
        side_wall(painter, origin, k, position_ink, card);
    }
    let back = lying == Lying::DialDown;
    // The crown, a solid block just outside the case: at 3, or at 9 for
    // the case back seen from below.
    let x0 = if back { 2.0 } else { 91.0 };
    painter.add(Shape::convex_polygon(
        vec![
            at(x0, 44.0),
            at(x0 + 7.0, 44.0),
            at(x0 + 7.0, 56.0),
            at(x0, 56.0),
        ],
        position_ink,
        Stroke::NONE,
    ));
    let case = ring(50.0, 50.0, 40.0, 72);
    painter.add(Shape::convex_polygon(
        case.clone(),
        position_ink.gamma_multiply(0.07),
        Stroke::NONE,
    ));
    painter.add(Shape::closed_line(case, Stroke::new(4.5 * k, position_ink)));
    if back {
        // One plain fluted ring and nothing else that could read as a
        // dial's mark.
        let fine = position_ink.gamma_multiply(0.85);
        let n = 80;
        for i in 0..n {
            let a0 = i as f32 / n as f32 * std::f32::consts::TAU;
            let a1 = a0 + 0.54 * std::f32::consts::TAU / n as f32;
            painter.line_segment(
                [
                    at(50.0 + 30.0 * a0.cos(), 50.0 + 30.0 * a0.sin()),
                    at(50.0 + 30.0 * a1.cos(), 50.0 + 30.0 * a1.sin()),
                ],
                Stroke::new(5.0 * k * if flat { 0.8 } else { 1.0 }, fine),
            );
        }
        return;
    }
    dial_marks(painter, &at, k, flat, turn, position_ink);
    // The hands at 10:10, and the centre.
    for (deg, len, w) in [(305.0f32, 17.0, 4.2), (60.0, 27.0, 2.8)] {
        let a = (deg - 90.0).to_radians();
        let tip = at(50.0 + a.cos() * len, 50.0 + a.sin() * len);
        painter.line_segment([at(50.0, 50.0), tip], Stroke::new(w * k, ink));
        painter.circle_filled(tip, w * k / 2.0, ink);
    }
    painter.circle_filled(at(50.0, 50.0), 3.2 * k, ink);
}

/// A lying watch's side wall, under the face drawn on the 100 by 100 grid
/// at `origin`, `k` points to a unit.
fn side_wall(painter: &egui::Painter, origin: Pos2, k: f32, position_ink: Color32, card: Color32) {
    // The side wall: the lower half of the case, 6 points lower,
    // filled with the card so the face sits on it.
    let wall = |x: f32, y: f32| origin + egui::vec2(x, 16.0 + 0.6 * y) * k;
    let mut edge = vec![wall(10.0, 50.0)];
    for i in 0..=32 {
        let a = std::f32::consts::PI * (1.0 - i as f32 / 32.0);
        edge.push(wall(50.0 + 40.0 * a.cos(), 68.0 + 40.0 * a.sin()));
    }
    edge.push(wall(90.0, 50.0));
    painter.add(Shape::convex_polygon(edge.clone(), card, Stroke::NONE));
    painter.add(Shape::line(edge, Stroke::new(3.0 * k, position_ink)));
}

/// A dial's numbers 12, 3, 6 and 9 and its hour ticks, at grid points
/// `at`, turned by `turn` where standing.
fn dial_marks(
    painter: &egui::Painter,
    at: &dyn Fn(f32, f32) -> Pos2,
    k: f32,
    flat: bool,
    turn: f32,
    position_ink: Color32,
) {
    for h in 1..=12u8 {
        let a = (f32::from(h) * 30.0 - 90.0).to_radians();
        let (s, c) = a.sin_cos();
        if h % 3 == 0 {
            let size = if h == 12 { 15.0 } else { 13.0 } * k * if flat { 0.8 } else { 1.0 };
            let galley =
                painter.layout_no_wrap(h.to_string(), crate::theme::semibold(size), position_ink);
            let centre = at(50.0 + c * 26.0, 50.0 + s * 26.0);
            let angle = if flat { 0.0 } else { turn };
            let half = galley.size() / 2.0;
            // Top-left of the text, turned about its centre.
            let (sa, ca) = angle.sin_cos();
            let off = egui::vec2(-half.x * ca + half.y * sa, -half.x * sa - half.y * ca);
            painter
                .add(epaint::TextShape::new(centre + off, galley, position_ink).with_angle(angle));
        } else {
            let r0 = 33.0;
            painter.line_segment(
                [
                    at(50.0 + c * r0, 50.0 + s * r0),
                    at(50.0 + c * 36.0, 50.0 + s * 36.0),
                ],
                Stroke::new(1.6 * k, position_ink),
            );
        }
    }
}
