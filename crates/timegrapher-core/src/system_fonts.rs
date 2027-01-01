//! The computer's own fonts, for letters the program's fonts lack: a watch's
//! name or a note can be in any script (#4267). A font that covers Japanese,
//! Chinese and Korean is some 20 MB, too much to carry, and a computer whose
//! user writes one of them has a font for it.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use fontdb::{Database, FaceInfo, Style};
use ttf_parser::{Face, GlyphId, OutlineBuilder, Permissions};

/// A font found on this computer.
#[derive(Clone, PartialEq, Eq)]
pub struct SystemFont {
    /// Its family's name.
    pub family: String,
    /// The whole font file.
    pub data: Vec<u8>,
    /// Which of the file's faces it is: a `.ttc` holds several.
    pub index: u32,
}

/// The sans-serif families the systems come with, best first: Mac, Windows,
/// then Linux. Any other font is asked only after these.
const JAPANESE: &[&str] = &[
    "Hiragino Sans",
    "Yu Gothic",
    "Noto Sans CJK JP",
    "Noto Sans JP",
    "IPAexGothic",
    "IPAPGothic",
];
const CHINESE: &[&str] = &[
    "Hiragino Sans GB",
    "Heiti SC",
    "Microsoft YaHei",
    "Noto Sans CJK SC",
    "Noto Sans SC",
    "WenQuanYi Micro Hei",
    "WenQuanYi Zen Hei",
];
const KOREAN: &[&str] = &[
    "Apple SD Gothic Neo",
    "Malgun Gothic",
    "Noto Sans CJK KR",
    "Noto Sans KR",
    "NanumGothic",
];

/// Fonts on this computer that between them have `chars`, the one to ask
/// first in front. Empty when no font has any of them. The first call reads
/// the names of every font installed, so call it off the screen's thread.
pub fn covering(chars: &BTreeSet<char>) -> Vec<SystemFont> {
    covering_in(installed(), chars, |_| true)
}

/// [`covering`], of the fonts whose makers let a file carry their letters.
pub(crate) fn covering_in_a_file(chars: &BTreeSet<char>) -> Vec<SystemFont> {
    covering_in(installed(), chars, may_be_in_a_file)
}

fn may_be_in_a_file(face: &Face) -> bool {
    face.tables().os2.is_none_or(|t| {
        t.permissions() != Some(Permissions::Restricted)
            && t.is_subsetting_allowed()
            && t.is_outline_embedding_allowed()
    })
}

fn installed() -> &'static Database {
    static INSTALLED: OnceLock<Database> = OnceLock::new();
    INSTALLED.get_or_init(|| {
        let mut db = Database::new();
        db.load_system_fonts();
        db
    })
}

/// Whether face `index` of the font file `data` can draw `c`.
pub fn has(data: &[u8], index: u32, c: char) -> bool {
    Face::parse(data, index).is_ok_and(|face| draws(&face, c))
}

fn covering_in(
    db: &Database,
    chars: &BTreeSet<char>,
    may: impl Fn(&Face) -> bool,
) -> Vec<SystemFont> {
    let families: Vec<&str> = families_for(chars).collect();
    let listed: Vec<&FaceInfo> = families
        .iter()
        .filter_map(|name| {
            upright(db)
                .filter(|f| f.families.iter().any(|(n, _)| n == name))
                .min_by_key(|f| off_regular(f))
        })
        .collect();
    let mut rest: Vec<&FaceInfo> = upright(db).collect();
    rest.sort_by_key(|f| off_regular(f));
    let mut left = chars.clone();
    let mut found = Vec::new();
    for faces in [listed, rest] {
        while let Some((face, has)) = most_of(db, &faces, &left, &may) {
            found.extend(db.with_face_data(face.id, |data, index| {
                SystemFont {
                    family: face
                        .families
                        .first()
                        .map_or_else(String::new, |f| f.0.clone()),
                    data: data.to_vec(),
                    index,
                }
            }));
            left.retain(|c| !has.contains(c));
        }
    }
    found
}

/// The families to ask for `chars`, those of the language they show first.
/// Characters all three languages share are taken as Chinese, whose fonts
/// have the most of them.
fn families_for(chars: &BTreeSet<char>) -> impl Iterator<Item = &'static str> {
    let kana = |c: &char| matches!(c, '\u{3041}'..='\u{30FF}' | '\u{FF66}'..='\u{FF9F}');
    let hangul = |c: &char| matches!(c, '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}' | '\u{AC00}'..='\u{D7A3}');
    let order = if chars.iter().any(kana) {
        [JAPANESE, CHINESE, KOREAN]
    } else if chars.iter().any(hangul) {
        [KOREAN, CHINESE, JAPANESE]
    } else {
        [CHINESE, JAPANESE, KOREAN]
    };
    order.into_iter().flatten().copied()
}

/// Every face that isn't slanted. Mac's LastResort has a glyph for every
/// character there is, and each is a box.
fn upright(db: &Database) -> impl Iterator<Item = &FaceInfo> {
    db.faces()
        .filter(|f| f.style == Style::Normal && !f.post_script_name.contains("LastResort"))
}

/// How far a face's weight is from regular.
fn off_regular(f: &FaceInfo) -> u16 {
    f.weight.0.abs_diff(fontdb::Weight::NORMAL.0)
}

/// The first of `faces` that has the most of `chars`, and those it has.
/// Only a font that `may` be used counts. `None` when none has any.
fn most_of<'a>(
    db: &Database,
    faces: &[&'a FaceInfo],
    chars: &BTreeSet<char>,
    may: impl Fn(&Face) -> bool,
) -> Option<(&'a FaceInfo, BTreeSet<char>)> {
    let mut best: Option<(&FaceInfo, BTreeSet<char>)> = None;
    for face in faces {
        let had = best.as_ref().map_or(0, |b| b.1.len());
        if had == chars.len() {
            break;
        }
        let has: BTreeSet<char> = db
            .with_face_data(face.id, |data, index| {
                let face = Face::parse(data, index).ok().filter(&may)?;
                Some(chars.iter().copied().filter(|&c| draws(&face, c)).collect())
            })
            .flatten()
            .unwrap_or_default();
        if has.len() > had {
            best = Some((face, has));
        }
    }
    best
}

/// Whether `face` has an outline for `c`. A glyph kept only as a picture (an
/// emoji), or in a form the parser can't read (Mac's newest PingFang), would
/// be drawn as nothing.
pub(crate) fn draws(face: &Face, c: char) -> bool {
    face.glyph_index(c)
        .is_some_and(|g| g != GlyphId(0) && (c.is_whitespace() || outlined(face, g)))
}

fn outlined(face: &Face, glyph: GlyphId) -> bool {
    struct Ignore;
    impl OutlineBuilder for Ignore {
        fn move_to(&mut self, _: f32, _: f32) {}
        fn line_to(&mut self, _: f32, _: f32) {}
        fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {}
        fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
        fn close(&mut self) {}
    }
    face.outline_glyph(glyph, &mut Ignore).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// Latin letters only.
    const INTER: &[u8] = include_bytes!("../../timegrapher-app/assets/fonts/Inter-Regular.ttf");
    /// Some Chinese characters (日 and 秒 with them), no kana, no hangul.
    const CJK: &[u8] = include_bytes!("../../timegrapher-app/assets/fonts/NotoSansCJK-Subset.ttf");

    /// A computer with these fonts, each `(family, file, weight, style)`.
    fn computer(fonts: &[(&str, &'static [u8], u16, Style)]) -> Database {
        let mut db = Database::new();
        for &(family, data, weight, style) in fonts {
            db.push_face_info(FaceInfo {
                id: fontdb::ID::dummy(),
                source: fontdb::Source::Binary(Arc::new(data)),
                index: 0,
                families: vec![(family.into(), fontdb::Language::English_UnitedStates)],
                post_script_name: family.replace(' ', ""),
                style,
                weight: fontdb::Weight(weight),
                stretch: fontdb::Stretch::Normal,
                monospaced: false,
            });
        }
        db
    }

    fn found(db: &Database, chars: &str) -> Vec<String> {
        covering_in(db, &chars.chars().collect(), |_| true)
            .into_iter()
            .map(|f| f.family)
            .collect()
    }

    /// Characters the languages share are drawn as the language of the rest
    /// of what is asked for draws them.
    #[test]
    fn kana_or_hangul_beside_a_shared_character_picks_that_languages_font() {
        let db = computer(&[
            ("Malgun Gothic", CJK, 400, Style::Normal),
            ("Microsoft YaHei", CJK, 400, Style::Normal),
            ("Yu Gothic", CJK, 400, Style::Normal),
        ]);
        assert_eq!(found(&db, "日"), ["Microsoft YaHei"]);
        assert_eq!(found(&db, "日の"), ["Yu Gothic"]);
        assert_eq!(found(&db, "日시"), ["Malgun Gothic"]);
    }

    #[test]
    fn a_family_gives_its_face_nearest_regular_and_never_a_slanted_one() {
        let db = computer(&[
            ("Yu Gothic", INTER, 700, Style::Normal),
            ("Yu Gothic", INTER, 400, Style::Italic),
            ("Yu Gothic", CJK, 300, Style::Normal),
        ]);
        let fonts = covering_in(&db, &"日é".chars().collect(), |_| true);
        assert!(fonts[0].data == CJK, "the light one is asked first");
    }

    #[test]
    fn a_font_not_listed_here_serves_and_two_fonts_add_up() {
        let db = computer(&[
            ("Someone's Latin", INTER, 400, Style::Normal),
            ("Someone's Chinese", CJK, 400, Style::Normal),
        ]);
        // Two of the three are Chinese, so that font comes first.
        assert_eq!(
            found(&db, "日秒é"),
            ["Someone's Chinese", "Someone's Latin"]
        );
    }

    #[test]
    fn no_font_is_given_for_a_character_none_has() {
        let db = computer(&[
            ("Someone's Latin", INTER, 400, Style::Normal),
            // It has a box for every character: a box is what we have.
            ("LastResort", CJK, 400, Style::Normal),
        ]);
        assert!(found(&db, "日").is_empty());
        assert!(!has(INTER, 0, '日'));
        assert!(has(INTER, 0, 'é') && has(CJK, 0, '日'));
    }

    /// A font marked "restricted" is passed over for one that isn't.
    #[test]
    fn a_font_whose_maker_forbids_it_is_never_put_in_a_file() {
        let mut face = Face::parse(CJK, 0).unwrap();
        assert!(may_be_in_a_file(&face));
        let at = face
            .raw_face()
            .table_records
            .into_iter()
            .find(|t| t.tag == ttf_parser::Tag::from_bytes(b"OS/2"))
            .unwrap()
            .offset as usize;
        let mut data = CJK.to_vec();
        data[at + 8..at + 10].copy_from_slice(&2u16.to_be_bytes());
        let restricted: &'static [u8] = data.leak();
        face = Face::parse(restricted, 0).unwrap();
        assert!(!may_be_in_a_file(&face));
        let db = computer(&[
            ("Yu Gothic", restricted, 400, Style::Normal),
            ("Someone's Chinese", CJK, 400, Style::Normal),
        ]);
        let fonts = covering_in(&db, &"日".chars().collect(), may_be_in_a_file);
        assert_eq!(fonts.len(), 1);
        assert_eq!(fonts[0].family, "Someone's Chinese");
    }

    /// Windows and macOS come with fonts for all three languages, under the
    /// names and in the forms this file expects.
    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn this_computer_has_japanese_chinese_and_korean() {
        for (name, families) in [
            ("時計 の", JAPANESE),
            ("手表 机芯", CHINESE),
            ("시계", KOREAN),
        ] {
            let chars: BTreeSet<char> = name.chars().filter(|c| !c.is_ascii()).collect();
            let fonts = covering(&chars);
            assert_eq!(fonts.len(), 1, "{name}");
            assert!(families.contains(&&*fonts[0].family), "{}", fonts[0].family);
            assert!(chars
                .iter()
                .all(|&c| has(&fonts[0].data, fonts[0].index, c)));
        }
    }
}
