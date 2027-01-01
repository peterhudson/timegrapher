//! The paper a report is drawn on: pages of text, lines and filled
//! rectangles, written as a PDF with its fonts in it, so its text can be
//! searched and copied. A page is a list of [`Mark`]s until it is written.
//! Everything is placed in design pixels, 96 to an inch, from the page's top
//! left corner.

use pdf_writer::types::{ActionType, AnnotationType, CidFontType, FontFlags, SystemInfo};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str, TextStr};
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use subsetter::GlyphRemapper;
use ttf_parser::Tag;

use crate::system_fonts::{draws, SystemFont};

/// The app's own fonts (`crates/timegrapher-app/assets/fonts/README.md`).
const REGULAR: &[u8] = include_bytes!("../../../timegrapher-app/assets/fonts/Inter-Regular.ttf");
const SEMIBOLD: &[u8] = include_bytes!("../../../timegrapher-app/assets/fonts/Inter-SemiBold.ttf");

/// Points in a design pixel.
const PT: f32 = 0.75;

/// The paper a report is made for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Paper {
    Letter,
    A4,
}

impl Paper {
    /// The paper used in the country `region` (ISO 3166, "CA"): US Letter
    /// where Unicode's CLDR lists it, else A4, also where it isn't known.
    pub fn of_region(region: Option<&str>) -> Paper {
        const LETTER: [&str; 14] = [
            "BZ", "CA", "CL", "CO", "CR", "GT", "MX", "NI", "PA", "PH", "PR", "SV", "US", "VE",
        ];
        match region {
            Some(r) if LETTER.iter().any(|l| r.eq_ignore_ascii_case(l)) => Paper::Letter,
            _ => Paper::A4,
        }
    }

    /// Width and height, design pixels.
    pub fn size(self) -> (f32, f32) {
        match self {
            Paper::Letter => (816.0, 1056.0),
            Paper::A4 => (595.28 / PT, 841.89 / PT),
        }
    }
}

/// How a piece of text is written.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub px: f32,
    pub semibold: bool,
    pub colour: u32,
}

/// One font as it is used: its glyphs so far, each with the character it
/// was written for.
struct Font<'a> {
    face: ttf_parser::Face<'a>,
    data: &'a [u8],
    /// Which of the file's faces it is.
    index: u32,
    name: String,
    used: BTreeMap<u16, char>,
}

/// A font that comes in every weight is used at regular.
const WEIGHT: (&[u8; 4], f32) = (b"wght", 400.0);

impl<'a> Font<'a> {
    /// `None` when `data` isn't a font that reads.
    fn new(data: &'a [u8], index: u32, name: &str) -> Option<Font<'a>> {
        let mut face = ttf_parser::Face::parse(data, index).ok()?;
        // `None` is a font of one weight.
        let _ = face.set_variation(Tag::from_bytes(WEIGHT.0), WEIGHT.1);
        Some(Font {
            face,
            data,
            index,
            name: name.replace(' ', ""),
            used: BTreeMap::new(),
        })
    }

    /// The font's file with only the letters used, and the number each has
    /// in it. `None` when the file can't be cut.
    fn cut(&self) -> Option<(Vec<u8>, GlyphRemapper)> {
        let mut numbers = GlyphRemapper::new();
        for &glyph in self.used.keys() {
            numbers.remap(glyph);
        }
        let weight = [(subsetter::Tag::new(WEIGHT.0), WEIGHT.1)];
        subsetter::subset_with_variations(self.data, self.index, &weight, &numbers)
            .ok()
            .map(|file| (file, numbers))
    }

    /// Thousandths of the text's size, as a PDF gives widths.
    fn milli(&self, units: f32) -> f32 {
        units * 1000.0 / f32::from(self.face.units_per_em())
    }

    /// A box has the room of a Chinese character: the small page in Settings
    /// is laid out with boxes, and the app paints it with the letters.
    fn advance(&self, glyph: u16) -> f32 {
        if glyph == 0 {
            return 1000.0;
        }
        let id = ttf_parser::GlyphId(glyph);
        self.milli(f32::from(self.face.glyph_hor_advance(id).unwrap_or(0)))
    }
}

/// Something drawn on a page, in design pixels from its top left corner.
#[derive(Debug, Clone, PartialEq)]
pub enum Mark {
    /// `at` is where its baseline starts.
    Text {
        at: (f32, f32),
        text: String,
        style: Style,
    },
    Line {
        from: (f32, f32),
        to: (f32, f32),
        width: f32,
        colour: u32,
    },
    /// Filled: x, y, width and height.
    Block { place: [f32; 4], colour: u32 },
    /// One of the report's pictures, by its number: x, y, width and height.
    Picture { place: [f32; 4], picture: usize },
}

/// A picture on a page, the right way up.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    /// Its width and height, pixels.
    pub size: [u32; 2],
    pub pixels: Pixels,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Pixels {
    /// Red, green and blue of each, from the top left: nothing is lost.
    Rgb(Vec<u8>),
    /// A JPEG file of three colours, which goes into the PDF as it is.
    Jpeg(Vec<u8>),
}

impl Picture {
    /// Its width and height, design pixels, as large as fits in `room`
    /// with its shape kept.
    pub fn fitted(&self, room: (f32, f32)) -> (f32, f32) {
        let [w, h] = self.size.map(|n| n.max(1) as f32);
        let scale = (room.0 / w).min(room.1 / h);
        (w * scale, h * scale)
    }
}

#[derive(Default)]
struct Page {
    marks: Vec<Mark>,
    /// Each link's place (x, y, width, height) and where it leads.
    links: Vec<([f32; 4], String)>,
}

/// A report being drawn.
pub struct Sheet<'a> {
    size: (f32, f32),
    /// Regular, semibold, then this computer's, in the order to ask them.
    fonts: Vec<Font<'a>>,
    pages: Vec<Page>,
    pictures: Vec<Arc<Picture>>,
    current: usize,
    /// Characters asked for that the fonts have no letter for.
    pub missing: BTreeSet<char>,
}

impl<'a> Sheet<'a> {
    /// A sheet whose letters are the app's, and `spare`'s where the app's
    /// fonts have none.
    pub fn new(paper: Paper, spare: &'a [SystemFont]) -> Sheet<'a> {
        let own = [(REGULAR, "Inter-Regular"), (SEMIBOLD, "Inter-SemiBold")]
            .map(|(data, name)| Font::new(data, 0, name).expect("the app's font reads"));
        let spare = (spare.iter()).filter_map(|f| Font::new(&f.data, f.index, &f.family));
        let mut sheet = Sheet {
            size: paper.size(),
            fonts: own.into_iter().chain(spare).collect(),
            pages: Vec::new(),
            pictures: Vec::new(),
            current: 0,
            missing: BTreeSet::new(),
        };
        sheet.add_page();
        sheet
    }

    pub fn size(&self) -> (f32, f32) {
        self.size
    }

    pub fn pages(&self) -> usize {
        self.pages.len()
    }

    /// A new page after the last, to draw on next.
    pub fn add_page(&mut self) {
        self.pages.push(Page::default());
        self.current = self.pages.len() - 1;
    }

    /// Draw next on page `n`, from 0.
    pub fn go_to(&mut self, n: usize) {
        self.current = n;
    }

    fn mark(&mut self, mark: Mark) {
        self.pages[self.current].marks.push(mark);
    }

    /// What is drawn on each page.
    pub fn marks(&self) -> Vec<&[Mark]> {
        self.pages.iter().map(|p| &p.marks[..]).collect()
    }

    /// Which font has `c`, and its glyph there: 0, an empty box, where none
    /// has.
    fn glyph(&self, c: char, style: Style) -> (usize, u16) {
        let own = usize::from(style.semibold);
        let has = |n: usize| self.fonts[n].face.glyph_index(c).map(|g| (n, g.0));
        has(own)
            .or_else(|| {
                (2..self.fonts.len())
                    .find(|&n| draws(&self.fonts[n].face, c))
                    .and_then(has)
            })
            .unwrap_or((own, 0))
    }

    /// `picture`, `w` by `h`, its top left corner at `x`, `y`.
    pub fn picture(&mut self, (x, y): (f32, f32), (w, h): (f32, f32), picture: &Arc<Picture>) {
        let has = |p: &Arc<Picture>| Arc::ptr_eq(p, picture);
        let n = self.pictures.iter().position(has).unwrap_or_else(|| {
            self.pictures.push(picture.clone());
            self.pictures.len() - 1
        });
        self.mark(Mark::Picture {
            place: [x, y, w, h],
            picture: n,
        });
    }

    /// How wide `text` is in `style`.
    pub fn width(&self, text: &str, style: Style) -> f32 {
        let advance = |c| {
            let (n, glyph) = self.glyph(c, style);
            self.fonts[n].advance(glyph)
        };
        text.chars().map(advance).sum::<f32>() * style.px / 1000.0
    }

    /// `text` from `x`, its capitals centred on the line at `y`.
    pub fn text(&mut self, (x, y): (f32, f32), text: &str, style: Style) {
        let font = &self.fonts[usize::from(style.semibold)];
        let cap = f32::from(font.face.capital_height().unwrap_or(0));
        let baseline = y + font.milli(cap) * style.px / 2000.0;
        for c in text.chars() {
            let (n, glyph) = self.glyph(c, style);
            let stands_for = if glyph == 0 {
                self.missing.insert(c);
                char::REPLACEMENT_CHARACTER
            } else {
                c
            };
            self.fonts[n].used.entry(glyph).or_insert(stands_for);
        }
        self.mark(Mark::Text {
            at: (x, baseline),
            text: text.into(),
            style,
        });
    }

    /// `text` ending at `x`.
    pub fn text_right(&mut self, (x, y): (f32, f32), text: &str, style: Style) {
        let w = self.width(text, style);
        self.text((x - w, y), text, style);
    }

    /// `text` with its middle at `x`.
    pub fn text_centred(&mut self, (x, y): (f32, f32), text: &str, style: Style) {
        let w = self.width(text, style);
        self.text((x - w / 2.0, y), text, style);
    }

    /// `text` in lines no wider than `width`, broken between words, each of
    /// its own lines kept. "6.4 ± 0.6" is never broken; a word wider than a
    /// line is.
    pub fn wrapped(&self, text: &str, width: f32, style: Style) -> Vec<String> {
        let mut out = Vec::new();
        for own in text.lines() {
            let mut line = String::new();
            for word in crate::text_report::words(own) {
                for (i, piece) in self.pieces(&word, width, style).into_iter().enumerate() {
                    let space = if line.is_empty() || i > 0 { "" } else { " " };
                    let longer = format!("{line}{space}{piece}");
                    if line.is_empty() || self.width(&longer, style) <= width {
                        line = longer;
                    } else {
                        out.push(std::mem::replace(&mut line, piece));
                    }
                }
            }
            out.push(line);
        }
        out
    }

    /// `word` whole where it fits in `width`, else cut where it must be.
    fn pieces(&self, word: &str, width: f32, style: Style) -> Vec<String> {
        if self.width(word, style) <= width {
            return vec![word.to_string()];
        }
        let mut out = vec![String::new()];
        for c in word.chars() {
            let last = out.last_mut().expect("one piece at least");
            let longer = format!("{last}{c}");
            if last.is_empty() || self.width(&longer, style) <= width {
                *last = longer;
            } else {
                out.push(c.to_string());
            }
        }
        out
    }

    /// A line between two points, `width` wide.
    pub fn line(&mut self, from: (f32, f32), to: (f32, f32), width: f32, colour: u32) {
        self.mark(Mark::Line {
            from,
            to,
            width,
            colour,
        });
    }

    /// A filled rectangle: its x, y, width and height.
    pub fn block(&mut self, place: [f32; 4], colour: u32) {
        self.mark(Mark::Block { place, colour });
    }

    /// Text at `x`, `y` that opens `url`.
    pub fn link(&mut self, (x, y): (f32, f32), text: &str, url: &str, style: Style) {
        self.text((x, y), text, style);
        let w = self.width(text, style);
        let under = y + style.px * 0.55;
        self.line((x, under), (x + w, under), style.px / 14.0, style.colour);
        let place = [x, y - style.px * 0.7, w, style.px * 1.4];
        self.pages[self.current].links.push((place, url.into()));
    }

    /// `marks` as the content of a PDF page, which counts up from its
    /// bottom. `numbers` has each font's numbers for its glyphs in the file.
    fn written(&self, marks: &[Mark], numbers: &[GlyphRemapper]) -> Vec<u8> {
        let up = |y: f32| self.size.1 - y;
        let mut c = Content::new();
        c.transform([PT, 0.0, 0.0, PT, 0.0, 0.0]);
        for m in marks {
            match m {
                Mark::Text { at, text, style } => {
                    let glyphs: Vec<_> = text.chars().map(|c| self.glyph(c, *style)).collect();
                    let [r, g, b] = rgb(style.colour);
                    c.set_fill_rgb(r, g, b);
                    c.begin_text();
                    c.next_line(at.0, up(at.1));
                    for run in glyphs.chunk_by(|a, b| a.0 == b.0) {
                        let n = run[0].0;
                        let code = |g: &(usize, u16)| {
                            let number = numbers[n].get(g.1).expect("a glyph drawn is used");
                            number.to_be_bytes()
                        };
                        let codes: Vec<u8> = run.iter().flat_map(code).collect();
                        c.set_font(Name(font_name(n).as_bytes()), style.px);
                        c.show(Str(&codes));
                    }
                    c.end_text();
                }
                Mark::Line {
                    from,
                    to,
                    width,
                    colour,
                } => {
                    let [r, g, b] = rgb(*colour);
                    c.set_stroke_rgb(r, g, b);
                    c.set_line_width(*width);
                    c.move_to(from.0, up(from.1));
                    c.line_to(to.0, up(to.1));
                    c.stroke();
                }
                Mark::Block {
                    place: [x, y, w, h],
                    colour,
                } => {
                    let [r, g, b] = rgb(*colour);
                    c.set_fill_rgb(r, g, b);
                    c.rect(*x, up(y + h), *w, *h);
                    c.fill_nonzero();
                }
                Mark::Picture {
                    place: [x, y, w, h],
                    picture,
                } => {
                    c.save_state();
                    c.transform([*w, 0.0, 0.0, *h, *x, up(y + h)]);
                    c.x_object(Name(picture_name(*picture).as_bytes()));
                    c.restore_state();
                }
            }
        }
        c.finish().to_vec()
    }

    /// The file: every page, the letters used of each font, and `title` as
    /// its name. `None` when a font's letters can't be put in it.
    pub fn pdf(&self, title: &str) -> Option<Vec<u8>> {
        let cut: Option<Vec<_>> = self.fonts.iter().map(Font::cut).collect();
        let (files, numbers): (Vec<_>, Vec<_>) = cut?.into_iter().unzip();
        let mut last = 0;
        let mut next = || {
            last += 1;
            Ref::new(last)
        };
        let mut pdf = Pdf::new();
        let (catalog, tree) = (next(), next());
        pdf.catalog(catalog)
            .pages(tree)
            .lang(TextStr("en"))
            .viewer_preferences()
            .display_doc_title(true);
        let fonts: Vec<Ref> = self.fonts.iter().map(|_| next()).collect();
        for (n, font) in self.fonts.iter().enumerate() {
            write_font(&mut pdf, font, &files[n], &numbers[n], fonts[n], &mut next)?;
        }
        let pictures: Vec<Ref> = (self.pictures.iter())
            .map(|p| write_picture(&mut pdf, p, next()))
            .collect();
        let (w, h) = (self.size.0 * PT, self.size.1 * PT);
        let mut kids = Vec::new();
        for page in &self.pages {
            let (id, content) = (next(), next());
            kids.push(id);
            let links: Vec<(Ref, _)> = page.links.iter().map(|l| (next(), l)).collect();
            for (link, ([x, y, lw, lh], url)) in &links {
                let (x, up) = (x * PT, h - y * PT);
                let mut a = pdf.annotation(*link);
                a.subtype(AnnotationType::Link)
                    .rect(Rect::new(x, up - lh * PT, x + lw * PT, up))
                    .border(0.0, 0.0, 0.0, None);
                a.action()
                    .action_type(ActionType::Uri)
                    .uri(Str(url.as_bytes()));
            }
            let mut p = pdf.page(id);
            p.parent(tree)
                .media_box(Rect::new(0.0, 0.0, w, h))
                .contents(content)
                .annotations(links.iter().map(|l| l.0));
            let mut resources = p.resources();
            let mut named = resources.fonts();
            for (n, font) in fonts.iter().enumerate() {
                named.pair(Name(font_name(n).as_bytes()), font);
            }
            named.finish();
            let mut named = resources.x_objects();
            for (n, id) in pictures.iter().enumerate() {
                named.pair(Name(picture_name(n).as_bytes()), id);
            }
            named.finish();
            resources.finish();
            p.finish();
            let body = deflated(&self.written(&page.marks, &numbers));
            pdf.stream(content, &body).filter(Filter::FlateDecode);
        }
        let count = i32::try_from(kids.len()).unwrap_or(i32::MAX);
        pdf.pages(tree).kids(kids).count(count);
        let software = crate::text_report::software();
        pdf.document_info(next())
            .title(TextStr(title))
            .creator(TextStr(&software));
        Some(pdf.finish())
    }
}

/// What the pages call font `n`.
fn font_name(n: usize) -> String {
    format!("F{n}")
}

/// What the pages call picture `n`.
fn picture_name(n: usize) -> String {
    format!("Picture{n}")
}

/// `picture` in the file as `id`.
fn write_picture(pdf: &mut Pdf, picture: &Picture, id: Ref) -> Ref {
    let (data, filter) = match &picture.pixels {
        Pixels::Rgb(rgb) => (&deflated(rgb), Filter::FlateDecode),
        Pixels::Jpeg(file) => (file, Filter::DctDecode),
    };
    let [w, h] = picture.size.map(|n| i32::try_from(n).unwrap_or(i32::MAX));
    let mut image = pdf.image_xobject(id, data);
    image.filter(filter);
    image.width(w).height(h).bits_per_component(8);
    image.color_space().device_rgb();
    id
}

fn rgb(colour: u32) -> [f32; 3] {
    [16, 8, 0].map(|shift| ((colour >> shift) & 0xff) as f32 / 255.0)
}

fn deflated(bytes: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(bytes)
        .and_then(|()| z.finish())
        .expect("writing to memory")
}

/// Six capitals that differ between two cuts of one font, as a PDF names
/// them.
fn cut_tag(file: &[u8]) -> String {
    let mut h = DefaultHasher::new();
    file.hash(&mut h);
    let n = Hasher::finish(&h);
    (0..6)
        .map(|i| char::from(b'A' + (n / 26u64.pow(i) % 26) as u8))
        .collect()
}

/// `font` in the file as `id`: `cut`, its file with only the letters used,
/// each one's width, and the character it stands for, which is what a reader
/// searches and copies. `None` when `cut` doesn't read.
fn write_font(
    pdf: &mut Pdf,
    font: &Font,
    cut: &[u8],
    numbers: &GlyphRemapper,
    id: Ref,
    next: &mut impl FnMut() -> Ref,
) -> Option<()> {
    let tables = ttf_parser::RawFace::parse(cut, 0).ok()?;
    // Letters drawn as PostScript does, which a PDF takes without the rest
    // of the font's file.
    let postscript = tables.table(Tag::from_bytes(b"CFF "));
    const IDENTITY: SystemInfo = SystemInfo {
        registry: Str(b"Adobe"),
        ordering: Str(b"Identity"),
        supplement: 0,
    };
    let [cid, descriptor, file, unicode] = [(); 4].map(|()| next());
    let name = format!("{}+{}", cut_tag(cut), font.name);
    let name = Name(name.as_bytes());
    pdf.type0_font(id)
        .base_font(name)
        .encoding_predefined(Name(b"Identity-H"))
        .descendant_font(cid)
        .to_unicode(unicode);
    let mut c = pdf.cid_font(cid);
    c.base_font(name)
        .system_info(IDENTITY)
        .font_descriptor(descriptor)
        .default_width(0.0);
    if postscript.is_some() {
        c.subtype(CidFontType::Type0);
    } else {
        c.subtype(CidFontType::Type2)
            .cid_to_gid_map_predefined(Name(b"Identity"));
    }
    let used = || (font.used.iter()).filter_map(|(&g, &c)| Some((g, numbers.get(g)?, c)));
    let mut widths = c.widths();
    for (glyph, number, _) in used() {
        widths.consecutive(number, [font.advance(glyph)]);
    }
    widths.finish();
    c.finish();
    let face = &font.face;
    let milli = |v: i16| font.milli(f32::from(v));
    let b = face.global_bounding_box();
    let mut d = pdf.font_descriptor(descriptor);
    d.name(name)
        .flags(FontFlags::NON_SYMBOLIC)
        .bbox(Rect::new(
            milli(b.x_min),
            milli(b.y_min),
            milli(b.x_max),
            milli(b.y_max),
        ))
        .italic_angle(0.0)
        .ascent(milli(face.ascender()))
        .descent(milli(face.descender()))
        .cap_height(milli(face.capital_height().unwrap_or(0)))
        .stem_v(f32::from(face.weight().to_number()) / 5.0);
    if postscript.is_some() {
        d.font_file3(file);
    } else {
        d.font_file2(file);
    }
    d.finish();
    let data = postscript.unwrap_or(cut);
    let packed = deflated(data);
    let mut stream = pdf.stream(file, &packed);
    stream.filter(Filter::FlateDecode);
    if postscript.is_some() {
        stream.pair(Name(b"Subtype"), Name(b"CIDFontType0C"));
    } else {
        let length = i32::try_from(data.len()).unwrap_or(i32::MAX);
        stream.pair(Name(b"Length1"), length);
    }
    stream.finish();
    let mut map = pdf_writer::types::UnicodeCmap::new(Name(b"Custom"), IDENTITY);
    for (_, number, c) in used() {
        map.pair(number, c);
    }
    pdf.stream(unicode, &map.finish());
    Some(())
}
