use eframe::egui;
use or_ordr_core::env::{Action, EpisodeEnv, Observation};
use or_ordr_core::episode::{Difficulty, EpisodeConfig};

pub struct PlayApp {
    env: EpisodeEnv,
    seed: u64,
    observation: Observation,
    allowed: Vec<String>,
    log: Vec<String>,
    status: String,
}

/// Same contract the learner runs under, so a human episode is directly comparable:
/// autonomous profile, policy control, cited story and hidden tracks.
fn config(seed: u64) -> EpisodeConfig {
    EpisodeConfig {
        difficulty: Difficulty::Easy,
        seed,
        max_rounds: 66,
        profile: "autonomous".to_owned(),
        control_mode: "policy".to_owned(),
        story_track: "cited-route".to_owned(),
        hidden_track: "cited-air".to_owned(),
        ..EpisodeConfig::default()
    }
}

impl PlayApp {
    pub fn new(seed: u64) -> Self {
        let mut env = EpisodeEnv::new(config(seed));
        let observation = env.reset(seed, Difficulty::Easy);
        let allowed = env.mask().actions;
        Self {
            env,
            seed,
            observation,
            allowed,
            log: Vec::new(),
            status: "pick an action".to_owned(),
        }
    }

    fn restart(&mut self, seed: u64) {
        self.seed = seed;
        let mut env = EpisodeEnv::new(config(seed));
        self.observation = env.reset(seed, Difficulty::Easy);
        self.allowed = env.mask().actions;
        self.env = env;
        self.log.clear();
        self.status = format!("restarted on seed {seed}");
    }

    fn act(&mut self, token: &str) {
        let before = self.observation.round;
        let Ok(action) = Action::from_token(token) else {
            self.status = format!("{token}: undecodable");
            return;
        };
        let _mask = self.env.mask();
        let outcome = self.env.step(&action);
        self.observation = self.env.observe();
        self.allowed = self.env.mask().actions;
        if self.observation.round != before {
            self.log
                .push(format!("round {before} -> {}", self.observation.round));
        }
        self.status = format!("{token}: {outcome:?}");
    }
}

impl eframe::App for PlayApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("hud").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!("round {}/41", self.observation.round));
                ui.separator();
                ui.label(format!("gold {}", self.observation.gold));
                ui.label(format!("lumber {}", self.observation.lumber));
                ui.separator();
                ui.label(format!("credits {}", self.observation.deaths));
                ui.label(format!("line {}/100", self.observation.line_count));
                ui.label(format!("army {}", self.observation.army_size));
                ui.separator();
                if self.observation.lost {
                    ui.colored_label(egui::Color32::RED, "LOST");
                }
                if self.observation.round >= 41 {
                    ui.colored_label(egui::Color32::GREEN, "CLEARED");
                }
            });
            ui.horizontal(|ui| {
                ui.label("seed");
                let mut seed = self.seed;
                if ui.add(egui::DragValue::new(&mut seed).speed(1.0)).changed() {
                    self.seed = seed;
                }
                if ui.button("restart").clicked() {
                    let seed = self.seed;
                    self.restart(seed);
                }
                ui.separator();
                ui.label(&self.status);
            });
        });

        egui::TopBottomPanel::bottom("log").show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .max_height(140.0)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for line in &self.log {
                        ui.label(line);
                    }
                });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("available actions");
            ui.label(format!("{} offered", self.allowed.len()));
            ui.separator();
            let mut clicked: Option<String> = None;
            egui::ScrollArea::vertical().show(ui, |ui| {
                for token in &self.allowed {
                    if ui.button(token).clicked() {
                        clicked = Some(token.clone());
                    }
                }
            });
            if let Some(token) = clicked {
                self.act(&token);
            }
        });
    }
}

pub fn run(seed: u64) -> Result<(), Box<dyn std::error::Error>> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([980.0, 760.0]),
        ..Default::default()
    };
    eframe::run_native(
        "ORD Play",
        options,
        Box::new(move |_cc| Ok(Box::new(PlayApp::new(seed)))),
    )?;
    Ok(())
}
