//! The user guide (docs/user-guide), compiled in unchanged, so an agent
//! answering for a user reads the guide of the version they have, with no
//! internet: a page, a section of one, or a search for the words on the
//! user's screen. The command line's `guide` and the MCP server's
//! `read_guide` both print what this gives. build.rs lists the pages from
//! the folder.

use std::collections::{BTreeMap, BTreeSet};

/// Each page's file name without `.md`, and its text.
const PAGES: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/user_guide_pages.rs"));

/// The page that lists the others, with a line on each.
const CONTENTS: &str = "README";

/// The most sections a search gives.
const MOST: usize = 8;

/// Words of a question that say nothing of what it is about. A search
/// leaves them out: the guide uses some so rarely that they would count as
/// telling.
const ASKING: &str =
    "a an and are be can did do does doe for from how i in is it mean my of on or \
    say show that the this to was what when where which why with";

/// A section a search found.
#[derive(serde::Serialize)]
pub struct Found {
    /// What [`read`] takes to give the section.
    pub page: String,
    /// The chapter's title, then the section's headings.
    pub heading: String,
    /// The paragraph, list item or table row that answers the search best.
    pub text: String,
}

/// A heading, and where its text runs in the page.
struct Section {
    level: usize,
    title: String,
    /// The heading's link target, as GitHub makes it.
    anchor: String,
    start: usize,
    /// Up to the next heading of any level.
    end: usize,
}

/// A page, or with `#` a section of one, as Markdown. Pages go by file
/// name, as the guide's links write them (`07-profile-and-scope.md`), or by
/// number, as its text does (`7`, `20b`, `M8`); nothing gives the contents.
pub fn read(page: &str) -> Result<&'static str, String> {
    let (name, anchor) = page.split_once('#').unwrap_or((page, ""));
    let (name, text) = find(name).ok_or_else(|| format!("the user guide has no page '{name}'"))?;
    if anchor.is_empty() {
        return Ok(text);
    }
    section(text, anchor).ok_or_else(|| {
        let has: Vec<String> = sections(text)
            .iter()
            .map(|s| format!("#{}", s.anchor))
            .collect();
        format!(
            "'{name}' has no section '#{anchor}'; it has {}",
            has.join(", ")
        )
    })
}

/// The section at `anchor`, down to the next heading of its level or above.
fn section<'a>(text: &'a str, anchor: &str) -> Option<&'a str> {
    let all = sections(text);
    let anchor = anchor.trim().to_lowercase();
    let i = all.iter().position(|s| s.anchor == anchor)?;
    let end = all[i + 1..]
        .iter()
        .find(|s| s.level <= all[i].level)
        .map_or(text.len(), |s| s.start);
    Some(&text[all[i].start..end])
}

fn find(name: &str) -> Option<(&'static str, &'static str)> {
    let name = name.trim().to_lowercase();
    let name = name.rsplit('/').next().unwrap_or_default();
    let name = name.strip_suffix(".md").unwrap_or(name);
    let name = name.strip_prefix("chapter ").unwrap_or(name);
    let name = if name.is_empty() { CONTENTS } else { name };
    let number = |s: &str| s.trim_start_matches('0').to_string();
    PAGES.iter().copied().find(|(page, _)| {
        page.eq_ignore_ascii_case(name)
            || page
                .split_once('-')
                .is_some_and(|(n, _)| number(n) == number(name))
    })
}

/// The sections that answer `words`, best first: those holding them all
/// together in that order, then by how many of them each holds and how rare
/// those are in the guide (BM25). The contents page is left out: it only
/// names the chapters.
pub fn search(words: &str) -> Vec<Found> {
    let wanted = terms(words);
    let phrase = spaced(&wanted);
    let wanted: BTreeSet<String> = wanted
        .into_iter()
        .filter(|w| !ASKING.split(' ').any(|a| a == w))
        .collect();
    let mut all = Vec::new();
    for (page, text) in PAGES.iter().filter(|(page, _)| *page != CONTENTS) {
        // The headings above this one, down to it.
        let mut above: Vec<(usize, String)> = Vec::new();
        for s in sections(text) {
            above.retain(|(level, _)| *level < s.level);
            above.push((s.level, s.title));
            let headings: Vec<&str> = above.iter().map(|(_, t)| t.as_str()).collect();
            let body = &text[s.start..s.end];
            // A heading alone: the sections under it carry its words.
            if passages(body).is_empty() {
                continue;
            }
            let found = Found {
                page: match s.level {
                    1 => page.to_string(),
                    _ => format!("{page}#{}", s.anchor),
                },
                heading: headings.join(" > "),
                text: String::new(),
            };
            // Its headings say what it is about, so they count again.
            let have = [terms(body), terms(&found.heading)].concat();
            all.push((found, body, have));
        }
    }
    let n = all.len() as f64;
    let mean = all.iter().map(|(_, _, t)| t.len()).sum::<usize>() as f64 / n;
    let rarity: BTreeMap<&str, f64> = wanted
        .iter()
        .map(|w| {
            let holding = all.iter().filter(|(_, _, t)| t.contains(w)).count() as f64;
            let rarity = (1.0 + (n - holding + 0.5) / (holding + 0.5)).ln();
            (w.as_str(), rarity)
        })
        .collect();
    let score = |have: &[String]| -> f64 {
        let long = 0.25 + 0.75 * have.len() as f64 / mean;
        let counted = rarity.iter().map(|(w, rarity)| {
            let times = have.iter().filter(|t| t == w).count() as f64;
            rarity * times * 2.2 / (times + 1.2 * long)
        });
        counted.sum()
    };
    let rank = |have: &[String]| (spaced(have).contains(&phrase), score(have));
    let best_first = |a: &(bool, f64), b: &(bool, f64)| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1));
    let mut hits: Vec<_> = all
        .into_iter()
        .map(|(found, body, have)| (rank(&have), found, body))
        .filter(|(rank, _, _)| rank.0 || rank.1 > 0.0)
        .collect();
    hits.sort_by(|a, b| best_first(&a.0, &b.0));
    hits.truncate(MOST);
    hits.into_iter()
        .map(|(_, found, body)| {
            let text = passages(body)
                .into_iter()
                .map(|p| (rank(&terms(&p)), p))
                .min_by(|a, b| best_first(&a.0, &b.0))
                .map(|(_, p)| p)
                .unwrap_or_default();
            Found { text, ..found }
        })
        .collect()
}

/// [`search`]'s sections as text: each one's page, its headings and the
/// passage, or that there is none.
pub fn search_text(words: &str) -> String {
    let found = search(words);
    if found.is_empty() {
        return "The user guide has none of those words.\n".to_string();
    }
    let found: Vec<String> = found
        .iter()
        .map(|f| format!("{}\n({})\n{}\n", f.page, f.heading, f.text))
        .collect();
    found.join("\n")
}

fn sections(text: &str) -> Vec<Section> {
    let mut all: Vec<Section> = Vec::new();
    let mut taken: BTreeMap<String, usize> = BTreeMap::new();
    let mut at = 0;
    let mut code = false;
    for line in text.split_inclusive('\n') {
        code ^= line.starts_with("```");
        let title = line.trim_start_matches('#');
        let level = line.len() - title.len();
        if !code && level > 0 && title.starts_with(' ') {
            if let Some(last) = all.last_mut() {
                last.end = at;
            }
            let title = title.trim().to_string();
            let mut anchor: String = title
                .to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric() || " -_".contains(*c))
                .map(|c| if c == ' ' { '-' } else { c })
                .collect();
            let before = taken.entry(anchor.clone()).or_default();
            if *before > 0 {
                anchor = format!("{anchor}-{before}");
            }
            *before += 1;
            all.push(Section {
                level,
                title,
                anchor,
                start: at,
                end: text.len(),
            });
        }
        at += line.len();
    }
    all
}

/// A section's paragraphs, list items and table rows, each on one line.
/// Not its heading, its pictures or the links to the next chapter.
fn passages(body: &str) -> Vec<String> {
    let mut all = vec![String::new()];
    for line in body.lines().map(str::trim) {
        let item = line.split_once(' ').is_some_and(|(mark, _)| {
            mark == "-" || mark == "|" || mark.strip_suffix('.').is_some_and(all_digits)
        });
        if line.is_empty() || item {
            all.push(String::new());
        }
        if !unread(line) {
            let last = all.last_mut().expect("starts with one");
            if !last.is_empty() {
                last.push(' ');
            }
            last.push_str(line);
        }
    }
    all.retain(|p| !p.is_empty());
    all
}

fn all_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// A line that says nothing of its own: a heading, a picture, a rule, or a
/// chapter's links to its neighbours.
fn unread(line: &str) -> bool {
    ["#", "![", "---", "| ---", "Previous: [", "Next: ["]
        .iter()
        .any(|start| line.starts_with(start))
}

/// `text`'s words as a search compares them: small letters, no marks or
/// link targets, an apostrophe dropped, and no plural s.
fn terms(text: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        if c == ']' && rest.peek() == Some(&'(') {
            rest.by_ref().find(|c| *c == ')');
        }
        if c.is_alphanumeric() || c == '±' {
            words
                .last_mut()
                .expect("starts with one")
                .extend(c.to_lowercase());
        } else if c != '\'' && c != '’' {
            words.push(String::new());
        }
    }
    words.retain(|w| !w.is_empty());
    for w in &mut words {
        if w.len() > 3 && w.ends_with('s') && !w.ends_with("ss") {
            w.pop();
        }
    }
    words
}

fn spaced(terms: &[String]) -> String {
    format!(" {} ", terms.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page added to the folder is offered, as it is written.
    #[test]
    fn every_page_of_the_guide_is_offered() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/user-guide");
        let mut seen = 0;
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|x| x == "md") {
                let name = path.file_name().unwrap().to_str().unwrap();
                assert_eq!(read(name).unwrap(), std::fs::read_to_string(&path).unwrap());
                seen += 1;
            }
        }
        assert_eq!(seen, PAGES.len());
        assert_eq!(read(""), read("README.md"));
    }

    /// The guide's own links to its pages are what [`read`] takes, so an
    /// agent can follow them. Not their headings: a change to the guide
    /// alone runs no Rust test, and CI's check of its links
    /// (packaging/docs_html.py) only warns of a heading that is gone.
    #[test]
    fn every_page_the_guide_links_to_can_be_asked_for() {
        let mut seen = 0;
        for (page, text) in PAGES {
            for link in text.split("](").skip(1) {
                let link = link.split([')', '#']).next().unwrap();
                if link.ends_with(".md") && !link.contains('/') {
                    assert!(read(link).is_ok(), "{page}: {link}");
                    seen += 1;
                }
            }
        }
        assert!(seen > 0);
    }

    #[test]
    fn a_page_goes_by_its_number_too() {
        for (page, text) in PAGES.iter().filter(|(page, _)| *page != CONTENTS) {
            let number = page.split('-').next().unwrap();
            let short = number.trim_start_matches('0').to_uppercase();
            assert_eq!(read(&short), Ok(*text), "{short}");
            assert_eq!(read(&format!("chapter {short}")), Ok(*text), "{short}");
        }
        assert!(read("no-such-page").is_err());
        assert!(read("1#no-such-section").is_err());
    }

    const PAGE: &str = "# 1. One\n\nTop.\n\n## The `A > B`\n\nFirst.\n\n### Under\n\n\
        ```text\n# not a heading\n```\n\n## Same\n\n- One\n  more.\n- Two.\n\n\
        | Mark | What |\n| --- | --- |\n| 1 | It |\n\n![A picture](images/a.png)\n\n\
        ## Same\n\nLast.\n\n---\n\nPrevious: [X](x.md) ·\nNext: [Y](y.md)\n";

    #[test]
    fn a_section_runs_to_the_next_heading_of_its_level() {
        let first = section(PAGE, "the-a--b").unwrap();
        assert!(first.starts_with("## The `A > B`") && first.ends_with("```\n\n"));
        assert!(section(PAGE, "SAME-1").unwrap().contains("Last."));
        assert_eq!(section(PAGE, "1-one"), Some(PAGE));
        assert_eq!(section(PAGE, "not-a-heading"), None);
    }

    #[test]
    fn a_passage_is_a_paragraph_an_item_or_a_row() {
        assert_eq!(
            passages(section(PAGE, "same").unwrap()),
            ["- One more.", "- Two.", "| Mark | What |", "| 1 | It |"]
        );
        assert_eq!(passages(section(PAGE, "same-1").unwrap()), ["Last."]);
    }

    /// Words as they stand on the screen find the place that has them all,
    /// whatever their marks and capitals, ahead of places with some.
    #[test]
    fn words_together_find_their_own_passage_first() {
        for (page, text) in PAGES.iter().skip(1).step_by(10) {
            let all = passages(text);
            let longest = all.iter().max_by_key(|p| p.len()).unwrap();
            let typed = longest.replace(['*', '`'], "").to_uppercase();
            let found = search(&typed);
            assert_eq!(&found[0].text, longest, "{page}");
            let whole = read(&found[0].page).unwrap();
            assert!(
                spaced(&terms(whole)).contains(&spaced(&terms(longest))),
                "{page}"
            );
        }
    }

    /// A name the guide prints in bold, as the app shows it, finds a
    /// section with that name, not one with its words apart.
    #[test]
    fn a_name_on_the_screen_finds_a_section_with_it() {
        let pages = PAGES.iter().filter(|(page, _)| *page != CONTENTS);
        let text: String = pages.map(|(_, text)| *text).collect();
        let names = text.split("**").skip(1).step_by(2);
        let names = names.filter(|n| (2..5).contains(&terms(n).len()));
        for name in names.step_by(20) {
            let found = &search(name)[0];
            let whole = terms(&format!("{} {}", read(&found.page).unwrap(), found.heading));
            assert!(spaced(&whole).contains(&spaced(&terms(name))), "{name}");
        }
    }

    /// What a search gives always has something to read, and is never the
    /// contents, which holds every chapter's title.
    #[test]
    fn a_chapters_title_finds_text_not_the_contents() {
        for (page, text) in PAGES.iter().filter(|(page, _)| *page != CONTENTS) {
            let title = &sections(text)[0].title;
            let found = search(title);
            assert!(!found.is_empty(), "{page}");
            for f in found {
                assert!(!f.text.is_empty(), "{title}: {}", f.page);
                assert!(!f.page.starts_with(CONTENTS), "{title}: {}", f.page);
            }
        }
    }

    #[test]
    fn a_question_is_searched_by_what_it_is_about() {
        assert!(search("").is_empty());
        assert!(search("zzzz").is_empty());
        let asked: Vec<String> = search("What is the amplitude?")
            .into_iter()
            .map(|f| f.page)
            .collect();
        let named: Vec<String> = search("amplitude").into_iter().map(|f| f.page).collect();
        assert!(!named.is_empty());
        assert_eq!(asked, named);
    }
}
