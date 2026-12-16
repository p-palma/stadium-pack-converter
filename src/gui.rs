// The window: design C of the "stadium-pack-converter" canvas, as in the C# version (same size, colours, texts):
// one folder box, a Save to box, one button, then a done screen.
use eframe::egui::{self, vec2, Align, Align2, Color32, CursorIcon, FontData, FontDefinitions, FontFamily, FontId, Margin, Pos2, Rect, Sense, Stroke, StrokeKind};
use rfd::{MessageButtons, MessageDialog, MessageDialogResult};
use stadium_pack_converter as conv;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};

const BG: Color32 = Color32::from_rgb(21, 23, 26);
const FIELD: Color32 = Color32::from_rgb(15, 17, 19);
const LINE: Color32 = Color32::from_rgb(58, 62, 68);
const TEXT1: Color32 = Color32::from_rgb(232, 234, 237);
const TEXT2: Color32 = Color32::from_rgb(154, 160, 166);
const ACCENT: Color32 = Color32::from_rgb(79, 227, 238);
const ACCENT_HOVER: Color32 = Color32::from_rgb(130, 236, 243);
const BUTTON_HOVER: Color32 = Color32::from_rgb(32, 35, 39);
const ON_ACCENT: Color32 = Color32::from_rgb(11, 12, 13);
const TITLE: &str = "stadium-pack-converter";
// Windows Forms point sizes at 96 dpi: 10 pt body, 15 pt title, 14 pt done title, 11 pt button
const BODY: f32 = 13.33;

pub fn run() -> ExitCode {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(TITLE)
        .with_inner_size([520.0, 336.0])
        .with_resizable(false)
        .with_maximize_button(false);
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
    Done { title: String, text: String },
}

struct App {
    folder: String,
    dest: String,
    screen: Screen,
    job: Option<Job>,
    last_dest: PathBuf,
}

impl App {
    fn new(ctx: &egui::Context) -> Self {
        fonts(ctx);
        ctx.set_theme(egui::Theme::Dark);
        ctx.style_mut_of(egui::Theme::Dark, |s| {
            let v = &mut s.visuals;
            v.panel_fill = BG;
            v.extreme_bg_color = FIELD;
            v.override_text_color = Some(TEXT1);
            v.selection.bg_fill = Color32::from_rgba_unmultiplied(79, 227, 238, 70);
            v.selection.stroke = Stroke::new(1.0, ACCENT);
            v.text_cursor.stroke = Stroke::new(1.5, TEXT1);
            for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
                w.bg_stroke = Stroke::new(1.0, LINE);
                w.corner_radius = 0.into();
            }
        });
        ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(egui::SystemTheme::Dark)); // dark title bar
        #[allow(unused_mut)]
        let mut screen = Screen::Form;
        #[cfg(debug_assertions)] // debug builds only: SPC_SCREEN=done opens the done screen, to check its layout
        if std::env::var("SPC_SCREEN").as_deref() == Ok("done") {
            let saved = conv::default_output().display().to_string();
            screen = Screen::Done {
                title: format!("{} clubs have a stadium photo", thousands(15833)),
                text: format!("Start FM27 (restart it if it was open) and open a club page.\n\nSaved in {saved}"),
            };
        }
        App {
            folder: conv::suggest().map(|p| p.display().to_string()).unwrap_or_default(),
            dest: conv::default_output().display().to_string(),
            screen,
            job: None,
            last_dest: PathBuf::new(),
        }
    }

    fn form(&mut self, ui: &mut egui::Ui, o: Pos2) {
        let p = ui.painter().clone();
        p.text(o + vec2(26.0, 25.0), Align2::LEFT_TOP, "Stadium photos for the Kojuro skin", bold(20.0), TEXT1);
        p.text(o + vec2(28.0, 74.0), Align2::LEFT_TOP, "Your stadium pack folder", body(), TEXT2);
        text_box(ui, at(o, 28.0, 99.0, 350.0, 30.0), &mut self.folder);
        if button(ui, at(o, 388.0, 98.0, 104.0, 31.0), "Choose…", false, true, body()).clicked() {
            let start = [&self.folder, &self.dest].into_iter().map(|s| PathBuf::from(s.trim())).find(|p| p.is_dir());
            let mut d = rfd::FileDialog::new().set_title("Choose your stadium pack folder");
            if let Some(s) = start {
                d = d.set_directory(s);
            }
            if let Some(f) = d.pick_folder() {
                self.folder = f.display().to_string();
            }
        }
        p.text(o + vec2(28.0, 146.0), Align2::LEFT_TOP, "Save to", body(), TEXT2);
        text_box(ui, at(o, 28.0, 171.0, 350.0, 30.0), &mut self.dest);
        if button(ui, at(o, 388.0, 170.0, 104.0, 31.0), "Choose…", false, true, body()).clicked() {
            let mut d = rfd::FileDialog::new().set_title(format!(
                "Choose the folder to save the stadium photos in (normally {})", pack_path()));
            let dest = PathBuf::from(self.dest.trim());
            if dest.is_dir() {
                d = d.set_directory(dest);
            }
            if let Some(f) = d.pick_folder() {
                self.dest = f.display().to_string();
            }
        }
        let label = match &self.job {
            Some((_, pct)) => format!("Converting… {}%", pct.load(Ordering::Relaxed)),
            None => "Convert Stadium Pack".to_string(),
        };
        let idle = self.job.is_none();
        if button(ui, at(o, 28.0, 262.0, 464.0, 46.0), &label, true, idle, bold(14.67)).clicked() {
            self.start(ui.ctx());
        }
    }

    fn start(&mut self, ctx: &egui::Context) {
        let src = PathBuf::from(self.folder.trim().trim_matches('"'));
        if self.folder.trim().is_empty() || !src.is_dir() {
            return message("Choose your stadium pack folder first.");
        }
        let gfx_text = self.dest.trim().trim_matches('"');
        if gfx_text.is_empty() {
            return message("Choose where to save it.");
        }
        let gfx = PathBuf::from(gfx_text);
        let full = conv::full(&gfx);
        if conv::key(&full) == conv::key(&conv::full(&src)) {
            return message(&format!("Save to can't be the stadium pack folder itself. Choose another folder (normally {}).", pack_path()));
        }
        if gfx.is_dir() && conv::has_foreign_config(&gfx) {
            return message(&format!("That Save to folder already has a config.xml from another pack, so it can't be used.\nChoose an empty folder (normally {}).", pack_path()));
        }
        let parent_exists = full.parent().is_some_and(Path::is_dir);
        if !gfx.is_dir() && !parent_exists && !ask(&format!("This folder doesn't exist yet:\n{}\n\nCreate it?", gfx.display())) {
            return;
        }
        self.last_dest = gfx.clone();
        let pct = Arc::new(AtomicUsize::new(0));
        let (tx, rx) = mpsc::channel();
        self.job = Some((rx, pct.clone()));
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let repaint = ctx.clone();
            let work = std::panic::AssertUnwindSafe(|| {
                conv::run(&[src], &gfx, &conv::embedded_table(), &mut |done, total| {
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
            return message("No stadium photos linked to clubs were found in that folder.\n\nChoose the folder of your stadium pack (the one with its config.xml files, or a folder above it).");
        }
        let saved = self.last_dest.display().to_string();
        let parent = conv::full(&self.last_dest).parent().map(conv::key).unwrap_or_default();
        let in_graphics = parent == conv::key(&conv::full(&conv::default_graphics()));
        let text = if in_graphics {
            format!("Start FM27 (restart it if it was open) and open a club page.\n\nSaved in {saved}")
        } else {
            format!("Saved in {saved}\n\nCopy that folder into your FM27 graphics folder, then start FM27.")
        };
        self.screen = Screen::Done { title: format!("{} clubs have a stadium photo", thousands(r.clubs)), text };
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.finish();
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0.0, BG);
        let o = rect.min;
        if let Screen::Done { title, text } = &self.screen {
            let p = ui.painter();
            let c = o + vec2(236.0, 34.0);
            p.circle_stroke(c + vec2(23.5, 23.5), 20.5, Stroke::new(2.4, ACCENT));
            p.line(vec![c + vec2(15.0, 24.5), c + vec2(21.5, 31.0), c + vec2(33.0, 18.0)], Stroke::new(2.4, ACCENT));
            p.text(o + vec2(260.0, 113.0), Align2::CENTER_CENTER, title, bold(18.67), TEXT1);
            let mut job = egui::text::LayoutJob::simple(text.clone(), body(), TEXT2, 500.0);
            job.halign = Align::Center;
            job.wrap.break_anywhere = false;
            let galley = p.layout_job(job);
            p.galley(o + vec2(260.0, 137.0), galley, TEXT2);
        } else {
            self.form(ui, o);
        }
    }
}

fn at(o: Pos2, x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(o + vec2(x, y), vec2(w, h))
}

fn text_box(ui: &mut egui::Ui, rect: Rect, value: &mut String) {
    ui.put(rect, egui::TextEdit::singleline(value)
        .font(body())
        .text_color(TEXT1)
        .background_color(FIELD)
        .margin(Margin::symmetric(6, 0))
        .min_size(rect.size())
        .desired_width(f32::INFINITY));
}

/// A flat button like the C# one: accent fill (primary) or an outline.
fn button(ui: &mut egui::Ui, rect: Rect, text: &str, primary: bool, enabled: bool, font: FontId) -> egui::Response {
    let resp = ui.allocate_rect(rect, if enabled { Sense::click() } else { Sense::hover() });
    let hover = enabled && resp.hovered();
    let fill = match (primary, hover) {
        (true, false) => ACCENT,
        (true, true) => ACCENT_HOVER,
        (false, false) => BG,
        (false, true) => BUTTON_HOVER,
    };
    let stroke = if primary { Stroke::NONE } else { Stroke::new(1.0, LINE) };
    ui.painter().rect(rect, 0.0, fill, stroke, StrokeKind::Inside);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, font, if primary { ON_ACCENT } else { TEXT1 });
    if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp }
}

fn body() -> FontId {
    FontId::new(BODY, FontFamily::Proportional)
}

fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

/// Segoe UI on Windows, as in the C# version; egui's own font elsewhere.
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
