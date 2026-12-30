use clap::Parser;
use crossbeam_channel::{bounded, Receiver, Sender};
use eframe::egui;
use rustname_core::{apply_renames, CollisionPolicy, Engine, Suggestion, UndoJournal};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use tray_icon::{menu::Menu, TrayIconBuilder};

const INSTANCE_PORT: u16 = 47631;

#[derive(Debug, Parser)]
#[command(name = "rustname", about = "Intelligent file renaming")]
struct Args {
    #[arg(long = "rename", num_args = 1..)]
    rename: Vec<PathBuf>,
}

#[derive(Clone)]
struct IpcMessage {
    paths: Vec<PathBuf>,
}

fn send_paths(paths: &[PathBuf]) -> std::io::Result<()> {
    use std::io::Write;
    let mut stream = TcpStream::connect(("127.0.0.1", INSTANCE_PORT))?;
    for path in paths {
        writeln!(stream, "{}", path.to_string_lossy())?;
    }
    Ok(())
}

fn start_single_instance(server_tx: Sender<IpcMessage>) -> Option<TcpListener> {
    match TcpListener::bind(("127.0.0.1", INSTANCE_PORT)) {
        Ok(listener) => {
            let server_tx_clone = server_tx;
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    use std::io::{BufRead, BufReader};
                    let paths = BufReader::new(stream)
                        .lines()
                        .map_while(Result::ok)
                        .map(PathBuf::from)
                        .collect();
                    let _ = server_tx_clone.send(IpcMessage { paths });
                }
            });
            None
        }
        Err(_) => None,
    }
}

fn build_tray() -> Option<tray_icon::TrayIcon> {
    let menu = Menu::new();
    let mut rgba = vec![0u8; 32 * 32 * 4];
    for (index, pixel) in rgba.chunks_exact_mut(4).enumerate() {
        let x = index % 32;
        let y = index / 32;
        let inside = ((x as i32 - 16).pow(2) + (y as i32 - 16).pow(2)) < 12 * 12;
        pixel.copy_from_slice(if inside {
            &[68, 132, 240, 255]
        } else {
            &[0, 0, 0, 0]
        });
    }
    let icon = tray_icon::Icon::from_rgba(rgba, 32, 32).ok()?;
    TrayIconBuilder::new()
        .with_tooltip("rustname")
        .with_icon(icon)
        .with_menu(Box::new(menu))
        .build()
        .ok()
}

struct RustNameApp {
    engine: Engine,
    suggestions: Vec<Suggestion>,
    hint: String,
    status: String,
    ipc_rx: Receiver<IpcMessage>,
    _tray: Option<tray_icon::TrayIcon>,
}

impl RustNameApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        ipc_rx: Receiver<IpcMessage>,
        paths: Vec<PathBuf>,
    ) -> Self {
        cc.egui_ctx.set_theme(egui::Theme::Light);
        let mut engine = Engine::load();
        engine.hint.clear();
        let suggestions = engine.suggest_all(&paths);
        Self {
            engine,
            suggestions,
            hint: String::new(),
            status: if paths.is_empty() {
                "Waehle Dateien oder starte rustname ueber den Explorer-Kontextmenueeintrag."
                    .to_string()
            } else {
                format!("{} Datei(en) zur Pruefung.", paths.len())
            },
            ipc_rx,
            _tray: build_tray(),
        }
    }

    fn refresh(&mut self) {
        let paths: Vec<_> = self
            .suggestions
            .iter()
            .map(|suggestion| suggestion.source.clone())
            .collect();
        self.engine.hint = self.hint.clone();
        self.suggestions = self.engine.suggest_all(&paths);
    }

    fn apply(&mut self) {
        let count = self
            .suggestions
            .iter()
            .filter(|suggestion| suggestion.selected)
            .count();
        let mut learned = rustname_core::Learned::load();
        for suggestion in &self.suggestions {
            if suggestion.selected {
                let old = suggestion
                    .source
                    .file_stem()
                    .and_then(|name| name.to_str())
                    .unwrap_or("");
                learned.learn_alias(old, &suggestion.suggested_name);
            }
        }
        let _ = learned.save();

        let results = apply_renames(&self.suggestions, CollisionPolicy::Number);
        let successes = results.iter().filter(|r| r.is_ok()).count();
        let failures = results.len().saturating_sub(successes);
        self.status = format!("{successes} von {count} Datei(en) umbenannt; {failures} Fehler.");
        self.suggestions.clear();
    }
}

impl eframe::App for RustNameApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(message) = self.ipc_rx.try_recv() {
            self.suggestions = self.engine.suggest_all(&message.paths);
            self.status = format!("{} Datei(en) zur Pruefung.", message.paths.len());
            ctx.request_repaint();
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("rustname");
            ui.horizontal(|ui| {
                ui.label("Hinweis:");
                let response = ui.text_edit_singleline(&mut self.hint);
                if response.changed() {
                    self.refresh();
                }
                if ui.button("Dateien waehlen").clicked() {
                    if let Some(files) = rfd::FileDialog::new().pick_files() {
                        self.suggestions = self.engine.suggest_all(&files);
                        self.status = format!("{} Datei(en) zur Pruefung.", files.len());
                    }
                }
            });

            egui::ScrollArea::vertical()
                .max_height(420.0)
                .show(ui, |ui| {
                    egui::Grid::new("rename-grid")
                        .striped(true)
                        .num_columns(3)
                        .spacing([12.0, 8.0])
                        .show(ui, |ui| {
                            ui.strong("");
                            ui.strong("Vorher");
                            ui.strong("Nachher");
                            ui.end_row();
                            for suggestion in &mut self.suggestions {
                                ui.checkbox(&mut suggestion.selected, "");
                                ui.label(
                                    suggestion
                                        .source
                                        .file_name()
                                        .and_then(|name| name.to_str())
                                        .unwrap_or("?"),
                                );
                                ui.text_edit_singleline(&mut suggestion.suggested_name);
                                ui.end_row();
                            }
                        });
                });

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Abbrechen").clicked() {
                    self.suggestions.clear();
                    self.status = "Abgebrochen.".to_string();
                }
                if ui.button("Rueckgaengig").clicked() {
                    let mut journal = UndoJournal::load();
                    let restored = journal.undo().len();
                    self.status = format!("{restored} Umbenennung(en) rueckgaengig gemacht.");
                }
                if ui.button("Uebernehmen").clicked() {
                    self.apply();
                }
            });
            ui.label(&self.status);
        });
    }
}

fn main() -> eframe::Result {
    let args = Args::parse();
    let (ipc_tx, ipc_rx) = bounded(64);

    match TcpListener::bind(("127.0.0.1", INSTANCE_PORT)) {
        Ok(listener) => {
            let ipc_tx_clone = ipc_tx.clone();
            std::thread::spawn(move || {
                use std::io::{BufRead, BufReader};
                for stream in listener.incoming().flatten() {
                    let paths = BufReader::new(stream)
                        .lines()
                        .map_while(Result::ok)
                        .map(PathBuf::from)
                        .collect();
                    let _ = ipc_tx_clone.send(IpcMessage { paths });
                }
            });
        }
        Err(_) => {
            if !args.rename.is_empty() {
                let _ = send_paths(&args.rename);
            }
            return Ok(());
        }
    }

    let native_options = eframe::NativeOptions::default();
    eframe::run_native(
        "rustname",
        native_options,
        Box::new(|cc| Ok(Box::new(RustNameApp::new(cc, ipc_rx, args.rename)))),
    )
}
