//! What the camcorder's LCD shows (doc 63): the game picker as a paused recording, then plain lists over the same
//! picture. Laid out in an 878 x 494 space. A child module of camcorder.rs, which draws the body around it.
use super::*;

const W: f32 = 878.0;
const H: f32 = 494.0;
const M: f32 = 24.0;
const ORANGE: Color32 = Color32::from_rgb(255, 154, 46);
const KEY_INK: Color32 = Color32::from_rgb(255, 176, 79);
const ALERT: Color32 = Color32::from_rgb(255, 120, 106);
const ROW: f32 = 52.0;
const LIST_TOP: f32 = 76.0;
const LIST_W: f32 = 400.0;
const LIST_BOTTOM: f32 = 442.0;
const FOOT_Y: f32 = 455.0;
const TAB_H: f32 = 62.0;

/// Clickable places of the game picker, reported as row numbers (its page has no rows).
pub const HIT_PREV: usize = 0;
pub const HIT_NEXT: usize = 1;
pub const HIT_OPEN: usize = 2;
pub const HIT_TAB: usize = 3;

/// One console's tab.
#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub name: String,
    pub games: usize,
    pub on: bool,
}

/// The game picker's screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picker {
    pub title: String,
    pub note: String,
    pub at: usize,
    pub of: usize,
    pub tabs: Vec<Tab>,
}

/// The footage behind the screen: as recorded, and out of focus behind lists.
#[derive(Clone, Copy)]
pub struct Footage {
    pub sharp: egui::TextureId,
    pub soft: egui::TextureId,
}

#[derive(Clone, Copy)]
enum Face {
    Medium,
    Semi,
    Bold,
}

impl Face {
    fn family(self) -> FontFamily {
        FontFamily::Name(match self { Face::Medium => "bm", Face::Semi => "bs", Face::Bold => "bb" }.into())
    }
}

pub fn fonts() -> [(&'static str, &'static [u8]); 3] {
    [
        ("bm", include_bytes!("../assets/Barlow-Medium.ttf")),
        ("bs", include_bytes!("../assets/Barlow-SemiBold.ttf")),
        ("bb", include_bytes!("../assets/Barlow-Bold.ttf")),
    ]
}

fn white(a: u8) -> Color32 {
    argb(a, 255, 255, 255)
}

struct Lcd<'a> {
    c: Ctx<'a>,
}

impl Lcd<'_> {
    fn job(&self, s: &str, face: Face, size: f32, c: Color32, w: f32, rows: usize) -> Arc<egui::Galley> {
        let mut job = epaint::text::LayoutJob::single_section(s.to_owned(), egui::TextFormat::simple(FontId::new(self.c.xf.s(size), face.family()), c));
        job.wrap = epaint::text::TextWrapping { max_width: (w * self.c.xf.sx).max(1.0), max_rows: rows.max(1), break_anywhere: false, overflow_character: Some('…') };
        self.c.painter.layout_job(job)
    }
    fn width(&self, s: &str, face: Face, size: f32) -> f32 {
        self.job(s, face, size, white(255), 1e5, 1).size().x / self.c.xf.sx
    }
    fn draw(&self, g: Arc<egui::Galley>, x: f32, y: f32, shade: bool) {
        let at = self.c.xf.p(x, y);
        if shade {
            let d = self.c.xf.s(1.3);
            for (dx, dy) in [(-d, 0.0), (d, 0.0), (0.0, -d), (0.0, d), (0.0, 2.0 * d)] {
                self.c.painter.galley_with_override_text_color(at + vec2(dx, dy), g.clone(), argb(120, 0, 0, 0));
            }
        }
        self.c.painter.galley(at, g, white(255));
    }
    /// One line from `x`, shaded so it reads over footage. Returns its width.
    fn text(&self, s: &str, face: Face, size: f32, c: Color32, x: f32, y: f32) -> f32 {
        let g = self.job(s, face, size, c, W - x, 1);
        let w = g.size().x / self.c.xf.sx;
        self.draw(g, x, y, true);
        w
    }
    fn right(&self, s: &str, face: Face, size: f32, c: Color32, x: f32, y: f32) {
        let g = self.job(s, face, size, c, W, 1);
        self.draw(g.clone(), x - g.size().x / self.c.xf.sx, y, true);
    }
    /// One line centered on `cy`, no wider than `w`; a long one is set smaller before it is cut.
    fn fit(&self, s: &str, face: Face, size: f32, c: Color32, x: f32, cy: f32, w: f32) {
        let natural = self.width(s, face, size);
        let size = if natural > w { (size * w / natural).max(size * 0.76) } else { size };
        let g = self.job(s, face, size, c, w, 1);
        let y = cy - g.size().y / self.c.xf.sy / 2.0;
        self.draw(g, x, y, false);
    }
    /// Wrapped text; whole lines only. Returns the height used.
    fn para(&self, s: &str, face: Face, size: f32, c: Color32, r: Rect) -> f32 {
        if s.is_empty() || r.height() < size { return 0.0; }
        let rows = (r.height() / (size * 1.22)).floor() as usize;
        let g = self.job(s, face, size, c, r.width(), rows);
        let h = g.size().y / self.c.xf.sy;
        self.draw(g, r.left(), r.top(), false);
        h
    }
    fn image(&self, tex: egui::TextureId, tint: Color32) {
        self.c.painter.image(tex, self.c.xf.r(Rect::from_min_size(pos2(0.0, 0.0), vec2(W, H))), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
    }
    fn fill(&self, x: f32, y: f32, w: f32, h: f32, c: Color32) {
        self.c.fill_rect(Rect::from_min_size(pos2(x, y), vec2(w, h)), c);
    }
    fn shade(&self, y0: f32, y1: f32, top: Color32, bottom: Color32) {
        self.c.fill_vgrad(&[pos2(0.0, y0), pos2(W, y0), pos2(W, y1), pos2(0.0, y1)], y0, y1, top, bottom);
    }
    fn battery(&self, x: f32, y: f32) {
        let pts = round_pts(Rect::from_min_size(pos2(x, y), vec2(36.0, 17.0)), 3.0);
        self.c.stroke_poly(&pts, 2.0, white(240));
        self.fill(x + 4.0, y + 4.0, 22.0, 9.0, white(240));
        self.fill(x + 38.0, y + 5.0, 3.0, 7.0, white(240));
    }
    fn chevron(&self, x: f32, y: f32, dir: f32, on: bool) {
        let pts = [pos2(x - 6.0 * dir, y - 15.0), pos2(x + 6.0 * dir, y), pos2(x - 6.0 * dir, y + 15.0)];
        self.c.lines(&pts, 8.0, argb(90, 0, 0, 0));
        self.c.lines(&pts, 4.5, white(if on { 255 } else { 90 }));
    }
    /// A footer key with its label. Both together are clickable.
    fn prompt(&self, x: &mut f32, key: &str, label: &str) {
        let x0 = *x;
        *x += self.text(key, Face::Bold, 20.0, KEY_INK, *x, FOOT_Y) + 7.0;
        *x += self.text(label, Face::Semi, 20.0, white(255), *x, FOOT_Y);
        let area = self.c.xf.r(Rect::from_min_max(pos2(x0 - 6.0, FOOT_Y - 6.0), pos2(*x + 6.0, H - 6.0)));
        PROMPTS.with(|p| p.borrow_mut().push((area, key.to_owned())));
        *x += 24.0;
    }
}

pub(super) fn paint(panel: &Ctx, view: &View, t: f32, items: &mut Vec<(Rect, usize)>) {
    let (kx, ky) = (SCREEN_R.width() / W, SCREEN_R.height() / H);
    let xf = Xf { ox: panel.xf.ox + SCREEN_R.left() * panel.xf.sx, oy: panel.xf.oy + SCREEN_R.top() * panel.xf.sy, sx: panel.xf.sx * kx, sy: panel.xf.sy * ky, ..panel.xf };
    let painter = panel.painter.with_clip_rect(panel.xf.r(SCREEN_R));
    let l = Lcd { c: Ctx { painter: &painter, xf } };
    l.fill(0.0, 0.0, W, H, Color32::from_rgb(8, 9, 12));
    let mut local = Vec::new();
    if let Some(stage) = view.splash {
        backdrop(&l, view, 150);
        splash(&l, view, t, stage);
    } else if let Some(job) = &view.job {
        backdrop(&l, view, 150);
        work(&l, view, job, t);
    } else if let Some(p) = view.picker {
        picker(&l, view, p, &mut local);
    } else {
        backdrop(&l, view, 200);
        page(&l, view, &mut local);
    }
    for (r, i) in local {
        items.push((Rect::from_min_size(pos2(SCREEN_R.left() + r.left() * kx, SCREEN_R.top() + r.top() * ky), vec2(r.width() * kx, r.height() * ky)), i));
    }
}

fn backdrop(l: &Lcd, view: &View, dark: u8) {
    if let Some(f) = view.footage { l.image(f.soft, white(255)); }
    l.fill(0.0, 0.0, W, H, argb(dark, 7, 8, 12));
}

pub fn stamp() -> String {
    jiff::Zoned::now().strftime("%b %-d %Y   %-I:%M %p").to_string().to_uppercase()
}

fn picker(l: &Lcd, view: &View, p: &Picker, hits: &mut Vec<(Rect, usize)>) {
    if let Some(f) = view.footage { l.image(f.sharp, white(255)); }
    l.shade(0.0, 110.0, argb(90, 0, 0, 0), argb(0, 0, 0, 0));
    l.shade(230.0, H - TAB_H, argb(0, 0, 0, 0), argb(170, 0, 0, 0));
    l.battery(M, 24.0);
    l.text("120 min", Face::Semi, 21.0, white(255), M + 54.0, 20.0);
    if p.of > 0 { l.right(&format!("{}/{}", p.at + 1, p.of), Face::Semi, 21.0, white(255), W - M, 20.0); }
    if view.close_in.is_none() {
        l.chevron(34.0, 226.0, -1.0, p.of > 1);
        l.chevron(W - 34.0, 226.0, 1.0, p.of > 1);
    }
    l.text(&p.title, Face::Bold, 62.0, white(255), 62.0, 300.0);
    l.text(&p.note, Face::Semi, 21.0, white(255), 64.0, 378.0);
    let top = H - TAB_H;
    l.fill(0.0, top, W, TAB_H, argb(222, 10, 12, 16));
    let n = p.tabs.len().max(1) as f32;
    for (i, tab) in p.tabs.iter().enumerate() {
        let (x, w) = (W / n * i as f32, W / n);
        let ink = if tab.on { white(255) } else { white(150) };
        let count = format!("{} {}", tab.games, if tab.games == 1 { "game" } else { "games" });
        let (a, b) = (l.width(&tab.name, Face::Semi, 25.0), l.width(&count, Face::Medium, 17.0));
        let at = x + (w - a - b - 13.0) / 2.0;
        l.fit(&tab.name, Face::Semi, 25.0, ink, at, top + 29.0, a + 2.0);
        l.fit(&count, Face::Medium, 17.0, ink.gamma_multiply(0.8), at + a + 13.0, top + 30.0, b + 2.0);
        if i > 0 { l.fill(x, top, 1.0, TAB_H, white(46)); }
        if tab.on { l.fill(x, H - 5.0, w, 5.0, ORANGE); }
        hits.push((Rect::from_min_size(pos2(x, top), vec2(w, TAB_H)), HIT_TAB + i));
    }
    hits.push((Rect::from_min_size(pos2(0.0, 150.0), vec2(76.0, 150.0)), HIT_PREV));
    hits.push((Rect::from_min_size(pos2(W - 76.0, 150.0), vec2(76.0, 150.0)), HIT_NEXT));
    hits.push((Rect::from_min_max(pos2(76.0, 60.0), pos2(W - 76.0, top)), HIT_OPEN));
}

fn head(l: &Lcd, title: &str, right: &str) {
    let w = l.width(right, Face::Semi, 21.0);
    let g = l.job(title.trim_end_matches([':', ' ']), Face::Bold, 27.0, white(255), W - 3.0 * M - w, 1);
    l.draw(g, M, 15.0, false);
    l.right(right, Face::Semi, 21.0, white(255), W - M, 20.0);
}

fn foot(l: &Lcd, view: &View) {
    let mut x = M;
    if let Some(s) = view.close_in {
        l.text(&format!("Closing in {s} s"), Face::Semi, 20.0, white(255), x, FOOT_Y);
    } else {
        if !view.items.is_empty() { l.prompt(&mut x, "A", "Select"); }
        l.prompt(&mut x, "B", "Back");
        if view.main { l.prompt(&mut x, "START/STOP", "Play"); }
        if view.consoles { l.prompt(&mut x, "LB RB", "Console"); }
    }
    l.right(&stamp(), Face::Semi, 20.0, white(255), W - M, FOOT_Y);
}

/// A row's name and the value shown at its right end.
pub fn row_parts(text: &str, values: bool) -> (&str, &str) {
    let text = text.strip_prefix("> ").unwrap_or(text);
    if values { text.split_once(": ").unwrap_or((text, "")) } else { (text, "") }
}

/// A name too long for its place loses the note in brackets at its end; the details show it whole.
fn short<'a>(l: &Lcd, s: &'a str, face: Face, size: f32, w: f32) -> &'a str {
    if l.width(s, face, size) <= w { s } else { s.split_once(" (").map_or(s, |(name, _)| name) }
}

/// The first row shown so that `sel` is in view, `fit` rows at a time.
fn first_row(sel: usize, n: usize, fit: usize) -> usize {
    sel.saturating_sub(fit / 2).min(n.saturating_sub(fit))
}

fn page(l: &Lcd, view: &View, hits: &mut Vec<(Rect, usize)>) {
    head(l, if view.main { "Menu" } else { view.title }, view.context);
    foot(l, view);
    let n = view.items.len();
    let mut top = LIST_TOP;
    let mut width = LIST_W;
    if let Some(body) = &view.body {
        let bottom = LIST_BOTTOM - n.min(3) as f32 * ROW;
        let used = l.para(body, Face::Medium, 20.0, white(235), Rect::from_min_max(pos2(M, top), pos2(W - M, bottom)));
        if let Some(mono) = &view.mono {
            let y = top + used + 14.0;
            l.fill(M, y, 4.0, bottom - y, ALERT);
            l.para(mono, Face::Medium, 18.0, white(235), Rect::from_min_max(pos2(M + 16.0, y), pos2(W - M, bottom)));
        }
        top = bottom + 4.0;
        width = W - 2.0 * M;
    }
    if n == 0 { return; }
    let fit = (((LIST_BOTTOM - top) / ROW) as usize).max(1);
    let first = first_row(view.sel, n, fit);
    let shown = fit.min(n - first);
    for i in first..first + shown {
        let (text, on) = view.items[i];
        let (r, sel) = (Rect::from_min_size(pos2(M, top + (i - first) as f32 * ROW), vec2(width, ROW)), i == view.sel);
        if sel {
            l.fill(r.left(), r.top(), r.width(), r.height(), white(24));
            l.fill(r.left(), r.top(), 5.0, r.height(), ORANGE);
        } else {
            l.fill(r.left(), r.bottom() - 1.0, r.width(), 1.0, white(31));
        }
        let ink = if !on { white(95) } else if sel { white(255) } else { white(208) };
        let (name, value) = row_parts(text, view.values);
        let value = if text.starts_with("> ") { "in use" } else { value };
        let value = short(l, value, Face::Medium, 20.0, width * 0.5);
        let vw = l.width(value, Face::Medium, 20.0).min(width * 0.5);
        if vw > 0.0 { l.fit(value, Face::Medium, 20.0, ink.gamma_multiply(0.85), r.right() - 14.0 - vw, r.center().y, vw + 1.0); }
        let (face, room) = (if sel { Face::Bold } else { Face::Semi }, width - 36.0 - if vw > 0.0 { vw + 12.0 } else { 0.0 });
        l.fit(short(l, name, face, 25.0, room), face, 25.0, ink, r.left() + 18.0, r.center().y, room);
        hits.push((r, i));
    }
    let mark = |y: f32, d: f32| l.c.lines(&[pos2(M + width / 2.0 - 7.0, y - 4.0 * d), pos2(M + width / 2.0, y + 3.0 * d), pos2(M + width / 2.0 + 7.0, y - 4.0 * d)], 2.5, white(200));
    if first > 0 { mark(top - 8.0, -1.0); }
    if first + shown < n { mark(top + shown as f32 * ROW + 7.0, 1.0); }
    if view.body.is_none() { details(l, view); }
}

fn details(l: &Lcd, view: &View) {
    let Some((text, on)) = view.items.get(view.sel).copied() else { return };
    let (x, right) = (470.0, W - M);
    let area = |y: f32| Rect::from_min_max(pos2(x, y), pos2(right, LIST_BOTTOM));
    let mut y = 80.0;
    y += l.para(row_parts(text, view.values).0, Face::Bold, 34.0, white(255), Rect::from_min_size(pos2(x, y), vec2(right - x, 86.0))) + 7.0;
    if !on { y += l.para("Not available", Face::Semi, 20.0, ALERT, area(y)) + 7.0; }
    let info = if view.info.is_empty() { view.hint } else { view.info };
    y += l.para(info, Face::Medium, 20.0, white(235), area(y)) + 14.0;
    for rec in view.records {
        if y + 34.0 > LIST_BOTTOM { break; }
        let (a, b) = rec.split_once(": ").unwrap_or((rec, ""));
        if let Some(name) = a.strip_prefix('#') {
            y += 4.0 + l.para(&if b.is_empty() { name.to_owned() } else { format!("{name}  {b}") }, Face::Bold, 18.0, KEY_INK, area(y + 4.0)) + 5.0;
            continue;
        }
        l.fill(x, y, right - x, 1.0, white(43));
        let split = if b.is_empty() { right - x } else { (right - x) * 0.42 };
        let ha = l.para(a, Face::Medium, 19.0, white(235), Rect::from_min_max(pos2(x, y + 7.0), pos2(x + split, LIST_BOTTOM)));
        let left = (right - l.width(b, Face::Medium, 19.0) - 1.0).max(x + split + 10.0);
        let hb = l.para(b, Face::Medium, 19.0, white(180), Rect::from_min_max(pos2(left, y + 7.0), pos2(right + 1.0, LIST_BOTTOM)));
        y += ha.max(hb) + 13.0;
    }
}

/// How far a job is, 0..1, once it counts its steps.
pub fn share(job: &JobView) -> Option<f32> {
    if job.ended == Some(true) { return Some(1.0); }
    job.progress.filter(|(_, b)| *b > 0).map(|(a, b)| (a as f32 / b as f32).min(1.0))
}

fn bar(l: &Lcd, y: f32, k: Option<f32>, t: f32, c: Color32) {
    let (x, w) = (66.0, W - 132.0);
    l.fill(x, y, w, 8.0, white(51));
    match k {
        Some(k) => l.fill(x, y, w * k, 8.0, c),
        None => {
            let a = ((t * 0.45) % 1.0) * 1.3 - 0.3;
            let (a, b) = (a.max(0.0), (a + 0.3).min(1.0));
            if b > a { l.fill(x + w * a, y, w * (b - a), 8.0, c); }
        }
    }
}

fn work(l: &Lcd, view: &View, job: &JobView, t: f32) {
    let failed = job.ended == Some(false);
    head(l, job.building.unwrap_or(job.title), "");
    let live = job.ended.is_none();
    l.right(if live { "REC" } else { "STBY" }, Face::Semi, 21.0, white(255), W - M, 20.0);
    if live && jiff::Timestamp::now().subsec_millisecond() < 650 {
        l.c.fill_ellipse(Rect::from_min_size(pos2(W - M - l.width("REC", Face::Semi, 21.0) - 25.0, 25.0), vec2(15.0, 15.0)), Color32::from_rgb(240, 55, 46));
    }
    let building = job.building.is_some() || job.ended.is_some();
    let k = if building { share(job) } else { None };
    let lines: Vec<&str> = job.lines.iter().rev().map(|s| s.trim()).filter(|s| !s.is_empty()).take(8).collect();
    let big = match (failed, k) {
        (true, _) => "Stopped".to_owned(),
        (_, Some(k)) => format!("{}%", (k * 100.0).floor()),
        _ => clock(job.elapsed),
    };
    l.text(&big, Face::Bold, 86.0, white(255), 62.0, 100.0);
    let step = if let Some((what, secs)) = job.fetch_wait {
        format!("Waiting {}: {what}", clock(secs))
    } else if failed {
        "The build failed".to_owned()
    } else if job.ended == Some(true) {
        format!("Built in {}", clock(job.built_secs.unwrap_or(job.elapsed)))
    } else if let Some(w) = job.waiting {
        format!("Waiting {}: {w}", clock(job.wait_secs))
    } else if building {
        match job.progress { Some((a, b)) if b > 0 => format!("Compiling, {a} of {b} build steps"), _ => format!("Compiling, {} crates so far", job.compiled) }
    } else if !job.stage.is_empty() {
        job.stage.to_owned()
    } else {
        lines.first().map_or("Starting...", |s| *s).to_owned()
    };
    let g = l.job(&step, Face::Semi, 25.0, white(255), W - 132.0, 1);
    l.draw(g, 66.0, 212.0, true);
    bar(l, 258.0, k, t, if failed { ALERT } else { ORANGE });
    let area = |y: f32| Rect::from_min_max(pos2(66.0, y), pos2(W - 66.0, 446.0));
    let mut y = 284.0;
    let note = if job.fetch_wait.is_some() {
        "git stops by itself if nothing arrives for 30 s. Canceling keeps the last fetched version.".to_owned()
    } else if live && job.waiting.is_some() {
        job.wait_who.unwrap_or("It continues by itself once that build ends.").to_owned()
    } else if building {
        let mut s = format!("{} so far", clock(job.elapsed));
        if !job.commit.is_empty() { s += &format!(", at {}", job.commit); }
        if job.warnings > 0 { s += &format!(", {} {}", job.warnings, if job.warnings == 1 { "warning" } else { "warnings" }); }
        if live && !job.now.is_empty() { s += &format!("\n{}", job.now); }
        s
    } else {
        String::new()
    };
    y += l.para(&note, Face::Medium, 20.0, white(200), area(y)) + 10.0;
    if !job.error.is_empty() {
        l.fill(66.0, y, 4.0, 446.0 - y, ALERT);
        l.para(&job.error.join("\n"), Face::Medium, 18.0, white(235), Rect::from_min_max(pos2(82.0, y), pos2(W - 66.0, 446.0)));
    } else if !building {
        for (i, s) in lines.iter().skip(1).enumerate() {
            if y + 24.0 > 446.0 { break; }
            let g = l.job(s, Face::Medium, 18.0, white((190 - i as i32 * 24).max(70) as u8), W - 132.0, 1);
            l.draw(g, 66.0, y, false);
            y += 24.0;
        }
    }
    let mut x = M;
    if let Some(s) = view.close_in {
        l.text(&format!("Closing in {s} s"), Face::Semi, 20.0, white(255), x, FOOT_Y);
    } else if (job.waiting.is_some() && live) || job.fetch_wait.is_some() {
        l.prompt(&mut x, "B", if view.cancel_armed { "Again to cancel" } else { "Cancel" });
    }
    l.right(&stamp(), Face::Semi, 20.0, white(255), W - M, FOOT_Y);
}

fn splash(l: &Lcd, view: &View, t: f32, stage: &str) {
    l.battery(M, 24.0);
    l.text("120 min", Face::Semi, 21.0, white(255), M + 54.0, 20.0);
    if view.splash_secs >= 3.0 { l.right(&clock(view.splash_secs), Face::Semi, 21.0, white(255), W - M, 20.0); }
    l.text("Skate launcher", Face::Bold, 62.0, white(255), 62.0, 178.0);
    let g = l.job(stage, Face::Semi, 22.0, white(255), W - 132.0, 1);
    l.draw(g, 66.0, 262.0, true);
    bar(l, 304.0, None, t, ORANGE);
    if let Some(armed) = view.splash_skip {
        let mut x = M;
        l.prompt(&mut x, "B", if armed { "Again to skip" } else { "Skip the check" });
    }
    l.right(&stamp(), Face::Semi, 20.0, white(255), W - M, FOOT_Y);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_splits_its_value_only_where_values_are_shown() {
        assert_eq!(row_parts("Resolution: 2560 x 1440", true), ("Resolution", "2560 x 1440"));
        assert_eq!(row_parts("Recomp: get the newest build", false), ("Recomp: get the newest build", ""));
        assert_eq!(row_parts("> hails-additions", false), ("hails-additions", ""));
        assert_eq!(row_parts("Exit", true), ("Exit", ""));
    }

    #[test]
    fn the_selected_row_stays_in_view() {
        for n in 1..20 {
            for sel in 0..n {
                let first = first_row(sel, n, 7);
                assert!(first <= sel && sel < first + 7 && first + 7.min(n) <= n, "{sel} of {n}: {first}");
            }
        }
    }
}
