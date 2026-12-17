// The window, in the Kojuro skin's colours: the packs to convert (several, the first wins a ground both have; added
// with Choose, by dropping folders on the window or by pasting a path), where to save, one button, then a done screen.
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CursorIcon, Event, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2,
    Rect, Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions,
};
use rfd::{MessageButtons, MessageDialog, MessageDialogResult};
use stadium_pack_converter as conv;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};

// Kojuro design system (FM27's own tokens): page, tile, hover, secondary button, lines, inks, the cyan accent
const BG: Color32 = Color32::from_rgb(21, 23, 26);
const TILE: Color32 = Color32::from_rgb(30, 33, 41);
const TILE_HOVER: Color32 = Color32::from_rgb(46, 49, 56);
const BUTTON: Color32 = Color32::from_rgb(48, 49, 51);
const BUTTON_LINE: Color32 = Color32::from_rgb(89, 90, 92);
const LINE: Color32 = Color32::from_rgb(52, 55, 62);
const TEXT1: Color32 = Color32::from_rgb(235, 235, 235);
const TEXT2: Color32 = Color32::from_rgb(183, 183, 185);
const TEXT3: Color32 = Color32::from_rgb(128, 132, 140);
const ACCENT: Color32 = Color32::from_rgb(79, 227, 238);
const ACCENT_SOFT: Color32 = Color32::from_rgb(143, 240, 245);
const ON_ACCENT: Color32 = Color32::from_rgb(11, 12, 13);
const TITLE: &str = "Stadium Pack Converter";
const W: f32 = 560.0;
const H: f32 = 452.0;
const M: f32 = 28.0; // side margin
const ROW: f32 = 44.0; // a pack row's height
const GAP: f32 = 6.0;
const LIST_TOP: f32 = 128.0;
const LIST_H: f32 = 3.0 * ROW + 2.0 * GAP; // room for three packs; more scroll
const BODY: f32 = 13.33; // 10 pt at 96 dpi
const SMALL: f32 = 12.0;

pub fn run() -> ExitCode {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(TITLE)
        .with_inner_size([W, H])
        .with_resizable(false)
        .with_maximize_button(false)
        .with_drag_and_drop(true);
    if let Ok(img) = image::load_from_memory_with_format(include_bytes!("../resources/app.ico"), image::ImageFormat::Ico) {
        let img = img.to_rgba8();
        viewport = viewport.with_icon(egui::IconData { width: img.width(), height: img.height(), rgba: img.into_raw() });
    }
    let options = eframe::NativeOptions { viewport, centered: true, ..Default::default() };
    match eframe::run_native(TITLE, options, Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx))))) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            message(&format!("The window could not open:\n{e}"));
            ExitCode::FAILURE
        }
    }
}

/// The conversion running in the background: its result, and how far it is (percent).
type Job = (mpsc::Receiver<Result<conv::Report, String>>, Arc<AtomicUsize>);

enum Screen {
    Form,
    Done { clubs: usize, packs: usize, moved: usize, in_graphics: bool },
}

struct App {
    packs: Vec<PathBuf>,
    dest: PathBuf,
    screen: Screen,
    job: Option<Job>,
    icon: Option<TextureHandle>,
}

impl App {
    fn new(ctx: &egui::Context) -> Self {
        fonts(ctx);
        ctx.set_theme(egui::Theme::Dark);
        ctx.style_mut_of(egui::Theme::Dark, |s| {
            s.visuals.panel_fill = BG;
            s.visuals.override_text_color = Some(TEXT1);
            s.visuals.popup_shadow = egui::Shadow::NONE;
            s.visuals.window_fill = TILE_HOVER;
            s.visuals.window_stroke = Stroke::new(1.0, BUTTON_LINE);
        });
        ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(egui::SystemTheme::Dark)); // dark title bar
        let icon = image::load_from_memory_with_format(include_bytes!("../resources/app.png"), image::ImageFormat::Png)
            .ok()
            .map(|img| {
                let img = img.resize_exact(96, 96, image::imageops::FilterType::Lanczos3).to_rgba8();
                let pixels = egui::ColorImage::from_rgba_unmultiplied([96, 96], img.as_raw());
                ctx.load_texture("icon", pixels, TextureOptions::LINEAR)
            });
        #[allow(unused_mut)]
        let mut app = App { packs: conv::suggest().into_iter().collect(), dest: conv::default_output(), screen: Screen::Form, job: None, icon };
        #[cfg(debug_assertions)] // debug builds only, to check the layouts: SPC_PACKS=a;b, SPC_SCREEN=busy|done
        {
            if let Ok(list) = std::env::var("SPC_PACKS") {
                app.packs = list.split(';').filter(|s| !s.is_empty()).map(PathBuf::from).collect();
            }
            match std::env::var("SPC_SCREEN").as_deref() {
                Ok("done") => app.screen = Screen::Done { clubs: 30609, packs: 2, moved: 156, in_graphics: true },
                Ok("busy") => {
                    let (tx, rx) = mpsc::channel();
                    std::mem::forget(tx);
                    app.job = Some((rx, Arc::new(AtomicUsize::new(62))));
                }
                _ => {}
            }
        }
        app
    }

    fn add(&mut self, path: PathBuf) {
        if path.is_dir() && !self.packs.iter().any(|p| conv::key(p) == conv::key(&path)) {
            self.packs.push(path);
        }
    }

    /// Folders dropped on the window or a pasted path are added to the packs.
    fn take_input(&mut self, ctx: &egui::Context) {
        let (dropped, pasted) = ctx.input(|i| {
            let dropped: Vec<PathBuf> = i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect();
            let pasted: Vec<String> = i.events.iter().filter_map(|e| if let Event::Paste(s) = e { Some(s.clone()) } else { None }).collect();
            (dropped, pasted)
        });
        if self.job.is_some() || !matches!(self.screen, Screen::Form) {
            return;
        }
        for p in dropped {
            self.add(if p.is_file() { p.parent().map(Path::to_path_buf).unwrap_or(p) } else { p });
        }
        for s in pasted {
            for line in s.lines() {
                self.add(PathBuf::from(line.trim().trim_matches('"')));
            }
        }
    }

    fn form(&mut self, ui: &mut egui::Ui) {
        let p = ui.painter().clone();
        let busy = self.job.is_some();
        // header
        if let Some(icon) = &self.icon {
            p.image(icon.id(), at(M, 22.0, 48.0, 48.0), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        p.text(pos2(M + 62.0, 25.0), Align2::LEFT_TOP, TITLE, bold(20.0), TEXT1);
        p.text(pos2(M + 62.0, 52.0), Align2::LEFT_TOP, "Stadium photos for the Kojuro skin, from any FM stadium pack", body(), TEXT2);
        p.line_segment([pos2(M, 88.0), pos2(W - M, 88.0)], Stroke::new(1.0, LINE));

        // the packs
        p.text(pos2(M, 104.0), Align2::LEFT_TOP, "Stadium packs", bold(BODY), TEXT1);
        if self.packs.len() > 1 {
            p.text(pos2(W - M - 104.0, 106.0), Align2::RIGHT_TOP, "The first pack wins a ground they both have", small(), TEXT3);
        }
        if !self.packs.is_empty() && button(ui, at(W - M - 92.0, 99.0, 92.0, 26.0), "Add pack…", Kind::Secondary, !busy, small()).clicked() {
            self.choose_pack();
        }
        let list = at(M, LIST_TOP, W - 2.0 * M, LIST_H);
        let hovering = !busy && ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
        let mut remove = None;
        if self.packs.len() > 3 {
            ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = GAP;
                    for (i, pack) in self.packs.iter().enumerate() {
                        let (rect, _) = ui.allocate_exact_size(vec2(list.width() - 14.0, ROW), Sense::hover());
                        if pack_row(ui, rect, pack, !busy) {
                            remove = Some(i);
                        }
                    }
                });
            });
        } else {
            let mut y = list.top();
            for (i, pack) in self.packs.iter().enumerate() {
                if pack_row(ui, Rect::from_min_size(pos2(list.left(), y), vec2(list.width(), ROW)), pack, !busy) {
                    remove = Some(i);
                }
                y += ROW + GAP;
            }
            let zone = Rect::from_min_max(pos2(list.left(), y), list.right_bottom());
            if zone.height() >= ROW && self.drop_zone(ui, zone, hovering, busy) {
                self.choose_pack();
            }
        }
        if let Some(i) = remove {
            self.packs.remove(i);
        }
        if hovering && self.packs.len() >= 3 {
            p.rect_stroke(list.expand(3.0), 6.0, Stroke::new(1.5, ACCENT), StrokeKind::Outside);
        }

        // where to save
        let top = LIST_TOP + LIST_H + 20.0;
        p.text(pos2(M, top), Align2::LEFT_TOP, "Save to", bold(BODY), TEXT1);
        let row = at(M, top + 24.0, W - 2.0 * M, ROW);
        let in_graphics = conv::key(&conv::full(&self.dest)) == conv::key(&conv::full(&conv::default_output()));
        let (name, sub) = if in_graphics {
            (conv::OUT_NAME.to_string(), "in FM27's graphics folder, where the game looks for it".to_string())
        } else {
            folder_parts(&self.dest)
        };
        p.rect_filled(row, 4.0, TILE);
        folder_glyph(&p, row.left_center() + vec2(14.0, 0.0), ACCENT);
        let text_w = row.width() - 44.0 - 100.0;
        p.text(row.min + vec2(44.0, 6.0), Align2::LEFT_TOP, fit(&p, &name, bold(BODY), text_w, false), bold(BODY), TEXT1);
        p.text(row.min + vec2(44.0, 24.0), Align2::LEFT_TOP, fit(&p, &sub, small(), text_w, true), small(), TEXT3);
        ui.allocate_rect(Rect::from_min_max(row.min, pos2(row.right() - 96.0, row.bottom())), Sense::hover())
            .on_hover_text(self.dest.display().to_string());
        if button(ui, Rect::from_center_size(pos2(row.right() - 50.0, row.center().y), vec2(84.0, 28.0)), "Change…", Kind::Secondary, !busy, small()).clicked() {
            self.choose_dest();
        }

        // convert
        let go = at(M, H - M - 46.0, W - 2.0 * M, 46.0);
        if let Some((_, pct)) = &self.job {
            progress(&p, go, pct.load(Ordering::Relaxed));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        } else if button(ui, go, "Convert Stadium Pack", Kind::Primary, !self.packs.is_empty(), bold(14.67)).clicked() {
            self.start(ui.ctx());
        }
    }

    /// The dashed box under the packs: drop folders here, or choose one. true when "Choose" was clicked.
    fn drop_zone(&self, ui: &mut egui::Ui, zone: Rect, hovering: bool, busy: bool) -> bool {
        let p = ui.painter().clone();
        let colour = if hovering { ACCENT } else if busy { LINE } else { BUTTON_LINE };
        if hovering {
            p.rect_filled(zone, 6.0, Color32::from_rgba_unmultiplied(79, 227, 238, 18));
        }
        dashed_rect(&p, zone, colour);
        let first = self.packs.is_empty();
        let text = match (hovering, first) {
            (true, _) => "Drop it to add it",
            (false, true) => "Drop your stadium pack folder here",
            (false, false) => "Drop another pack here to convert it too",
        };
        let c = zone.center();
        if first && !hovering {
            p.text(c - vec2(0.0, 26.0), Align2::CENTER_CENTER, text, bold(BODY), TEXT1);
            p.text(c - vec2(0.0, 6.0), Align2::CENTER_CENTER, "any FM stadium pack, older FM versions too", small(), TEXT3);
            return button(ui, Rect::from_center_size(c + vec2(0.0, 26.0), vec2(150.0, 30.0)), "Choose folder…", Kind::Secondary, !busy, body()).clicked();
        }
        p.text(c, Align2::CENTER_CENTER, text, small(), if hovering { ACCENT_SOFT } else if busy { LINE } else { TEXT3 });
        false
    }

    fn choose_pack(&mut self) {
        let start = self.packs.last().and_then(|p| p.parent().map(Path::to_path_buf)).or_else(dirs::download_dir);
        let mut d = rfd::FileDialog::new().set_title("Choose your stadium pack folder");
        if let Some(s) = start.filter(|s| s.is_dir()) {
            d = d.set_directory(s);
        }
        if let Some(folders) = d.pick_folders() {
            for f in folders {
                self.add(f);
            }
        }
    }

    fn choose_dest(&mut self) {
        let mut d = rfd::FileDialog::new().set_title("Choose where to save the stadium photos");
        let start = [self.dest.clone(), conv::default_graphics()].into_iter().find(|p| p.is_dir());
        if let Some(s) = start {
            d = d.set_directory(s);
        }
        if let Some(f) = d.pick_folder() {
            self.dest = save_target(f);
        }
    }

    fn start(&mut self, ctx: &egui::Context) {
        if let Some(gone) = self.packs.iter().find(|p| !p.is_dir()) {
            return message(&format!("This pack folder isn't there any more:\n{}", gone.display()));
        }
        let full = conv::full(&self.dest);
        if self.packs.iter().any(|p| conv::key(&conv::full(p)) == conv::key(&full)) {
            return message(&format!("Save to can't be one of the pack folders. Choose another folder (normally {}).", pack_path()));
        }
        if self.dest.is_dir() && conv::has_foreign_config(&self.dest) {
            return message(&format!("That Save to folder already has a config.xml from another pack, so it can't be used.\nChoose an empty folder (normally {}).", pack_path()));
        }
        let parent_exists = full.parent().is_some_and(Path::is_dir);
        if !self.dest.is_dir() && !parent_exists && !ask(&format!("This folder doesn't exist yet:\n{}\n\nCreate it?", self.dest.display())) {
            return;
        }
        let pct = Arc::new(AtomicUsize::new(0));
        let (tx, rx) = mpsc::channel();
        self.job = Some((rx, pct.clone()));
        let (packs, dest, ctx) = (self.packs.clone(), self.dest.clone(), ctx.clone());
        std::thread::spawn(move || {
            let repaint = ctx.clone();
            let work = std::panic::AssertUnwindSafe(|| {
                conv::run(&packs, &dest, &conv::embedded_table(), &mut |done, total| {
                    pct.store((done * 100).checked_div(total).unwrap_or(100), Ordering::Relaxed);
                    repaint.request_repaint();
                }, &mut |_| {})
            });
            let result = std::panic::catch_unwind(work).unwrap_or_else(|p| {
                Err(p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_else(|| "the converter stopped".into()))
            });
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    fn finish(&mut self) {
        let Some((rx, _)) = &self.job else { return };
        let Ok(result) = rx.try_recv() else { return };
        self.job = None;
        let r = match result {
            Ok(r) => r,
            Err(e) => return message(&format!("Something went wrong:\n{e}")),
        };
        if r.clubs == 0 {
            return message("No stadium photos linked to clubs were found in those folders.\n\nChoose the folder of your stadium pack (the one with its config.xml files, or a folder above it).");
        }
        let parent = conv::full(&self.dest).parent().map(conv::key).unwrap_or_default();
        let in_graphics = parent == conv::key(&conv::full(&conv::default_graphics()));
        self.screen = Screen::Done { clubs: r.clubs, packs: self.packs.len(), moved: r.moved, in_graphics };
    }

    fn done(&mut self, ui: &mut egui::Ui, clubs: usize, packs: usize, moved: usize, in_graphics: bool) {
        let p = ui.painter().clone();
        let c = pos2(W / 2.0, 96.0);
        p.circle_filled(c, 30.0, Color32::from_rgba_unmultiplied(79, 227, 238, 22));
        p.circle_stroke(c, 30.0, Stroke::new(2.4, ACCENT));
        p.line(vec![c + vec2(-12.0, 1.0), c + vec2(-3.5, 9.5), c + vec2(13.0, -8.0)], Stroke::new(3.0, ACCENT));
        p.text(pos2(W / 2.0, 154.0), Align2::CENTER_TOP, format!("{} clubs have a stadium photo", thousands(clubs)), bold(20.0), TEXT1);
        let from = if packs == 1 { "From 1 pack".to_string() } else { format!("From {packs} packs, the first winning a ground they share") };
        p.text(pos2(W / 2.0, 186.0), Align2::CENTER_TOP, from, body(), TEXT2);
        if moved > 0 {
            p.text(pos2(W / 2.0, 206.0), Align2::CENTER_TOP,
                format!("{} clubs moved ground since the pack was made: they show their FM27 ground", thousands(moved)), small(), TEXT3);
        }
        let next = if in_graphics {
            "Start FM27 (restart it if it was open) and open a club page."
        } else {
            "Copy the Stadium Pack folder into your FM27 graphics folder, then start FM27."
        };
        let panel = at(M, 246.0, W - 2.0 * M, 70.0);
        p.rect_filled(panel, 4.0, TILE);
        p.text(panel.min + vec2(16.0, 14.0), Align2::LEFT_TOP, "Next", bold(SMALL), ACCENT);
        p.text(panel.min + vec2(16.0, 34.0), Align2::LEFT_TOP, next, body(), TEXT1);
        let y = H - M - 40.0;
        let w = (W - 2.0 * M - 12.0) / 2.0;
        if button(ui, at(M, y, w, 40.0), "Open the folder", Kind::Secondary, true, body()).clicked() {
            open_folder(&self.dest);
        }
        if button(ui, at(M + w + 12.0, y, w, 40.0), "Convert again", Kind::Secondary, true, body()).clicked() {
            self.screen = Screen::Form;
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.finish();
        self.take_input(ui.ctx());
        ui.painter().rect_filled(ui.max_rect(), 0.0, BG);
        match self.screen {
            Screen::Done { clubs, packs, moved, in_graphics } => self.done(ui, clubs, packs, moved, in_graphics),
            Screen::Form => self.form(ui),
        }
    }
}

/// One pack: a folder glyph, its name, the folder it is in, and a × that removes it. true when × was clicked.
fn pack_row(ui: &mut egui::Ui, rect: Rect, path: &Path, enabled: bool) -> bool {
    let row = ui.allocate_rect(rect, Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(rect, 4.0, if row.hovered() { TILE_HOVER } else { TILE });
    folder_glyph(&p, rect.left_center() + vec2(14.0, 0.0), TEXT2);
    let (name, sub) = folder_parts(path);
    let text_w = rect.width() - 44.0 - 44.0;
    p.text(rect.min + vec2(44.0, 6.0), Align2::LEFT_TOP, fit(&p, &name, bold(BODY), text_w, false), bold(BODY), TEXT1);
    p.text(rect.min + vec2(44.0, 24.0), Align2::LEFT_TOP, fit(&p, &sub, small(), text_w, true), small(), TEXT3);
    row.on_hover_text(path.display().to_string());
    let x = Rect::from_center_size(pos2(rect.right() - 22.0, rect.center().y), vec2(28.0, 28.0));
    let resp = ui.interact(x, ui.scope_id().with(("remove", path)), if enabled { Sense::click() } else { Sense::hover() });
    let hot = enabled && resp.hovered();
    if hot {
        p.rect_filled(x, 4.0, BUTTON);
    }
    let s = Stroke::new(1.6, if hot { TEXT1 } else if enabled { TEXT3 } else { LINE });
    let c = x.center();
    p.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], s);
    p.line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], s);
    let resp = if enabled { resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Remove this pack") } else { resp };
    resp.clicked()
}

fn folder_glyph(p: &Painter, left_mid: Pos2, colour: Color32) {
    let o = left_mid - vec2(0.0, 7.0);
    let s = Stroke::new(1.4, colour);
    p.line(vec![o + vec2(0.0, 13.0), o + vec2(0.0, 1.0), o + vec2(6.0, 1.0), o + vec2(8.0, 3.5), o + vec2(17.0, 3.5),
        o + vec2(17.0, 13.0), o + vec2(0.0, 13.0)], s);
    p.line_segment([o + vec2(0.0, 6.0), o + vec2(17.0, 6.0)], s);
}

fn dashed_rect(p: &Painter, r: Rect, colour: Color32) {
    let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    p.extend(Shape::dashed_line(&pts, Stroke::new(1.2, colour), 5.0, 4.0));
}

/// The convert button while converting: a cyan fill growing left to right, the label on top.
fn progress(p: &Painter, r: Rect, pct: usize) {
    p.rect_filled(r, 4.0, BUTTON);
    let filled = Rect::from_min_max(r.min, pos2(r.left() + r.width() * pct.min(100) as f32 / 100.0, r.bottom()));
    p.rect_filled(filled, 4.0, ACCENT);
    let label = format!("Converting… {pct}%");
    p.with_clip_rect(Rect::from_min_max(filled.right_top(), r.max)).text(r.center(), Align2::CENTER_CENTER, &label, bold(14.67), TEXT1);
    p.with_clip_rect(filled).text(r.center(), Align2::CENTER_CENTER, &label, bold(14.67), ON_ACCENT);
}

#[derive(Clone, Copy)]
enum Kind {
    Primary,
    Secondary,
}

/// FM's buttons: the cyan accent fill (primary) or the grey secondary one, radius 4.
fn button(ui: &mut egui::Ui, rect: Rect, text: &str, kind: Kind, enabled: bool, font: FontId) -> egui::Response {
    let resp = ui.allocate_rect(rect, if enabled { Sense::click() } else { Sense::hover() });
    let hover = enabled && resp.hovered();
    let (fill, stroke, ink) = match (kind, enabled, hover) {
        (Kind::Primary, true, false) => (ACCENT, Stroke::NONE, ON_ACCENT),
        (Kind::Primary, true, true) => (ACCENT_SOFT, Stroke::NONE, ON_ACCENT),
        (Kind::Primary, false, _) => (BUTTON, Stroke::NONE, TEXT3),
        (Kind::Secondary, true, false) => (BUTTON, Stroke::new(1.0, BUTTON_LINE), TEXT1),
        (Kind::Secondary, true, true) => (TILE_HOVER, Stroke::new(1.0, TEXT3), TEXT1),
        (Kind::Secondary, false, _) => (BUTTON, Stroke::new(1.0, LINE), TEXT3),
    };
    ui.painter().rect(rect, 4.0, fill, stroke, StrokeKind::Inside);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, font, ink);
    if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp }
}

/// A folder's name, and the folder it is in.
fn folder_parts(path: &Path) -> (String, String) {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.display().to_string());
    let parent = path.parent().map(|p| p.display().to_string()).unwrap_or_default();
    (name, parent)
}

/// The text cut to a width with "…": at the end, or at the start (paths: the end is the part that tells them apart).
fn fit(p: &Painter, text: &str, font: FontId, width: f32, keep_end: bool) -> String {
    let w = |s: &str| p.layout_no_wrap(s.to_string(), font.clone(), TEXT1).size().x;
    if w(text) <= width {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut n = chars.len();
    while n > 1 {
        n -= 1;
        let s: String = if keep_end {
            format!("…{}", chars[chars.len() - n..].iter().collect::<String>())
        } else {
            format!("{}…", chars[..n].iter().collect::<String>())
        };
        if w(&s) <= width {
            return s;
        }
    }
    "…".into()
}

/// The chosen Save to folder: kept when it is empty or one this app made; otherwise a Stadium Pack folder inside it
/// (choosing FM27's graphics folder itself must not scatter thousands of photos in it).
fn save_target(chosen: PathBuf) -> PathBuf {
    let ours = chosen.join("config.xml").is_file() && !conv::has_foreign_config(&chosen);
    let empty = std::fs::read_dir(&chosen).map(|mut d| d.next().is_none()).unwrap_or(false);
    let named = chosen.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(conv::OUT_NAME));
    if ours || empty || named { chosen } else { chosen.join(conv::OUT_NAME) }
}

fn open_folder(path: &Path) {
    let program = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let _ = std::process::Command::new(program).arg(path).spawn();
}

fn at(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}

fn body() -> FontId {
    FontId::new(BODY, FontFamily::Proportional)
}

fn small() -> FontId {
    FontId::new(SMALL, FontFamily::Proportional)
}

fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

/// Segoe UI on Windows; egui's own font elsewhere.
fn fonts(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    let mut bold_family = defs.families[&FontFamily::Proportional].clone();
    if cfg!(windows) {
        let dir = PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into())).join("Fonts");
        if let (Ok(regular), Ok(heavy)) = (std::fs::read(dir.join("segoeui.ttf")), std::fs::read(dir.join("segoeuib.ttf"))) {
            defs.font_data.insert("segoe".into(), Arc::new(FontData::from_owned(regular)));
            defs.font_data.insert("segoe-bold".into(), Arc::new(FontData::from_owned(heavy)));
            defs.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "segoe".into());
            bold_family.insert(0, "segoe-bold".into());
        }
    }
    defs.families.insert(FontFamily::Name("bold".into()), bold_family);
    ctx.set_fonts(defs);
}

fn message(text: &str) {
    MessageDialog::new().set_title(TITLE).set_description(text).set_buttons(MessageButtons::Ok).show();
}

fn ask(text: &str) -> bool {
    MessageDialog::new().set_title(TITLE).set_description(text).set_buttons(MessageButtons::YesNo).show() == MessageDialogResult::Yes
}

/// graphics\Stadium Pack with this system's separator
fn pack_path() -> String {
    format!("graphics{}{}", std::path::MAIN_SEPARATOR, conv::OUT_NAME)
}

fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}
