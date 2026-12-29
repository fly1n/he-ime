use eframe::egui::{
    self, text::LayoutJob, Color32, CornerRadius, CursorIcon, Event, FontId, Key, Margin, RichText,
    Sense, Stroke, TextFormat,
};
use he_ime::{Candidate, Dictionary, Rules, Session};
use std::path::Path;

const PRIMARY_CANDIDATE_COLOR: Color32 = Color32::from_rgb(176, 0, 0);
const SECONDARY_CANDIDATE_COLOR: Color32 = Color32::from_rgb(0, 128, 255);
const HINT_GRAY: Color32 = Color32::from_rgb(128, 128, 128);
const HINT_RED: Color32 = Color32::from_rgb(210, 30, 30);
const BAR_BORDER: Color32 = Color32::from_rgb(198, 198, 198);

struct App {
    d: Dictionary,
    s: Session,
    shift: bool,
    used: bool,
}

fn candidate_job(index: usize, candidate: &Candidate) -> LayoutJob {
    let mut job = LayoutJob::default();
    let font_id = FontId::proportional(20.0);
    let text_color = if index == 0 {
        PRIMARY_CANDIDATE_COLOR
    } else {
        SECONDARY_CANDIDATE_COLOR
    };

    job.append(
        &format!("{} {}", index + 1, candidate.text),
        0.0,
        TextFormat {
            font_id: font_id.clone(),
            color: text_color,
            ..Default::default()
        },
    );

    if let Some(hint) = &candidate.hint {
        let hint_color = if hint.red { HINT_RED } else { HINT_GRAY };
        job.append(
            &format!(" ({})", hint.text),
            0.0,
            TextFormat {
                font_id: font_id.clone(),
                color: hint_color,
                ..Default::default()
            },
        );
    }

    if let Some(shape) = candidate.shape_hint {
        job.append(
            &format!("\n{shape}"),
            0.0,
            TextFormat {
                font_id: FontId::proportional(14.0),
                color: Color32::from_rgb(71, 92, 110),
                ..Default::default()
            },
        );
    }

    job
}

fn render_candidate_bar(ui: &mut egui::Ui, candidates: &[Candidate]) -> Option<usize> {
    if candidates.is_empty() {
        return None;
    }

    let mut clicked = None;
    egui::Frame::new()
        .fill(Color32::WHITE)
        .stroke(Stroke::new(1.0, BAR_BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(16, 10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 18.0;
                for (i, candidate) in candidates.iter().enumerate() {
                    let response = ui
                        .add(egui::Label::new(candidate_job(i, candidate)).sense(Sense::click()))
                        .on_hover_cursor(CursorIcon::PointingHand);
                    if response.clicked() {
                        clicked = Some(i);
                    }
                }
            });
        });
    clicked
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let (events, shift) = ctx.input(|i| (i.events.clone(), i.modifiers.shift));
        if shift && !self.shift {
            self.used = false;
        }
        if self.shift && !shift && !self.used {
            self.s.toggle();
        }
        self.shift = shift;

        for event in events {
            match event {
                Event::Text(t) => {
                    if shift {
                        self.used = true;
                    }
                    for c in t.chars() {
                        self.s.key(&self.d, c);
                    }
                }
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    if shift {
                        self.used = true;
                    }
                    if modifiers.ctrl || modifiers.command || modifiers.alt {
                        continue;
                    }
                    match key {
                        Key::Backspace => {
                            if self.s.code.is_empty() {
                                self.s.output.pop();
                            } else {
                                self.s.key(&self.d, '\u{8}');
                            }
                        }
                        Key::Escape => self.s.clear(),
                        Key::Enter => {
                            if !self.s.select(&self.d, 0) {
                                self.s.output.push('\n');
                            }
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("He IME · preview");
            ui.label("Standalone preview only · Shift toggles · digits select · [ ] page");
            if ui
                .button(if self.s.english { "EN" } else { "中" })
                .clicked()
            {
                self.s.toggle();
            }
            ui.separator();
            ui.label(RichText::new(&self.s.output).size(24.0));
            ui.label(RichText::new(&self.s.code).monospace().size(22.0));
            ui.add_space(4.0);

            let candidates = self.s.candidates(&self.d);
            if let Some(selected) = render_candidate_bar(ui, &candidates) {
                self.s.select(&self.d, selected);
            }

            ui.add_space(6.0);
            ui.separator();
            if ui.button("Clear output").clicked() {
                self.s.output.clear();
                self.s.clear();
            }
        });
    }
}

fn main() -> eframe::Result {
    let p = std::env::args().nth(1).unwrap_or_else(|| {
        if Path::new("data/flypy.tsv").exists() {
            "data/flypy.tsv".into()
        } else {
            "data/demo.tsv".into()
        }
    });
    let d = Dictionary::load(Path::new(&p), Rules::default()).expect("dictionary");
    eframe::run_native(
        "He IME preview",
        eframe::NativeOptions::default(),
        Box::new(move |cc| {
            let mut fonts = egui::FontDefinitions::default();
            for p in [
                "C:/Windows/Fonts/msyh.ttc",
                "C:/Windows/Fonts/simhei.ttf",
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            ] {
                if let Ok(bytes) = std::fs::read(p) {
                    fonts
                        .font_data
                        .insert("cjk".into(), egui::FontData::from_owned(bytes).into());
                    fonts
                        .families
                        .entry(egui::FontFamily::Proportional)
                        .or_default()
                        .push("cjk".into());
                    break;
                }
            }
            cc.egui_ctx.set_fonts(fonts);
            Ok(Box::new(App {
                d,
                s: Session::default(),
                shift: false,
                used: false,
            }))
        }),
    )
}
