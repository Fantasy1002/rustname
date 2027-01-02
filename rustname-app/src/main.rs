#![cfg_attr(all(target_os = "windows", not(test)), windows_subsystem = "windows")]

use clap::Parser;
use crossbeam_channel::{bounded, Receiver};
use eframe::egui;
use rustname_core::{
    apply_renames, AppSettings, CollisionPolicy, Engine, Learned, Suggestion, UndoJournal,
};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem},
    TrayIconBuilder,
};

const INSTANCE_PORT: u16 = 47631;

type TraySetup = (
    Option<tray_icon::TrayIcon>,
    Receiver<MenuEvent>,
    MenuItem,
    MenuItem,
    MenuItem,
    MenuItem,
);

#[derive(Debug, Parser)]
#[command(name = "rustname", about = "Intelligent file renaming")]
struct Args {
    #[arg(long = "rename", num_args = 1..)]
    rename: Vec<PathBuf>,
    #[arg(long)]
    background: bool,
    #[arg(long)]
    shutdown: bool,
    #[arg(long)]
    configure_install: bool,
    #[arg(long, action = clap::ArgAction::Set)]
    autostart: Option<bool>,
    #[arg(long, action = clap::ArgAction::Set)]
    explorer_integration: Option<bool>,
}

#[derive(Clone)]
struct IpcMessage {
    paths: Vec<PathBuf>,
    shutdown: bool,
}

fn send_paths(paths: &[PathBuf]) -> std::io::Result<()> {
    use std::io::Write;
    let mut stream = TcpStream::connect(("127.0.0.1", INSTANCE_PORT))?;
    for path in paths {
        let path = path.to_str().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "path cannot be represented as UTF-8 for IPC",
            )
        })?;
        writeln!(stream, "{path}")?;
    }
    Ok(())
}

fn send_shutdown() -> std::io::Result<()> {
    use std::io::Write;
    let mut stream = TcpStream::connect(("127.0.0.1", INSTANCE_PORT))?;
    writeln!(stream, "__RUSTNAME_SHUTDOWN__")
}

fn merge_paths(target: &mut Vec<PathBuf>, incoming: impl IntoIterator<Item = PathBuf>) {
    for path in incoming {
        if !target.contains(&path) {
            target.push(path);
        }
    }
}

#[cfg(windows)]
fn install_context_menu() -> std::io::Result<()> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};

    let exe = std::env::current_exe()?;
    let exe = exe.to_str().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "executable path cannot be represented as Unicode",
        )
    })?;
    let current_user = RegKey::predef(HKEY_CURRENT_USER);
    for base in [
        r"Software\Classes\*\shell\rustname",
        r"Software\Classes\Directory\shell\rustname",
    ] {
        let (verb, _) = current_user.create_subkey(base)?;
        verb.set_value("MUIVerb", &"Mit rustname umbenennen")?;
        verb.set_value("Icon", &exe)?;
        let (command, _) = verb.create_subkey("command")?;
        command.set_value("", &format!("\"{exe}\" --rename \"%1\""))?;
    }
    Ok(())
}

#[cfg(windows)]
fn uninstall_context_menu() -> std::io::Result<()> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};

    let current_user = RegKey::predef(HKEY_CURRENT_USER);
    for base in [
        r"Software\Classes\*\shell\rustname",
        r"Software\Classes\Directory\shell\rustname",
    ] {
        match current_user.delete_subkey_all(base) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

#[cfg(windows)]
fn update_context_menu(enabled: bool) -> std::io::Result<()> {
    if enabled {
        install_context_menu()
    } else {
        uninstall_context_menu()
    }
}

#[cfg(windows)]
fn install_autostart() -> std::io::Result<()> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};

    let exe = std::env::current_exe()?;
    let exe = exe.to_str().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "executable path cannot be represented as Unicode",
        )
    })?;
    let current_user = RegKey::predef(HKEY_CURRENT_USER);
    let (run_key, _) =
        current_user.create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")?;
    run_key.set_value("rustname", &format!("\"{exe}\" --background"))
}

#[cfg(windows)]
fn uninstall_autostart() -> std::io::Result<()> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};

    let current_user = RegKey::predef(HKEY_CURRENT_USER);
    let run_key = match current_user.open_subkey_with_flags(
        r"Software\Microsoft\Windows\CurrentVersion\Run",
        winreg::enums::KEY_SET_VALUE,
    ) {
        Ok(key) => key,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    match run_key.delete_value("rustname") {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

#[cfg(windows)]
fn update_autostart(enabled: bool) -> std::io::Result<()> {
    if enabled {
        install_autostart()
    } else {
        uninstall_autostart()
    }
}

fn configure_install(args: &Args) -> std::io::Result<()> {
    let mut settings = AppSettings::load();
    if let Some(enabled) = args.autostart {
        settings.autostart = enabled;
    }
    if let Some(enabled) = args.explorer_integration {
        settings.explorer_integration = enabled;
    }
    settings.save()?;
    #[cfg(windows)]
    {
        update_autostart(settings.autostart)?;
        update_context_menu(settings.explorer_integration)?;
    }
    Ok(())
}

fn apply_platform_settings(settings: &AppSettings) {
    #[cfg(target_os = "windows")]
    {
        if let Err(error) = update_autostart(settings.autostart) {
            tracing::error!(%error, "failed to update Windows autostart");
        }
        if let Err(error) = update_context_menu(settings.explorer_integration) {
            tracing::error!(%error, "failed to update Windows Explorer integration");
        }
    }

    #[cfg(target_os = "linux")]
    {
        if let (Some(config), Ok(exe)) = (
            directories::ProjectDirs::from("", "", "rustname")
                .map(|d| d.config_dir().to_path_buf()),
            std::env::current_exe(),
        ) {
            let autostart = config.join("autostart");
            let _ = std::fs::create_dir_all(&autostart);
            let desktop = autostart.join("rustname.desktop");
            if settings.autostart {
                let text = format!(
                    "[Desktop Entry]\nName=rustname\nExec={}\nType=Application\nTerminal=false\n",
                    exe.display()
                );
                let _ = std::fs::write(desktop, text);
            } else {
                let _ = std::fs::remove_file(desktop);
            }

            let data = directories::ProjectDirs::from("", "", "rustname")
                .map(|d| d.data_dir().to_path_buf())
                .unwrap_or_else(|| config.join("share"));
            let nemo = data.join("nemo/actions");
            let dolphin = data.join("kio/servicemenus");
            let nautilus = data.join("nautilus/scripts");
            let _ = std::fs::create_dir_all(&nemo);
            let _ = std::fs::create_dir_all(&dolphin);
            let _ = std::fs::create_dir_all(&nautilus);
            let nemo_file = nemo.join("rustname.nemo_action");
            let dolphin_file = dolphin.join("rustname.desktop");
            let nautilus_file = nautilus.join("Mit rustname umbenennen");

            if settings.explorer_integration {
                let nemo_text = format!(
                    "[Nemo Action]\nName=Mit rustname umbenennen\nComment=Dateien intelligent umbenennen\nExec={} --rename %F\nSelection=notnone\nMimetypes=all/all;\n",
                    exe.display()
                );
                let dolphin_text = format!(
                    "[Desktop Entry]\nType=Service\nX-KDE-ServiceTypes=KonqPopupMenu/Plugin\nMimeType=all/all;\nActions=rustname;\n[Desktop Action rustname]\nName=Mit rustname umbenennen\nExec={} --rename %F\n",
                    exe.display()
                );
                let nautilus_text = format!(
                    "#!/usr/bin/env sh\n{} --rename \"$NAUTILUS_SCRIPT_SELECTED_FILE_PATHS\"\n",
                    exe.display()
                );
                let _ = std::fs::write(&nemo_file, nemo_text);
                let _ = std::fs::write(&dolphin_file, dolphin_text);
                let _ = std::fs::write(&nautilus_file, nautilus_text);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if let Ok(mut permissions) =
                        std::fs::metadata(&nautilus_file).and_then(|m| Ok(m.permissions()))
                    {
                        permissions.set_mode(0o755);
                        let _ = std::fs::set_permissions(&nautilus_file, permissions);
                    }
                }

                let thunar = directories::BaseDirs::new()
                    .map(|d| d.home_dir().join(".config/Thunar/uca.xml"))
                    .unwrap_or_default();
                if let Some(parent) = thunar.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let mut xml = std::fs::read_to_string(&thunar)
                    .unwrap_or_else(|_| "<actions>\n</actions>\n".to_string());
                xml = xml
                    .lines()
                    .filter(|line| !line.contains("rustname-thunar-action"))
                    .collect::<Vec<_>>()
                    .join("\n");
                let entry = format!(
                    "\n<!-- rustname-thunar-action:start -->\n<action>\n  <icon>edit-rename</icon>\n  <name>Mit rustname umbenennen</name>\n  <command>{} --rename %F</command>\n  <description>Ausgewählte Dateien umbenennen</description>\n  <patterns>*</patterns>\n  <startup>notify</startup>\n  <directories/> <audio-files/> <image-files/> <text-files/> <video-files/> <other-files/>\n</action>\n<!-- rustname-thunar-action:end -->\n",
                    exe.display()
                );
                if let Some(close) = xml.find("</actions>") {
                    xml.insert_str(close, &entry);
                } else {
                    xml.push_str(&entry);
                }
                let _ = std::fs::write(thunar, xml);
            } else {
                let _ = std::fs::remove_file(nemo_file);
                let _ = std::fs::remove_file(dolphin_file);
                let _ = std::fs::remove_file(nautilus_file);
                if let Some(home) = directories::BaseDirs::new().map(|d| d.home_dir().to_path_buf())
                {
                    let thunar = home.join(".config/Thunar/uca.xml");
                    if let Ok(xml) = std::fs::read_to_string(&thunar) {
                        let start = xml.find("<!-- rustname-thunar-action:start -->");
                        let end = xml.find("<!-- rustname-thunar-action:end -->");
                        if let (Some(start), Some(end)) = (start, end) {
                            let end = end + "<!-- rustname-thunar-action:end -->".len();
                            let mut cleaned = xml;
                            cleaned.replace_range(start..end, "");
                            let _ = std::fs::write(thunar, cleaned);
                        }
                    }
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(app) = std::env::current_exe() {
            let enabled = settings.autostart;
            let script = if enabled {
                format!(
                    "tell application \"System Events\" to make login item at end with properties {{path:\"{}\", hidden:true}}",
                    app.display()
                )
            } else {
                "tell application \"System Events\" to delete login item \"rustname\"".to_string()
            };
            let _ = std::process::Command::new("osascript")
                .args(["-e", &script])
                .status();
        }
        if let (Some(home), Ok(app)) = (
            directories::BaseDirs::new().map(|d| d.home_dir().to_path_buf()),
            std::env::current_exe(),
        ) {
            let workflow = home.join("Library/Services/rustname.workflow");
            if settings.explorer_integration {
                let contents = workflow.join("Contents");
                let _ = std::fs::create_dir_all(&contents);
                let info = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>rustname</string>
</dict></plist>"#;
                let document = format!(
                    r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>AMApplicationBuild</key><string>1</string>
<key>AMApplicationVersion</key><string>1.0</string>
<key>AMAcceptsInput</key><true/>
<key>AMAcceptsOutput</key><false/>
<key>AMRequiredResources</key><array/>
<key>AMWorkflowItemName</key><string>Mit rustname umbenennen</string>
<key>AMWorkflowName</key><string>rustname</string>
<key>actions</key><array><dict>
<key>action</key><dict><key>BundleIdentifier</key><string>com.apple.RunShellScript</string></dict>
<key>inputPaths</key><array/>
<key>serviceInput</key><string>files</string>
<key>shellScript</key><string>for f in "$@"; do "{}" --rename "$f"; done</string>
</dict></array>
</dict></plist>"#,
                    app.display()
                );
                let _ = std::fs::write(contents.join("Info.plist"), info);
                let _ = std::fs::write(contents.join("document.wflow"), document);
            } else {
                let _ = std::fs::remove_dir_all(&workflow);
            }
        }
    }
}

fn build_tray() -> Option<TraySetup> {
    let menu = Menu::new();
    let select = MenuItem::new("Dateien auswählen...", true, None);
    let settings = MenuItem::new("Einstellungen", true, None);
    let undo = MenuItem::new("Rückgängig", true, None);
    let quit = MenuItem::new("Beenden", true, None);
    let _ = menu.append(&select);
    let _ = menu.append(&settings);
    let _ = menu.append(&undo);
    let _ = menu.append(&quit);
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
    let tray = TrayIconBuilder::new()
        .with_tooltip("rustname")
        .with_icon(icon)
        .with_menu(Box::new(menu))
        .build()
        .ok()?;
    Some((
        Some(tray),
        MenuEvent::receiver().clone(),
        select,
        settings,
        undo,
        quit,
    ))
}

struct RustNameApp {
    engine: Engine,
    suggestions: Vec<Suggestion>,
    hint: String,
    status: String,
    ipc_rx: Receiver<IpcMessage>,
    _tray: Option<tray_icon::TrayIcon>,
    menu_rx: Receiver<MenuEvent>,
    tray_select: MenuItem,
    tray_settings: MenuItem,
    tray_undo: MenuItem,
    tray_quit: MenuItem,
    settings: AppSettings,
    settings_open: bool,
    pending_paths: Vec<PathBuf>,
    pending_deadline: Option<Instant>,
}

impl RustNameApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        ipc_rx: Receiver<IpcMessage>,
        paths: Vec<PathBuf>,
    ) -> Self {
        cc.egui_ctx.set_theme(egui::Theme::Light);
        let mut engine = Engine::load();
        let loaded_settings = AppSettings::load();
        engine.rules.series_schema = Some(loaded_settings.series_schema.clone());
        engine.rules.movie_schema = Some(loaded_settings.movie_schema.clone());
        engine.hint.clear();
        let suggestions = engine.suggest_all(&paths);
        let pending_deadline =
            (!paths.is_empty()).then(|| Instant::now() + Duration::from_millis(400));
        let tray = build_tray();
        apply_platform_settings(&loaded_settings);
        let (tray_icon, menu_rx, tray_select, tray_settings, tray_undo, tray_quit) = tray
            .unwrap_or_else(|| {
                let select = MenuItem::new("Dateien auswählen...", true, None);
                let settings = MenuItem::new("Einstellungen", true, None);
                let undo = MenuItem::new("Rückgängig", true, None);
                let quit = MenuItem::new("Beenden", true, None);
                (
                    None,
                    MenuEvent::receiver().clone(),
                    select,
                    settings,
                    undo,
                    quit,
                )
            });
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
            _tray: tray_icon,
            menu_rx,
            tray_select,
            tray_settings,
            tray_undo,
            tray_quit,
            settings: loaded_settings,
            settings_open: false,
            pending_paths: paths,
            pending_deadline,
        }
    }

    fn pick_files(&mut self) {
        if let Some(files) = rfd::FileDialog::new().pick_files() {
            self.suggestions = self.engine.suggest_all(&files);
            self.status = format!("{} Datei(en) zur Pruefung.", files.len());
        }
    }

    fn undo(&mut self) {
        let mut journal = UndoJournal::load();
        let restored = journal.undo().len();
        self.status = format!("{restored} Umbenennung(en) rueckgaengig gemacht.");
    }

    fn save_settings(&mut self) {
        if let Err(error) = self.settings.save() {
            self.status = format!("Einstellungen konnten nicht gespeichert werden: {error}");
        } else {
            #[cfg(windows)]
            {
                if let Err(error) = update_autostart(self.settings.autostart) {
                    self.status = format!("Autostart-Änderung fehlgeschlagen: {error}");
                    return;
                }
                if let Err(error) = update_context_menu(self.settings.explorer_integration) {
                    self.status = format!("Explorer-Integration fehlgeschlagen: {error}");
                    return;
                }
            }
            self.engine.rules.series_schema = Some(self.settings.series_schema.clone());
            self.engine.rules.movie_schema = Some(self.settings.movie_schema.clone());
            apply_platform_settings(&self.settings);
            self.status = "Einstellungen gespeichert.".to_string();
            self.refresh();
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
            if message.shutdown {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                continue;
            }
            merge_paths(&mut self.pending_paths, message.paths);
            self.pending_deadline = Some(Instant::now() + Duration::from_millis(400));
            ctx.request_repaint();
        }
        if self
            .pending_deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            let paths = std::mem::take(&mut self.pending_paths);
            self.suggestions = self.engine.suggest_all(&paths);
            self.status = format!("{} Datei(en) zur Pruefung.", paths.len());
            self.pending_deadline = None;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        } else if let Some(deadline) = self.pending_deadline {
            ctx.request_repaint_after(deadline.saturating_duration_since(Instant::now()));
        }
        while let Ok(event) = self.menu_rx.try_recv() {
            if event.id == self.tray_select.id() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                self.pick_files();
            } else if event.id == self.tray_settings.id() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                self.settings_open = true;
            } else if event.id == self.tray_undo.id() {
                self.undo();
            } else if event.id == self.tray_quit.id() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            ctx.request_repaint();
        }

        let dropped_paths: Vec<PathBuf> = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .filter_map(|file| file.path.clone())
                .collect()
        });
        if !dropped_paths.is_empty() {
            self.suggestions = self.engine.suggest_all(&dropped_paths);
            self.status = format!("{} Datei(en) per Drag & Drop.", dropped_paths.len());
        }

        if self.settings_open {
            egui::Window::new("Einstellungen")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.checkbox(&mut self.settings.autostart, "Autostart");
                    ui.checkbox(
                        &mut self.settings.explorer_integration,
                        "Explorer-Integration",
                    );
                    ui.label("Serienschema");
                    ui.text_edit_singleline(&mut self.settings.series_schema);
                    ui.label("Filmschema");
                    ui.text_edit_singleline(&mut self.settings.movie_schema);
                    ui.label("Medientyp-Standard");
                    egui::ComboBox::from_id_salt("media-default")
                        .selected_text(&self.settings.media_default)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.settings.media_default,
                                "Auto".to_string(),
                                "Automatisch",
                            );
                            ui.selectable_value(
                                &mut self.settings.media_default,
                                "Series".to_string(),
                                "Serie",
                            );
                            ui.selectable_value(
                                &mut self.settings.media_default,
                                "Movie".to_string(),
                                "Film",
                            );
                            ui.selectable_value(
                                &mut self.settings.media_default,
                                "Other".to_string(),
                                "Sonstiges",
                            );
                        });
                    ui.label("Sprache");
                    egui::ComboBox::from_id_salt("language")
                        .selected_text(self.settings.language.clone())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.settings.language,
                                "DE".to_string(),
                                "Deutsch",
                            );
                            ui.selectable_value(
                                &mut self.settings.language,
                                "EN".to_string(),
                                "English",
                            );
                        });
                    ui.checkbox(&mut self.settings.ai_enabled, "KI-Vorschläge (optional)");
                    ui.checkbox(
                        &mut self.settings.metadata_enabled,
                        "Metadatenabfrage (optional)",
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Speichern").clicked() {
                            self.save_settings();
                        }
                        if ui.button("Trainingsdaten zurücksetzen").clicked() {
                            if Learned::reset().is_ok() {
                                self.status = "Trainingsdaten zurückgesetzt.".to_string();
                            } else {
                                self.status = "Trainingsdaten konnten nicht zurückgesetzt werden."
                                    .to_string();
                            }
                        }
                        if ui.button("Schließen").clicked() {
                            self.settings_open = false;
                        }
                    });
                });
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
                    self.pick_files();
                }
                if ui.button("Einstellungen").clicked() {
                    self.settings_open = true;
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
                    self.undo();
                }
                if ui.button("Uebernehmen").clicked() {
                    self.apply();
                }
            });
            ui.label(&self.status);
        });
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();
    let args = Args::parse();
    if args.configure_install {
        configure_install(&args)?;
        return Ok(());
    }
    if args.shutdown {
        let _ = send_shutdown();
        return Ok(());
    }
    let (ipc_tx, ipc_rx) = bounded(64);

    match TcpListener::bind(("127.0.0.1", INSTANCE_PORT)) {
        Ok(listener) => {
            let ipc_tx_clone = ipc_tx.clone();
            std::thread::spawn(move || {
                use std::io::{BufRead, BufReader};
                for stream in listener.incoming().flatten() {
                    let lines: Vec<String> = BufReader::new(stream)
                        .lines()
                        .map_while(Result::ok)
                        .collect();
                    let shutdown = lines.iter().any(|line| line == "__RUSTNAME_SHUTDOWN__");
                    let paths = lines
                        .into_iter()
                        .filter(|line| line != "__RUSTNAME_SHUTDOWN__")
                        .map(PathBuf::from)
                        .collect();
                    let _ = ipc_tx_clone.send(IpcMessage { paths, shutdown });
                }
            });
        }
        Err(_) => {
            if !args.rename.is_empty() {
                if let Err(error) = send_paths(&args.rename) {
                    tracing::error!(%error, "failed to forward rename request to running instance");
                }
            }
            return Ok(());
        }
    }

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_visible(!args.background && args.rename.is_empty()),
        ..Default::default()
    };
    eframe::run_native(
        "rustname",
        native_options,
        Box::new(|cc| Ok(Box::new(RustNameApp::new(cc, ipc_rx, args.rename)))),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batches_paths_without_duplicate_entries() {
        let mut paths = vec![PathBuf::from(r"C:\media\one.mkv")];
        merge_paths(
            &mut paths,
            [
                PathBuf::from(r"C:\media\two.mkv"),
                PathBuf::from(r"C:\media\one.mkv"),
            ],
        );
        assert_eq!(
            paths,
            [
                PathBuf::from(r"C:\media\one.mkv"),
                PathBuf::from(r"C:\media\two.mkv")
            ]
        );
    }

    #[test]
    fn parses_multi_path_and_background_arguments() {
        let args = Args::try_parse_from([
            "rustname",
            "--rename",
            r"C:\media\one.mkv",
            r"C:\media\two.mkv",
            "--background",
        ])
        .expect("valid command-line arguments");
        assert_eq!(args.rename.len(), 2);
        assert!(args.background);
        assert!(!args.shutdown);
    }
}
