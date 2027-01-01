//! The window. Work runs beside it, so it never stands still.
use crate::art::{self, Area, SheetOptions};
use crate::check::{self, Report};
use eframe::egui::{self, Align2, Color32, FontFamily, FontId, Rect, RichText, Sense, Ui, pos2, vec2};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

const ORANGE: Color32 = Color32::from_rgb(255, 154, 46);
const ALERT: Color32 = Color32::from_rgb(255, 120, 106);
const INK: Color32 = Color32::from_rgb(240, 240, 238);
const SOFT: Color32 = Color32::from_rgb(178, 178, 180);
const LINE: Color32 = Color32::from_rgba_premultiplied(40, 40, 42, 40);

macro_rules! asset {
    ($name:literal) => {
        include_bytes!(concat!("../../skate-launcher/assets/", $name))
    };
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    New,
    Check,
    Deck,
    Sheet,
}

const TOOLS: [(Tool, &str, &str); 4] = [
    (Tool::New, "New mod", "Makes a folder with everything a mod needs. Change it from there."),
    (Tool::Check, "Check a mod", "Reads a mod the way the game does and tells you what to fix."),
    (Tool::Deck, "Board picture", "Turns an upright picture, nose at the top, into art for your board."),
    (Tool::Sheet, "Moving picture", "Turns a GIF or a folder of pictures into art that moves."),
];

enum Done {
    Made(PathBuf),
    Checked(PathBuf, Report),
    Art { out: PathBuf, field: &'static str, lua: String, preview: egui::ColorImage, play: Option<art::Play> },
    Failed(String),
}

struct App {
    tool: Tool,
    source: Option<PathBuf>,
    name: String,
    author: String,
    parent: Option<PathBuf>,
    area: Area,
    sheet: SheetOptions,
    work: Option<Receiver<Done>>,
    done: Option<Done>,
    picture: Option<egui::TextureHandle>,
    back: egui::TextureHandle,
    snapshot: Option<(PathBuf, u32)>,
}

fn semi(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semi".into()))
}

fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

fn style(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (name, bytes) in [("medium", &asset!("Barlow-Medium.ttf")[..]), ("semi", &asset!("Barlow-SemiBold.ttf")[..]), ("bold", &asset!("Barlow-Bold.ttf")[..])] {
        fonts.font_data.insert(name.into(), egui::FontData::from_static(bytes).into());
        let mut family = vec![name.to_owned()];
        family.extend(fonts.families[&FontFamily::Proportional].iter().cloned());
        fonts.families.insert(FontFamily::Name(name.into()), family);
    }
    fonts.families.get_mut(&FontFamily::Proportional).expect("default").insert(0, "medium".into());
    ctx.set_fonts(fonts);
    ctx.set_visuals(egui::Visuals::dark());
    ctx.style_mut(|s| {
        s.text_styles.insert(egui::TextStyle::Body, FontId::proportional(18.0));
        s.text_styles.insert(egui::TextStyle::Button, semi(18.0));
        s.text_styles.insert(egui::TextStyle::Monospace, FontId::monospace(15.0));
        s.spacing.item_spacing = vec2(12.0, 10.0);
        s.spacing.button_padding = vec2(16.0, 8.0);
        s.spacing.slider_width = 240.0;
        let v = &mut s.visuals;
        v.override_text_color = Some(INK);
        v.selection.bg_fill = ORANGE.gamma_multiply(0.45);
        v.extreme_bg_color = Color32::from_black_alpha(150);
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = 2.0.into();
            w.weak_bg_fill = Color32::from_white_alpha(16);
            w.bg_fill = Color32::from_white_alpha(40);
            w.bg_stroke = egui::Stroke::NONE;
            w.expansion = 0.0;
        }
        v.widgets.hovered.weak_bg_fill = Color32::from_white_alpha(34);
        v.widgets.active.weak_bg_fill = ORANGE.gamma_multiply(0.5);
        v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, ORANGE);
    });
}

/// The launcher's street still, blurred by shrinking it.
fn backdrop(ctx: &egui::Context) -> egui::TextureHandle {
    let small = image::load_from_memory(asset!("skate3.png")).map(|i| i.resize_exact(56, 34, image::imageops::FilterType::Triangle).into_rgba8());
    let picture = small.map_or_else(
        |_| egui::ColorImage::filled([1, 1], Color32::BLACK),
        |i| egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i),
    );
    ctx.load_texture("backdrop", picture, egui::TextureOptions::LINEAR)
}

fn preview(out: &Path) -> egui::ColorImage {
    image::open(out).map_or_else(
        |_| egui::ColorImage::filled([1, 1], Color32::TRANSPARENT),
        |i| {
            let i = i.thumbnail(2048, 2048).into_rgba8();
            egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i)
        },
    )
}

fn show_in_folder(path: &Path) {
    let folder = if path.is_dir() { path } else { path.parent().unwrap_or(path) };
    let opener = if cfg!(windows) { "explorer.exe" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let _ = std::process::Command::new(opener).arg(folder).spawn();
}

impl App {
    fn new(ctx: &egui::Context, args: &[String]) -> Self {
        style(ctx);
        let mut app = Self {
            tool: Tool::New,
            source: None,
            name: String::new(),
            author: String::new(),
            parent: None,
            area: Area::Graphic,
            sheet: SheetOptions { area: Some(Area::Graphic), ..Default::default() },
            work: None,
            done: None,
            picture: None,
            back: backdrop(ctx),
            snapshot: None,
        };
        if let [flag, out, rest @ ..] = args
            && flag == "--snapshot"
        {
            app.snapshot = Some((out.into(), 0));
            let page = rest.first().map_or("new", String::as_str);
            app.tool = match page {
                "check" => Tool::Check,
                "deck" => Tool::Deck,
                "sheet" => Tool::Sheet,
                _ => Tool::New,
            };
            if let Some(source) = rest.get(1) {
                app.take(source.into(), ctx);
            }
        }
        app
    }

    fn start(&mut self, ctx: &egui::Context, job: impl FnOnce() -> Done + Send + 'static) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(job());
            ctx.request_repaint();
        });
        (self.work, self.done, self.picture) = (Some(rx), None, None);
    }

    /// A file or folder was picked or dropped.
    fn take(&mut self, path: PathBuf, ctx: &egui::Context) {
        if self.work.is_some() {
            return;
        }
        self.done = None;
        if self.tool == Tool::New {
            self.parent = Some(if path.is_dir() { path } else { path.parent().map(Path::to_owned).unwrap_or_default() });
            return;
        }
        self.source = Some(path);
        self.go(ctx);
    }

    fn go(&mut self, ctx: &egui::Context) {
        let Some(source) = self.source.clone() else { return };
        let area = self.area;
        match self.tool {
            Tool::New => {}
            Tool::Check => self.start(ctx, move || {
                let report = check::check(&source);
                Done::Checked(source, report)
            }),
            Tool::Deck => self.start(ctx, move || {
                let out = art::beside(&source, area.name());
                match art::deck(&source, &out, area) {
                    Ok(lua) => Done::Art { preview: preview(&out), out, field: area.name(), lua, play: None },
                    Err(e) => Done::Failed(e),
                }
            }),
            Tool::Sheet => {
                let options = SheetOptions { area: Some(area), ..self.sheet };
                self.start(ctx, move || {
                    let out = art::beside(&source, "sheet");
                    match art::sheet(&source, &out, &options) {
                        Ok(made) => Done::Art { preview: preview(&out), out, field: area.name(), lua: made.lua, play: Some(made.play) },
                        Err(e) => Done::Failed(e),
                    }
                });
            }
        }
    }

    fn menu(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Mod kit").font(bold(30.0)));
        ui.add_space(14.0);
        for (tool, name, _) in TOOLS {
            let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, self.tool == tool, name));
            let paint = ui.painter();
            let on = self.tool == tool;
            if on || response.hovered() || response.has_focus() {
                paint.rect_filled(rect, 0.0, Color32::from_white_alpha(if on { 30 } else { 14 }));
            }
            if on {
                paint.rect_filled(Rect::from_min_size(rect.min, vec2(4.0, rect.height())), 0.0, ORANGE);
            }
            paint.text(pos2(rect.left() + 18.0, rect.center().y), Align2::LEFT_CENTER, name, semi(20.0), if on { Color32::WHITE } else { SOFT });
            ui.add_space(-10.0);
            ui.painter().hline(rect.x_range(), rect.bottom(), egui::Stroke::new(1.0_f32, LINE));
            if response.clicked() && !on && self.work.is_none() {
                self.tool = tool;
                (self.source, self.done, self.picture) = (None, None, None);
            }
        }
    }

    fn page(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let (_, name, about) = TOOLS.into_iter().find(|t| t.0 == self.tool).expect("a tool");
        ui.label(RichText::new(name).font(bold(30.0)));
        ui.label(RichText::new(about).color(SOFT));
        ui.add_space(12.0);
        ui.add_enabled_ui(self.work.is_none(), |ui| match self.tool {
            Tool::New => self.new_mod(ui, &ctx),
            Tool::Check => {
                ui.horizontal(|ui| {
                    if ui.button("Choose a mod folder").clicked()
                        && let Some(p) = rfd::FileDialog::new().set_title("The mod's folder").pick_folder()
                    {
                        self.take(p, &ctx);
                    }
                    if ui.button("Choose a ZIP").clicked()
                        && let Some(p) = rfd::FileDialog::new().set_title("The mod's ZIP").add_filter("ZIP", &["zip"]).pick_file()
                    {
                        self.take(p, &ctx);
                    }
                    if self.source.is_some() && ui.button("Check again").clicked() {
                        self.go(&ctx);
                    }
                });
            }
            Tool::Deck | Tool::Sheet => self.art(ui, &ctx),
        });
        ui.add_space(10.0);
        if self.work.is_some() {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().color(ORANGE));
                ui.label("Working on it");
            });
        } else if self.done.is_some() {
            self.result(ui, &ctx);
        } else if self.tool != Tool::New {
            ui.label(RichText::new("You can also drop it on this window.").color(SOFT));
        }
    }

    fn new_mod(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        egui::Grid::new("new").num_columns(2).spacing([20.0, 12.0]).show(ui, |ui| {
            let field = |ui: &mut Ui, label: &str, text: &mut String, hint: &str| {
                let l = ui.label(label);
                ui.add(egui::TextEdit::singleline(text).hint_text(RichText::new(hint).color(Color32::from_gray(105))).desired_width(340.0).margin(vec2(10.0, 8.0))).labelled_by(l.id);
                ui.end_row();
            };
            field(ui, "Name", &mut self.name, "My first mod");
            field(ui, "Made by", &mut self.author, "Your name");
            ui.horizontal(|ui| {
                ui.set_min_height(38.0);
                ui.label("Goes in");
            });
            ui.horizontal(|ui| {
                if ui.button("Choose").clicked()
                    && let Some(p) = rfd::FileDialog::new().set_title("The folder to make it in, such as the game's mods folder").pick_folder()
                {
                    self.parent = Some(p);
                }
                let place = self.parent.as_ref().map_or("The game's mods folder is a good place".into(), |p| p.display().to_string());
                ui.add(egui::Label::new(RichText::new(place).color(SOFT)).truncate());
            });
            ui.end_row();
        });
        ui.add_space(4.0);
        let ready = !self.name.trim().is_empty() && self.parent.is_some();
        if ui.add_enabled(ready, egui::Button::new("Make the mod")).clicked()
            && let Some(parent) = self.parent.clone()
        {
            let (name, author) = (self.name.clone(), self.author.clone());
            self.start(ctx, move || match crate::starter::make(&parent, &name, &author, skate_mods::SKATE3) {
                Ok(made) => Done::Made(made),
                Err(e) => Done::Failed(e),
            });
        }
    }

    fn art(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            ui.set_min_height(38.0);
            ui.label("For the");
            ui.selectable_value(&mut self.area, Area::Graphic, "underside");
            ui.selectable_value(&mut self.area, Area::Grip, "top");
        });
        if self.tool == Tool::Sheet {
            egui::Grid::new("sheet").num_columns(2).spacing([20.0, 8.0]).show(ui, |ui| {
                let mut row = |label: &str, slider: egui::Slider<'_>, value: String| {
                    let name = ui.label(label);
                    ui.horizontal(|ui| {
                        ui.add(slider.show_value(false)).labelled_by(name.id);
                        ui.label(value);
                    });
                    ui.end_row();
                };
                let (size, along, frames) = (self.sheet.size, self.sheet.along, self.sheet.frames);
                row("Width on the board", egui::Slider::new(&mut self.sheet.size, 0.1..=1.0), format!("{:.0}%", size * 100.0));
                row("Nose to tail", egui::Slider::new(&mut self.sheet.along, 0.0..=1.0), format!("{:.0}%", along * 100.0));
                row("Most frames", egui::Slider::new(&mut self.sheet.frames, 2..=256), frames.to_string());
            });
        }
        ui.horizontal(|ui| {
            let sheet = self.tool == Tool::Sheet;
            if ui.button(if sheet { "Choose a GIF" } else { "Choose a picture" }).clicked() {
                let kinds: &[&str] = if sheet { &["gif"] } else { &["png", "jpg", "jpeg", "webp"] };
                if let Some(p) = rfd::FileDialog::new().add_filter("Pictures", kinds).pick_file() {
                    self.take(p, ctx);
                }
            }
            if sheet
                && ui.button("Choose a folder of pictures").clicked()
                && let Some(p) = rfd::FileDialog::new().pick_folder()
            {
                self.take(p, ctx);
            }
            if self.source.is_some() && ui.button("Make it again").clicked() {
                self.go(ctx);
            }
        });
    }

    fn result(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        match self.done.as_ref().expect("checked by the caller") {
            Done::Failed(e) => {
                ui.label(RichText::new(e).color(ALERT));
            }
            Done::Made(folder) => {
                ui.label(RichText::new(format!("Made {}", folder.display())).font(semi(18.0)));
                ui.label(RichText::new("Open main.lua to change it. In the game's mod menu, Reload from disk shows your changes.").color(SOFT));
                if ui.button("Open the folder").clicked() {
                    show_in_folder(folder);
                }
            }
            Done::Checked(source, report) => {
                let name = source.file_name().unwrap_or_default().to_string_lossy();
                let (count, hints) = (report.problems.len(), report.hints.len());
                let head = match (count, hints) {
                    (0, 0) => format!("{name}: no mistakes found"),
                    (0, _) => format!("{name}: it works, {hints} to look at"),
                    _ => format!("{name}: {count} to fix, {hints} to look at"),
                };
                ui.label(RichText::new(head).font(semi(22.0)));
                egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
                    for (kind, color, lines) in [("Fix", ALERT, &report.problems), ("Look at", ORANGE, &report.hints)] {
                        for line in lines {
                            ui.horizontal_top(|ui| {
                                ui.add_sized([64.0, 22.0], egui::Label::new(RichText::new(kind).font(semi(18.0)).color(color)));
                                ui.add(egui::Label::new(line).wrap());
                            });
                        }
                    }
                });
            }
            Done::Art { out, field, lua, preview, play } => {
                let line = format!("{field} = {lua},");
                ui.label(RichText::new(format!("Made {}", out.file_name().unwrap_or_default().to_string_lossy())).font(semi(18.0)));
                ui.label(RichText::new("Put it in your mod's folder, and this line in main.lua, inside deck = { ... }").color(SOFT));
                ui.add(egui::Label::new(RichText::new(&line).monospace()).wrap());
                ui.horizontal(|ui| {
                    if ui.button("Copy the line").clicked() {
                        ctx.copy_text(line.clone());
                    }
                    if ui.button("Open the folder").clicked() {
                        show_in_folder(out);
                    }
                });
                let texture = self.picture.get_or_insert_with(|| ctx.load_texture("preview", preview.clone(), egui::TextureOptions::LINEAR));
                let part = play.map_or(Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), |p| {
                    let frame = (ctx.input(|i| i.time) * f64::from(p.fps)) as u64 % u64::from(p.frames);
                    let cell = vec2(1.0 / p.columns as f32, 1.0 / p.rows as f32);
                    let at = vec2((frame % u64::from(p.columns)) as f32, (frame / u64::from(p.columns)) as f32);
                    ctx.request_repaint_after(std::time::Duration::from_secs_f32(1.0 / p.fps));
                    Rect::from_min_size((at * cell).to_pos2(), cell)
                });
                let whole = texture.size_vec2() * part.size();
                let room = ui.available_size();
                let (area, _) = ui.allocate_exact_size(whole * (room.x / whole.x).min(room.y / whole.y).min(1.5), Sense::hover());
                if play.is_some() {
                    ui.painter().rect_filled(area, 0.0, Color32::from_white_alpha(22));
                }
                ui.painter().image(texture.id(), area, part, Color32::WHITE);
            }
        }
    }

    fn take_snapshot(&mut self, ctx: &egui::Context) {
        let Some((out, frame)) = &mut self.snapshot else { return };
        ctx.request_repaint();
        let shot = ctx.input(|i| i.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        if let Some(shot) = shot {
            let bytes: Vec<u8> = shot.pixels.iter().flat_map(|p| p.to_array()).collect();
            let saved = image::save_buffer(&*out, &bytes, shot.width() as u32, shot.height() as u32, image::ColorType::Rgba8);
            std::process::exit(i32::from(saved.is_err()));
        }
        if self.work.is_none() {
            *frame += 1;
            if *frame == 6 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if let Some(done) = self.work.as_ref().and_then(|w| w.try_recv().ok()) {
            (self.work, self.done) = (None, Some(done));
        }
        let dropped = ctx.input(|i| i.raw.dropped_files.iter().find_map(|f| f.path.clone()));
        if let Some(path) = dropped {
            self.take(path, ctx);
        }
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
            let all = ui.max_rect();
            ui.painter().image(self.back.id(), all, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::from_gray(70));
            ui.painter().rect_filled(all, 0.0, Color32::from_black_alpha(110));
            let inside = all.shrink2(vec2(34.0, 28.0));
            let (left, right) = inside.split_left_right_at_x(inside.left() + 250.0);
            ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| self.menu(ui));
            ui.scope_builder(egui::UiBuilder::new().max_rect(right.with_min_x(right.left() + 40.0)), |ui| self.page(ui));
        });
        self.take_snapshot(ctx);
    }
}

pub fn run(args: &[String]) -> Result<(), String> {
    let viewport = egui::ViewportBuilder::default().with_title("Rusty Trucks mod kit").with_inner_size([1040.0, 660.0]).with_min_inner_size([860.0, 560.0]).with_drag_and_drop(true);
    let options = eframe::NativeOptions { viewport, centered: true, ..Default::default() };
    let args = args.to_vec();
    eframe::run_native("Rusty Trucks mod kit", options, Box::new(move |cc| Ok(Box::new(App::new(&cc.egui_ctx, &args))))).map_err(|e| e.to_string())
}
