use super::*;
use crate::session_doc::OverTime;

/// The take in `dir` read, and what its readings are taken from.
fn over(dir: &Path) -> (Vec<Reading>, Vec<OverTime>) {
    with_take(dir, PositionNames::Crown, |s, ctx| {
        let over = crate::session_doc::over_time(ctx, &s.readings)?;
        Ok((s.readings.clone(), over))
    })
    .unwrap()
}

/// What `report` prints of the take in `dir`, page by page.
fn pages(dir: &Path, report: &Template) -> Vec<Vec<String>> {
    let sheet = laid(dir, report);
    let text = |page: Vec<(f32, String)>| page.into_iter().map(|t| t.1).collect();
    texts(&sheet).into_iter().map(text).collect()
}

fn laid(dir: &Path, report: &Template) -> Sheet<'static> {
    let shop = Shop::default();
    let about = about(None, report, &shop);
    let (title, parts) = with_take(dir, about.names, |s, ctx| read(s, ctx, dir, &about)).unwrap();
    draw(&title, &parts, &[], (&shop, None), about.paper, &[])
}

fn standard() -> Template {
    Template {
        take_pages: TakePages::Results,
        ..Template::new("Standard")
    }
}

/// The values drawn are those the readings come from: on the same clock, in
/// the time each position was measured, none in the one with no beat, and a
/// second recording after the first.
#[test]
fn the_take_is_drawn_from_what_its_readings_are_of() {
    let dir = take("over", &SIX, "{}");
    let toml = dir.join(crate::take::MANIFEST);
    let text = std::fs::read_to_string(&toml).unwrap();
    // A card 100 ppm fast: 8.6 s/d, which both are corrected for.
    std::fs::write(&toml, format!("card_ppm_fast = 100.0\n{text}")).unwrap();
    let (readings, over) = over(&dir);
    assert_eq!(readings.len(), 6);
    assert_eq!(over.len(), 6);
    for (i, (r, o)) in readings.iter().zip(&over).enumerate() {
        let (from, to) = (i as f64 * 25.0, (i + 1) as f64 * 25.0);
        assert!((o.from_s - from).abs() < 0.1 && (o.to_s - to).abs() < 0.1);
        let all = || o.rate.iter().chain(&o.amplitude);
        assert!(all().all(|w| w.from_s >= from - 0.1 && w.to_s <= to + 0.1));
        let Some(rate) = r.measurement.rate_s_per_day else {
            assert_eq!(Some(r.position), Position::parse("CL"));
            assert_eq!(all().count(), 0);
            continue;
        };
        assert!(!o.rate.is_empty() && o.amplitude.len() > 8, "{i}");
        for w in &o.rate {
            assert!((w.value - rate).abs() < 1.0, "{i}: {} {rate}", w.value);
        }
        let deg = r.measurement.amplitude_deg.unwrap();
        let mut degs: Vec<f64> = o.amplitude.iter().map(|w| w.value).collect();
        assert!((crate::dsp::median(&mut degs) - deg).abs() < 0.5, "{i}");
    }
    // The last position's in a file of its own.
    let text = text.replace(
        "start_s = 125.0\nend_s = 150.0",
        "start_s = 0.0\nend_s = 25.0",
    );
    let (before, last) = text.rsplit_once("take.wav").unwrap();
    std::fs::write(&toml, format!("{before}last.wav{last}")).unwrap();
    std::fs::copy(dir.join("take.wav"), dir.join("last.wav")).unwrap();
    let (_, apart) = self::over(&dir);
    assert!((apart[5].from_s - 150.0).abs() < 0.1, "{}", apart[5].from_s);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// The take has a page after the first, with its test, its averages as the
/// first page has them, both charts and the differences within horizontal
/// and within vertical positions; what the first page has isn't said again,
/// and what it is set not to have is there.
#[test]
fn the_takes_page_has_what_the_first_hasnt() {
    let dir = take("page", &SIX, "{}");
    let all = pages(&dir, &standard());
    let summary = pages(&dir, &Template::new("Summary"));
    assert_eq!((all.len(), summary.len()), (2, 1));
    let text = |p: &[String]| p[..p.len() - 1].to_vec();
    assert_eq!(text(&all[0]), text(&summary[0]), "the same first page");
    let at = |page: &[String], t: &str| page.iter().position(|l| l == t);
    let after = |page: &[String], t: &str| page[at(page, t).expect(t) + 1].clone();
    for t in ["Average Rate", "Average Amplitude", "Average Beat Error"] {
        assert_eq!(after(&all[1], t), after(&all[0], t), "{t}");
    }
    assert!(all[1].iter().any(|l| l.starts_with("Positions Test · 15")));
    assert!(all[1].iter().any(|l| l == "28,800 bph · lift angle 52°"));
    for t in ["Rate over the take", "Amplitude over the take"] {
        assert!(at(&all[1], t).is_some(), "{t}");
    }
    let (readings, _) = over(&dir);
    let rate = |code: &str| {
        let of = |r: &&Reading| Position::parse(code) == Some(r.position);
        let r = readings.iter().find(of).unwrap();
        r.measurement.rate_s_per_day.unwrap()
    };
    for (group, a, b) in [("horizontal", "DU", "DD"), ("vertical", "CR", "CD")] {
        let what = format!("Largest difference in rate between {group} positions");
        let apart = format!("{:.1} s/d", rate(a) - rate(b));
        assert_eq!(after(&all[1], &what), apart);
    }
    for t in ["Rate (s/d)", "Largest beat error"] {
        let on = |p: &[String]| at(p, t).is_some();
        assert!(on(&all[0]) && !on(&all[1]), "{t}");
    }
    let bare = Template {
        table: false,
        differences: false,
        ..standard()
    };
    let all = pages(&dir, &bare);
    assert_eq!(all.len(), 2);
    for t in ["Rate (s/d)", "Largest beat error"] {
        let on = |p: &[String]| at(p, t).is_some();
        assert!(!on(&all[0]) && on(&all[1]), "{t}");
    }
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A level of pages this version doesn't know prints what None does.
#[test]
fn a_later_versions_level_prints_no_page_for_the_take() {
    let dir = take("later", &SIX, "{}");
    let later = Template {
        take_pages: TakePages::Later("everything".into()),
        ..Template::new("Summary")
    };
    assert_eq!(pages(&dir, &later), pages(&dir, &Template::new("Summary")));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A test of the two dial positions alone has one largest difference, which
/// the first page gives.
#[test]
fn a_test_of_one_group_has_no_difference_within_it() {
    let dir = take("group", &SIX[..2], r#"{"stops": ["DU", "DD"]}"#);
    let all = pages(&dir, &standard());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    let said = |p: &[String]| p.iter().filter(|l| l.contains("argest diff")).count();
    assert_eq!((said(&all[0]), said(&all[1])), (1, 0));
}

/// Each line drawn lies in one position's stretch, so none joins two, and
/// the one with no beat has a stretch and no line. None crosses a stretch
/// masked by hand.
#[test]
fn no_line_joins_two_positions_or_crosses_a_mask() {
    let dir = take("lines", &SIX, "{}");
    let toml = dir.join(crate::take::MANIFEST);
    let text = std::fs::read_to_string(&toml).unwrap();
    let masked = text.replacen(
        "settle_s = 0.0",
        "settle_s = 0.0\nmasked = [[11.0, 13.0]]",
        1,
    );
    std::fs::write(&toml, masked).unwrap();
    let sheet = laid(&dir, &standard());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    let marks = sheet.marks()[1];
    let mut stretches: Vec<([f32; 4], usize)> = (marks.iter())
        .filter_map(|m| match m {
            Mark::Block { place, colour } if *colour == colour::MEASURED => Some((*place, 0)),
            _ => None,
        })
        .collect();
    assert_eq!(stretches.len(), 12, "six in each chart");
    for m in marks {
        let Mark::Line { from, to, .. } = m else {
            continue;
        };
        if !matches!(m, Mark::Line { colour, .. } if *colour == colour::INK) {
            continue;
        }
        let holds = |p: &[f32; 4], at: &(f32, f32)| {
            let across = p[0] - 0.5..=p[0] + p[2] + 0.5;
            across.contains(&at.0) && (p[1]..=p[1] + p[3]).contains(&at.1)
        };
        let in_one = stretches
            .iter_mut()
            .find(|(p, _)| holds(p, from) && holds(p, to));
        let (place, lines) = in_one.unwrap_or_else(|| panic!("{m:?}"));
        *lines += 1;
        // The first position's 11 to 13 s, of its 25.
        let first = place[0] < SIDE + 60.0;
        let at = |s: f32| place[0] + place[2] * s / 25.0;
        let clear = from.0.max(to.0) < at(11.1) || from.0.min(to.0) > at(12.9);
        assert!(!first || clear, "{m:?}");
    }
    let lines: Vec<bool> = stretches.iter().map(|s| s.1 > 0).collect();
    let chart = [true, true, true, false, true, true];
    assert_eq!(lines, [chart, chart].concat());
}

/// Photos of a take print only where the report has them ticked, under
/// their own heading after the watch's, on the same pages.
#[test]
fn the_takes_photos_come_after_the_watchs() {
    let dir = take("take-photos", &SIX[..2], r#"{"stops": ["DU", "DD"]}"#);
    let shop = Shop::default();
    let watchs = ["dial.jpg"].map(PathBuf::from);
    let takes = ["movement.jpg"].map(PathBuf::from);
    let asked = std::cell::RefCell::new(Vec::new());
    let read = |path: &Path, _: PictureKind| {
        asked.borrow_mut().push(path.to_path_buf());
        Ok(Picture {
            size: [4, 3],
            pixels: Pixels::Jpeg(b"a photo".to_vec()),
        })
    };
    let mut report = Template::new("Summary");
    let mut made = |watch: bool, take: bool| {
        (report.watch_photos, report.take_photos) = (watch, take);
        let about = About {
            photos: &watchs,
            take_photos: &takes,
            read: &read,
            ..about(None, &report, &shop)
        };
        positions_test(&dir, &about).unwrap();
        asked.take()
    };
    assert!(made(false, false).is_empty());
    assert_eq!(made(true, false), watchs);
    assert_eq!(made(false, true), takes);
    assert_eq!(made(true, true), [&watchs[..], &takes].concat());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());

    let title = Title {
        watch: "Explorer".into(),
        details: Vec::new(),
        test: "Positions Test".into(),
        temperature: None,
    };
    let parts = [Part::TakePhotos(vec![picture(40, 30)])];
    let both = draw(
        &title,
        &parts,
        &[picture(30, 40)],
        (&shop, None),
        Paper::A4,
        &[],
    );
    let pages = texts(&both);
    assert_eq!(pages.len(), 2);
    let heads = pages[1].iter().filter(|t| t.1.starts_with("Photos"));
    let heads: Vec<&str> = heads.map(|t| &t.1[..]).collect();
    assert_eq!(heads, ["Photos of the watch", "Photos of the take"]);
    let pictures = both.marks()[1].iter().filter_map(|m| match m {
        Mark::Picture { place, picture } => Some((*picture, place[1])),
        _ => None,
    });
    let pictures: Vec<_> = pictures.collect();
    assert!(pictures[0].1 < pictures[1].1, "{pictures:?}");
}

/// Of values closer together than a pixel the line keeps the first, the
/// lowest, the highest and the last, in their order; of others, all.
#[test]
fn a_crowded_line_keeps_its_lowest_and_highest() {
    let mut points: Vec<(f32, f32)> = (0..100).map(|i| (7.0 + i as f32 / 200.0, 50.0)).collect();
    (points[30].1, points[60].1) = (90.0, 10.0);
    let apart = [(8.2, 1.0), (9.4, 2.0), (10.1, 3.0)];
    let all = [&points[..], &apart].concat();
    let kept = [points[0], points[30], points[60], points[99]];
    assert_eq!(take_page::thinned(&all), [&kept[..], &apart].concat());
}

/// A position too short to read is passed over: the report is made, and
/// its charts have the others under their own names.
#[test]
fn a_position_cut_short_is_passed_over() {
    let dir = take("short", &SIX[..3], "{}");
    let toml = dir.join(crate::take::MANIFEST);
    let text = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(&toml, text.replace("end_s = 50.0", "end_s = 31.0")).unwrap();
    let (readings, over) = over(&dir);
    assert_eq!((readings.len(), over.len()), (2, 2));
    assert!((over[1].from_s - 50.0).abs() < 0.1, "{}", over[1].from_s);
    let all = pages(&dir, &standard());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    let named = |t: &str| all[1].iter().filter(|l| *l == t).count();
    assert_eq!(["Dial Up", "Crown Down", "Dial Down"].map(named), [2, 2, 0]);
}

/// Of a take measured at two states of wind the page has the one the first
/// page has.
#[test]
fn the_page_has_the_state_of_wind_the_first_has() {
    let dir = take("states", &[SIX[0], SIX[1], SIX[0], SIX[1]], "{}");
    let toml = dir.join(crate::take::MANIFEST);
    let text = std::fs::read_to_string(&toml).unwrap();
    let mut parts = text.split("settle_s = 0.0\n");
    let mut states = parts.next().unwrap().to_string();
    for (wind, part) in ["0.0", "0.0", "24.0", "24.0"].into_iter().zip(parts) {
        states += &format!("settle_s = 0.0\nwind_h = {wind}\n{part}");
    }
    std::fs::write(&toml, states).unwrap();
    assert_eq!(over(&dir).0.len(), 4);
    let sheet = laid(&dir, &standard());
    let all = pages(&dir, &standard());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    let band = |m: &&Mark| matches!(m, Mark::Block { colour, .. } if *colour == colour::MEASURED);
    assert_eq!(
        sheet.marks()[1].iter().filter(band).count(),
        4,
        "two in each"
    );
    for name in ["Dial Up", "Dial Down"] {
        let on = |p: &[String]| p.iter().filter(|l| *l == name).count();
        assert_eq!((on(&all[0]), on(&all[1])), (2, 2), "{name}");
    }
}

/// A long wait in a test leaves each position a narrow stretch: its name
/// keeps its words whole, and no two lie on each other, on the chart or off
/// the page.
#[test]
fn names_over_narrow_stretches_stay_whole_and_apart() {
    const NAMES: [&str; 10] = [
        "Dial Up",
        "Dial Down",
        "Crown Up",
        "Crown Down",
        "Crown Left",
        "Crown Right",
        "4:30 Down",
        "7:30 Down",
        "10:30 Down",
        "1:30 Down",
    ];
    let stretch = |i: usize, from_s: f64| take_page::Stretch {
        name: NAMES[i].into(),
        over: OverTime {
            from_s,
            to_s: from_s + 60.0,
            rate: vec![crate::session_doc::WindowValue {
                from_s,
                to_s: from_s + 10.0,
                value: i as f64,
            }],
            amplitude: Vec::new(),
        },
    };
    let shop = Shop::default();
    for (count, wait_s) in [(6, 0.0), (6, 900.0), (10, 900.0), (10, 36_000.0)] {
        let report = standard();
        let title = example::title(&report);
        let mut parts = example::parts(&report, PositionNames::Crown);
        let Some(Part::Take(page)) = parts.last_mut() else {
            panic!("the take's page");
        };
        // The wait is before the last.
        let wait = |i: usize| if i + 1 == count { wait_s } else { 0.0 };
        page.stretches = (0..count)
            .map(|i| stretch(i, i as f64 * 60.0 + wait(i)))
            .collect();
        let sheet = draw(&title, &parts, &[], (&shop, None), Paper::A4, &[]);
        let words: Vec<&str> = NAMES.iter().flat_map(|n| n.split(' ')).collect();
        let boxes: Vec<(String, [f32; 4])> = (sheet.marks()[1].iter())
            .filter_map(|m| match m {
                Mark::Text { at, text, style } if text.split(' ').all(|w| words.contains(&w)) => {
                    let w = sheet.width(text, *style);
                    Some((text.clone(), [at.0, at.1 - 6.0, at.0 + w, at.1 + 6.0]))
                }
                _ => None,
            })
            .collect();
        let mut drawn: Vec<&str> = boxes.iter().flat_map(|b| b.0.split(' ')).collect();
        let mut all: Vec<&str> = NAMES[..count].iter().flat_map(|n| n.split(' ')).collect();
        drawn.sort_unstable();
        all.sort_unstable();
        assert_eq!(drawn, all, "{wait_s}");
        let band = sheet.marks()[1].iter().find_map(|m| match m {
            Mark::Block { place, colour } if *colour == colour::MEASURED => Some(place[1]),
            _ => None,
        });
        let chart = band.unwrap();
        for (i, (text, a)) in boxes.iter().enumerate() {
            assert!(a[3] <= chart, "{wait_s}: {text} on the chart");
            assert!(
                a[0] >= 0.0 && a[2] <= Paper::A4.size().0 - SIDE + 0.5,
                "{text}"
            );
            for (other, b) in &boxes[..i] {
                let apart = a[2] < b[0] || b[2] < a[0] || a[3] <= b[1] || b[3] <= a[1];
                assert!(apart, "{wait_s}: {text} on {other}");
            }
        }
    }
}
