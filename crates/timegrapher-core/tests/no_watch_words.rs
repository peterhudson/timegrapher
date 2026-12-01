//! The words for a reading with no regular beat: each reason's sentence
//! and the hover under it, which explains that reason and no other
//! (#2119: a hover said "neither the Tick's nor the Tock's sound shows
//! an unlock or a drop", then explained timing scatter instead).

use timegrapher_core::beats::NO_WATCH_JITTER_FRACTION;
use timegrapher_core::measure::{no_watch_text, NoWatchReason};

#[test]
fn each_reason_has_its_own_sentence() {
    assert_eq!(
        no_watch_text(NoWatchReason::NoBeatSound, Some(900.0), Some(28800)),
        "No regular beat found (neither the Tick's nor the Tock's sound shows an unlock \
         or a drop)"
    );
    // Hugh on #2257: the whole sentence, its length from the window.
    assert_eq!(
        no_watch_text(NoWatchReason::TooShort, None, Some(28800)),
        "No regular beat found (the beats were regular, but no run of them lasted the \
         10 s a reading needs)"
    );
}

#[test]
fn the_hover_explains_its_own_reason_only() {
    let shown = "No rate, amplitude or beat error is shown then, since those figures would \
                 describe noise.";
    let scatter = NoWatchReason::Scatter
        .why_text()
        .expect("scatter is explained");
    let limit = format!(
        "is {:.0}% of a beat or more",
        NO_WATCH_JITTER_FRACTION * 100.0
    );
    assert!(scatter
        .starts_with("The beats found don't come at regular intervals: their timing scatter"));
    assert!(scatter.contains(&limit), "{scatter}");
    assert!(scatter.ends_with(shown), "{scatter}");
    let sound = NoWatchReason::NoBeatSound
        .why_text()
        .expect("no beat sound is explained");
    assert_eq!(
        sound,
        format!(
            "A watch's beat sounds an unlock and a drop, and averaging the beats found \
             brings at least one of them out on the Tick's side or the Tock's. Here, as on \
             an empty stand, neither shows. {shown}"
        )
    );
    // Not the scatter's reason: that is another verdict.
    assert!(
        !sound.contains("scatter") && !sound.contains("regular"),
        "{sound}"
    );
    // Beats regular but too short: the sentence stands alone (Hugh on
    // #2311), never called scattered or noise.
    assert_eq!(NoWatchReason::TooShort.why_text(), None);
}
