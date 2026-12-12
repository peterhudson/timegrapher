//! The accepted position names come from the positions themselves, so a
//! new one is listed once it exists (#1492); each is one `parse` takes.

use timegrapher_core::session::Position;

#[test]
fn the_accepted_names_are_the_positions_own() {
    let text = Position::accepted_names();
    assert_eq!(
        text,
        "DU, DD, CD, CL, CU, CR, 1H30, 4H30, 7H30 or 10H30 \
         (or Witschi's CH = DU, CB = DD, 9H = CD, 6H = CL, 3H = CU, 12H = CR), \
         or a dial stop by the hour at its top, such as 12H45"
    );
    let words = [
        "or", "Witschi", "s", "a", "dial", "stop", "by", "the", "hour", "at", "its", "top", "such",
        "as",
    ];
    for name in text.split(|c: char| !c.is_ascii_alphanumeric()) {
        if !name.is_empty() && !words.contains(&name) {
            assert!(Position::parse(name).is_some(), "{name}");
        }
    }
}

#[test]
fn the_names_one_by_one_match_the_text() {
    for name in Position::names() {
        assert!(Position::accepted_names().contains(name), "{name}");
        assert!(Position::parse(name).is_some(), "{name}");
    }
    assert_eq!(Position::names().len(), 16);
}

/// Each Witschi code is offered with the common one it means, so CH is
/// read as dial up, not "crown high" (#2096).
#[test]
fn each_witschi_code_says_what_it_means() {
    let text = Position::accepted_names();
    for p in Position::TEN {
        if p.code() != p.common() {
            let pair = format!("{} = {}", p.code(), p.common());
            assert!(text.contains(&pair), "{pair} in {text}");
            assert_eq!(Position::parse(p.code()), Position::parse(p.common()));
        }
    }
}
