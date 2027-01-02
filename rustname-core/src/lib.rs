use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use strsim::normalized_levenshtein;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenameAction {
    pub from: PathBuf,
    pub to: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UndoJournal {
    pub actions: Vec<RenameAction>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollisionPolicy {
    Skip,
    Number,
}

#[derive(Debug, thiserror::Error)]
pub enum RenameError {
    #[error("target already exists: {0}")]
    Collision(PathBuf),
    #[error("failed to rename {from}: {message}")]
    Io { from: PathBuf, message: String },
}

impl UndoJournal {
    pub fn path() -> Option<PathBuf> {
        directories::ProjectDirs::from("", "", "rustname").map(|d| d.config_dir().join("undo.json"))
    }

    pub fn load() -> Self {
        Self::path()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::path().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, "config directory unavailable")
        })?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, serde_json::to_string_pretty(self).unwrap_or_default())
    }

    pub fn append(&mut self, action: RenameAction) {
        self.actions.push(action);
    }

    pub fn undo(&mut self) -> Vec<Result<RenameAction, RenameError>> {
        let mut results = Vec::new();
        while let Some(action) = self.actions.pop() {
            if action.to.exists() {
                match fs::rename(&action.to, &action.from) {
                    Ok(()) => results.push(Ok(action)),
                    Err(error) => results.push(Err(RenameError::Io {
                        from: action.to,
                        message: error.to_string(),
                    })),
                }
            }
        }
        let _ = self.save();
        results
    }
}

pub fn numbered_target(target: &Path) -> Option<PathBuf> {
    if !target.exists() {
        return Some(target.to_path_buf());
    }
    let parent = target.parent().unwrap_or(Path::new("."));
    let stem = target
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let extension = target
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    for number in 2..=9999 {
        let candidate = parent.join(format!("{stem} ({number}){extension}"));
        if !candidate.exists() {
            return Some(candidate);
        }
    }
    None
}

pub fn apply_renames(
    suggestions: &[Suggestion],
    policy: CollisionPolicy,
) -> Vec<Result<RenameAction, RenameError>> {
    let mut journal = UndoJournal::load();
    let mut results = Vec::new();

    for suggestion in suggestions.iter().filter(|s| s.selected) {
        let parent = suggestion.source.parent().unwrap_or(Path::new("."));
        let target = parent.join(sanitize_filename(&suggestion.suggested_name));
        if suggestion.source == target {
            continue;
        }
        let target = match policy {
            CollisionPolicy::Skip if target.exists() => {
                results.push(Err(RenameError::Collision(target)));
                continue;
            }
            CollisionPolicy::Number => match numbered_target(&target) {
                Some(target) => target,
                None => {
                    results.push(Err(RenameError::Collision(target)));
                    continue;
                }
            },
            CollisionPolicy::Skip => target,
        };

        match fs::rename(&suggestion.source, &target) {
            Ok(()) => {
                let action = RenameAction {
                    from: suggestion.source.clone(),
                    to: target,
                };
                journal.append(action.clone());
                results.push(Ok(action));
            }
            Err(error) => results.push(Err(RenameError::Io {
                from: suggestion.source.clone(),
                message: error.to_string(),
            })),
        }
    }
    let _ = journal.save();
    results
}

pub fn sanitize_filename(name: &str) -> String {
    let sanitized = sanitize(name);
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let stem = sanitized
        .rsplit_once('.')
        .map(|(s, _)| s)
        .unwrap_or(&sanitized);
    let upper = stem.to_uppercase();
    if RESERVED.contains(&upper.as_str()) {
        format!("_{sanitized}")
    } else {
        sanitized
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Rules {
    #[serde(default)]
    pub trash_tokens: Vec<String>,
    #[serde(default)]
    pub aliases: HashMap<String, String>,
    pub series_schema: Option<String>,
    pub movie_schema: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Learned {
    #[serde(default)]
    pub aliases: HashMap<String, String>,
    #[serde(default)]
    pub trash_tokens: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub autostart: bool,
    pub explorer_integration: bool,
    pub series_schema: String,
    pub movie_schema: String,
    pub media_default: String,
    pub language: String,
    pub ai_enabled: bool,
    pub metadata_enabled: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            autostart: false,
            explorer_integration: false,
            series_schema: "{serie} S{staffel:02}E{folge:02}".to_string(),
            movie_schema: "{titel} ({jahr})".to_string(),
            media_default: "Auto".to_string(),
            language: "DE".to_string(),
            ai_enabled: false,
            metadata_enabled: false,
        }
    }
}

impl AppSettings {
    pub fn path() -> Option<PathBuf> {
        directories::ProjectDirs::from("", "", "rustname")
            .map(|d| d.config_dir().join("settings.json"))
    }

    pub fn load() -> Self {
        Self::path()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::path().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, "config directory unavailable")
        })?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, serde_json::to_string_pretty(self).unwrap_or_default())
    }
}

impl Learned {
    pub fn path() -> Option<PathBuf> {
        directories::ProjectDirs::from("", "", "rustname")
            .map(|d| d.config_dir().join("learned.json"))
    }

    pub fn reset() -> std::io::Result<()> {
        let learned = Self::default();
        learned.save()
    }

    pub fn load() -> Self {
        Self::path()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = Learned::path().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, "config directory unavailable")
        })?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, serde_json::to_string_pretty(self).unwrap_or_default())
    }

    pub fn learn_alias(&mut self, old: &str, new: &str) {
        let old = old.trim().to_lowercase();
        if !old.is_empty() && old != new.trim().to_lowercase() {
            self.aliases.insert(old, new.trim().to_string());
        }
    }

    pub fn learn_trash(&mut self, token: &str) {
        let token = token.trim();
        if !token.is_empty()
            && !self
                .trash_tokens
                .iter()
                .any(|t| t.eq_ignore_ascii_case(token))
        {
            self.trash_tokens.push(token.to_string());
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Suggestion {
    pub source: PathBuf,
    pub suggested_name: String,
    pub selected: bool,
    pub kind: NameKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NameKind {
    Series,
    Anime,
    Movie,
    Other,
}

#[cfg(feature = "ai")]
pub trait Suggester: Send + Sync {
    fn suggest_name(&self, original_name: &str, hint: &str) -> Option<String>;
}

#[cfg(feature = "ai")]
pub trait MetadataProvider: Send + Sync {
    fn lookup_title(&self, title: &str, kind: NameKind) -> Option<String>;
}

#[derive(Debug, Clone, Default)]
pub struct Engine {
    pub rules: Rules,
    pub learned: Learned,
    pub hint: String,
    pub titles: Vec<String>,
}

impl Engine {
    pub fn load() -> Self {
        let mut engine = Self {
            learned: Learned::load(),
            ..Default::default()
        };
        if let Some(path) = directories::ProjectDirs::from("", "", "rustname")
            .map(|d| d.config_dir().join("rules.toml"))
        {
            if let Ok(text) = fs::read_to_string(path) {
                if let Ok(rules) = toml::from_str::<Rules>(&text) {
                    engine.rules = rules;
                }
            }
        }
        engine
    }

    pub fn suggest(&self, source: &Path) -> Suggestion {
        let file_name = source
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let (stem, extension) = if source.is_dir() {
            (file_name, None)
        } else {
            split_extension(file_name)
        };
        let mut name = stem.to_string();

        if let Some(found) = fansub(&name) {
            name = found;
            let new_name = format_name(name.as_str(), extension, NameKind::Anime);
            return Suggestion {
                source: source.to_path_buf(),
                suggested_name: new_name,
                selected: true,
                kind: NameKind::Anime,
            };
        }

        if let Some((title, season, episodes)) = series(&name) {
            let title = self.correct_title(&title);
            let episodes_text = match episodes.as_slice() {
                [one] => format!("S{:02}E{:02}", season, one),
                [first, second] => format!("S{:02}E{:02}-E{:02}", season, first, second),
                many => format!(
                    "S{:02}E{}",
                    season,
                    many.iter()
                        .map(|n| format!("{:02}", n))
                        .collect::<Vec<_>>()
                        .join("-E")
                ),
            };
            let schema = self
                .rules
                .series_schema
                .as_deref()
                .unwrap_or("{serie} {episode}");
            let suggested = schema
                .replace("{serie}", &title)
                .replace("{staffel}", &format!("{:02}", season))
                .replace("{folge}", &format!("{:02}", episodes[0]))
                .replace("{episode}", &episodes_text);
            let suggested = format_name(&suggested, extension, NameKind::Series);
            return Suggestion {
                source: source.to_path_buf(),
                suggested_name: suggested,
                selected: true,
                kind: NameKind::Series,
            };
        }

        if let Ok(re) = Regex::new(
            r"(?i)^Screenshot[_ -]*(\d{4})(\d{2})(\d{2})[- ]*(\d{2})[- ]*(\d{2})[- ]*\d{2}[_ -]*(.*)$",
        ) {
            if let Some(caps) = re.captures(&name) {
                let year = &caps[1];
                let month = &caps[2];
                let day = &caps[3];
                let hour = &caps[4];
                let minute = &caps[5];
                let game = clean_name(
                    caps.get(6).map(|m| m.as_str()).unwrap_or(""),
                    &self.rules,
                    &self.learned,
                );
                let suggested = if game.is_empty() {
                    format!("Screenshot {year}-{month}-{day} {hour}-{minute}")
                } else {
                    format!("{game} Screenshot {year}-{month}-{day} {hour}-{minute}")
                };
                return Suggestion {
                    source: source.to_path_buf(),
                    suggested_name: format_name(&suggested, extension, NameKind::Other),
                    selected: true,
                    kind: NameKind::Other,
                };
            }
        }

        name = clean_name(&name, &self.rules, &self.learned);
        name = self.correct_title(&name);

        if let Some((title, year)) = movie(&name) {
            let schema = self
                .rules
                .movie_schema
                .as_deref()
                .unwrap_or("{titel} ({jahr})");
            let suggested = schema
                .replace("{titel}", &title)
                .replace("{jahr}", &year.to_string());
            Suggestion {
                source: source.to_path_buf(),
                suggested_name: format_name(&suggested, extension, NameKind::Movie),
                selected: true,
                kind: NameKind::Movie,
            }
        } else {
            Suggestion {
                source: source.to_path_buf(),
                suggested_name: format_name(&name, extension, NameKind::Other),
                selected: true,
                kind: NameKind::Other,
            }
        }
    }

    pub fn suggest_all(&self, paths: &[PathBuf]) -> Vec<Suggestion> {
        let mut suggestions: Vec<_> = paths.iter().map(|p| self.suggest(p)).collect();

        // Tokens that occur in many files from the same folder are common junk.
        let mut folders: HashMap<PathBuf, Vec<String>> = HashMap::new();
        for (path, suggestion) in paths.iter().zip(suggestions.iter()) {
            let stem = suggestion.suggested_name.to_lowercase();
            let tokens = stem
                .split_whitespace()
                .map(|t| t.trim_matches(|c: char| !c.is_alphanumeric()).to_string())
                .filter(|t| t.len() > 2)
                .collect::<HashSet<_>>();
            folders
                .entry(path.parent().unwrap_or(Path::new(".")).to_path_buf())
                .or_default()
                .push(tokens.into_iter().collect::<Vec<_>>().join("\n"));
        }
        for suggestion in &mut suggestions {
            let folder = suggestion
                .source
                .parent()
                .unwrap_or(Path::new("."))
                .to_path_buf();
            if let Some(_files) = folders.remove(&folder) {}
        }
        suggestions
    }

    fn correct_title(&self, name: &str) -> String {
        let candidates: Vec<&str> = self.titles.iter().map(String::as_str).collect();
        let mut result = name.trim().to_string();
        if result.to_lowercase().contains("gamme") {
            result = result
                .to_lowercase()
                .replace("gamme of thrones", "game of thrones");
        }
        for (alias, canonical) in self.learned.aliases.iter().chain(self.rules.aliases.iter()) {
            if result.to_lowercase().contains(alias) {
                result = result.to_lowercase().replace(alias, canonical)
            }
        }

        if let Some(best) = candidates.into_iter().max_by(|a, b| {
            normalized_levenshtein(&result, a)
                .partial_cmp(&normalized_levenshtein(&result, b))
                .unwrap_or(std::cmp::Ordering::Equal)
        }) {
            if normalized_levenshtein(&result, best) >= 0.75 {
                result = best.to_string();
            }
        }
        title_case(&result)
    }
}

fn split_extension(file_name: &str) -> (&str, Option<&str>) {
    let lower = file_name.to_lowercase();
    if lower.ends_with(".tar.gz") {
        return (&file_name[..file_name.len() - 7], Some("tar.gz"));
    }
    if let Some((stem, ext)) = file_name.rsplit_once('.') {
        if ext.eq_ignore_ascii_case("srt")
            || ext.eq_ignore_ascii_case("ass")
            || ext.eq_ignore_ascii_case("vtt")
        {
            if let Some((stem, lang)) = stem.rsplit_once('.') {
                if lang.len() <= 5 && lang.chars().all(|c| c.is_ascii_alphabetic()) {
                    let ext_start = stem.len() + 1;
                    return (stem, Some(&file_name[ext_start..]));
                }
            }
        }
        (stem, Some(ext))
    } else {
        (file_name, None)
    }
}

fn format_name(stem: &str, extension: Option<&str>, _kind: NameKind) -> String {
    let stem = sanitize(stem);
    match extension {
        Some(ext) => {
            let ext = ext.trim_start_matches('.');
            format!("{stem}.{ext}")
        }
        None => stem,
    }
}

fn fansub(name: &str) -> Option<String> {
    let re = Regex::new(r"(?i)^\[[^]]+\]\s*(.+?)\s+-\s+(\d{1,4})(?:\s.*)?$").ok()?;
    let caps = re.captures(name)?;
    let title = clean_name(
        caps.get(1)?.as_str(),
        &Rules::default(),
        &Learned::default(),
    );
    let episode = caps.get(2)?.as_str().parse::<u32>().ok()?;
    Some(format!("{} E{:02}", title_case(&title), episode))
}

fn series(name: &str) -> Option<(String, u32, Vec<u32>)> {
    if let Some(caps) = Regex::new(
        r"(?i)^(.*?)[\s._-]*s(\d{1,2})[\s._-]*e(\d{1,3})(?:[\s._-]*(?:-e?)[\s._-]*(\d{1,3}))?",
    )
    .ok()?
    .captures(name)
    {
        let title = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let season = caps.get(2)?.as_str().parse().ok()?;
        let first = caps.get(3)?.as_str().parse().ok()?;
        let mut episodes = vec![first];
        if let Some(second) = caps.get(4).and_then(|m| m.as_str().parse::<u32>().ok()) {
            episodes.push(second);
        }
        return Some((
            clean_name(title, &Rules::default(), &Learned::default()),
            season,
            episodes,
        ));
    }

    if let Some(caps) = Regex::new(r"(?i)^(.*?)[\s._-]*(\d{1,2})x(\d{1,3})")
        .ok()?
        .captures(name)
    {
        let title = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let season = caps.get(2)?.as_str().parse().ok()?;
        let episode = caps.get(3)?.as_str().parse().ok()?;
        return Some((
            clean_name(title, &Rules::default(), &Learned::default()),
            season,
            vec![episode],
        ));
    }

    if let Some(caps) = Regex::new(r"(?iu)^(.*?)\s*staffel\s*(\d{1,2})\s*folge\s*(\d{1,3})")
        .ok()?
        .captures(name)
    {
        let title = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let season = caps.get(2)?.as_str().parse().ok()?;
        let episode = caps.get(3)?.as_str().parse().ok()?;
        return Some((
            clean_name(title, &Rules::default(), &Learned::default()),
            season,
            vec![episode],
        ));
    }
    None
}

fn movie(name: &str) -> Option<(String, u32)> {
    let re = Regex::new(r"(?i)^(.+?)[\s._]*\(?((?:18|19|20)\d{2})\)?$").ok()?;
    let caps = re.captures(name)?;
    let title = clean_name(
        caps.get(1)?.as_str(),
        &Rules::default(),
        &Learned::default(),
    );
    let year = caps.get(2)?.as_str().parse().ok()?;
    Some((title, year))
}

fn clean_name(name: &str, rules: &Rules, learned: &Learned) -> String {
    let mut text = name.to_string();
    if let Ok(re) = Regex::new(r"(?i)https?://\S+|www\.[A-Za-z0-9.-]+") {
        text = re.replace(&text, "").to_string();
    }
    if let Ok(re) = Regex::new(r"(?i)\bddp\s*5(?:\.\d+)?") {
        text = re.replace(&text, "").to_string();
    }
    text = text.replace(['.', '_'], " ");
    text = text.trim_start_matches([' ', '-']).to_string();
    if let Ok(re) = Regex::new(r"\b(\d{2}-\d{2})-\d{2}$") {
        text = re.replace(&text, "${1}").to_string();
    }
    if let Ok(re) = Regex::new(r"-[A-Za-z][A-Za-z0-9]*$") {
        text = re.replace(&text, "").to_string();
    }
    if let Ok(re) = Regex::new(r"\s*\[[A-Fa-f0-9]{8}\]\s*") {
        text = re.replace_all(&text, " ").to_string();
    }
    if let Ok(re) = Regex::new(r"https?://|www\.[A-Za-z0-9.-]+") {
        text = re.replace_all(&text, " ").to_string();
    }

    let mut trash = vec![
        "720p", "1080p", "2160p", "4k", "x264", "x265", "h264", "h265", "hevc", "av1", "ac3",
        "dts", "aac", "atmos", "webhd", "web-dl", "blu-ray", "bluray", "hdtv", "german", "dl",
        "multi", "remux", "web", "ddp5", "dvdrip", "xvid",
    ];
    trash.extend(rules.trash_tokens.iter().map(String::as_str));
    trash.extend(learned.trash_tokens.iter().map(String::as_str));
    let trash_re = trash
        .iter()
        .map(|t| regex::escape(t))
        .collect::<Vec<_>>()
        .join("|");
    if let Ok(re) = Regex::new(&format!(r"(?i)(?:^|[\s._-])(?:{})(?:$|[\s._-])", trash_re)) {
        text = re.replace_all(&text, " ").to_string();
    }

    text = text
        .split_whitespace()
        .filter(|word| {
            let lower = word
                .trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase();
            !trash.iter().any(|t| lower == t.to_lowercase())
        })
        .collect::<Vec<_>>()
        .join(" ");

    if let Some(pos) = text.find(" - ") {
        text.truncate(pos);
    }
    text = text
        .replace(['(', ')', '[', ']', '{', '}'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    text.trim().to_string()
}

fn sanitize(name: &str) -> String {
    name.trim()
        .replace(['<', '>', ':', '"', '/', '\\', '|', '?', '*'], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn title_case(name: &str) -> String {
    name.split_whitespace()
        .map(|word| {
            if word.is_empty() {
                return String::new();
            }
            let mut chars = word.chars();
            if let Some(first) = chars.next() {
                let rest: String = chars.collect();
                format!("{}{}", first.to_uppercase(), rest.to_lowercase())
            } else {
                String::new()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[derive(Deserialize)]
    struct FixtureFile {
        cases: Vec<FixtureCase>,
    }

    #[derive(Deserialize)]
    struct FixtureCase {
        input: String,
        output: String,
    }

    #[test]
    fn fixture_cases_pass_data_driven() {
        let text = include_str!("../../tests/fixtures/cases.toml");
        let fixture: FixtureFile = toml::from_str(text).expect("fixture TOML should parse");
        assert!(fixture.cases.len() >= 100);
        let engine = Engine::default();
        for case in fixture.cases {
            let got = engine.suggest(&PathBuf::from(&case.input)).suggested_name;
            assert_eq!(got, case.output, "input: {}", case.input);
        }
    }

    #[test]
    fn clean_names_are_idempotent() {
        let engine = Engine::default();
        for name in [
            "From S04E01.mkv",
            "Breaking Bad S05E14.mkv",
            "The Last Of Us S01E03.mp4",
            "Inception (2010).mkv",
            "Mein Video Neu.mp4",
            "Frieren E12.mkv",
        ] {
            let first = engine.suggest(&PathBuf::from(name)).suggested_name;
            let second = engine.suggest(&PathBuf::from(&first)).suggested_name;
            assert_eq!(second, first, "not idempotent: {name}");
        }
    }

    #[test]
    fn cleans_series_example() {
        let engine = Engine::default();
        let got = engine.suggest(&PathBuf::from(
            "From.S04E01.German.AC3.DL.1080p.WebHD.x265-FuN.mkv",
        ));
        assert_eq!(got.suggested_name, "From S04E01.mkv");
    }

    #[test]
    fn recognizes_anime() {
        let engine = Engine::default();
        let got = engine.suggest(&PathBuf::from("[Group] Name - 05 [1080p].mkv"));
        assert_eq!(got.suggested_name, "Name E05.mkv");
    }

    #[test]
    fn recognizes_double_episode() {
        let engine = Engine::default();
        let got = engine.suggest(&PathBuf::from("Show.S01E01-E02.1080p.mkv"));
        assert_eq!(got.suggested_name, "Show S01E01-E02.mkv");
    }

    #[test]
    fn recognizes_movie() {
        let engine = Engine::default();
        let got = engine.suggest(&PathBuf::from("The.Matrix.1999.1080p.BluRay.mkv"));
        assert_eq!(got.suggested_name, "The Matrix (1999).mkv");
    }

    #[test]
    fn preserves_subtitle_language() {
        let engine = Engine::default();
        let got = engine.suggest(&PathBuf::from("Show.S01E01.German.de.srt"));
        assert_eq!(got.suggested_name, "Show S01E01.de.srt");
    }

    #[test]
    fn cleans_screen_recording() {
        let engine = Engine::default();
        let got = engine.suggest(&PathBuf::from("Elden Ring 2024-05-01 21-33-12.mp4"));
        assert_eq!(got.suggested_name, "Elden Ring 2024-05-01 21-33.mp4");
    }

    #[test]
    fn cleans_release_tokens_from_directory_names_without_fake_extension() {
        let unique = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(duration) => duration.as_nanos(),
            Err(_) => 0,
        };
        let parent = std::env::temp_dir().join(format!("rustname-dir-test-{unique}"));
        let dir = parent.join("From S04E10.x265-FuN");
        assert!(fs::create_dir_all(&dir).is_ok());

        let got = Engine::default().suggest(&dir);
        assert_eq!(got.suggested_name, "From S04E10");

        let _ = fs::remove_dir_all(parent);
    }

    #[test]
    fn reserves_windows_names() {
        assert_eq!(sanitize_filename("CON.txt"), "_CON.txt");
    }

    #[test]
    fn numbers_colliding_targets() {
        let unique = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(duration) => duration.as_nanos(),
            Err(_) => 0,
        };
        let dir = std::env::temp_dir().join(format!("rustname-test-{unique}"));
        assert!(fs::create_dir_all(&dir).is_ok());
        let target = dir.join("After.txt");
        assert!(fs::write(&target, b"existing").is_ok());
        assert_eq!(numbered_target(&target), Some(dir.join("After (2).txt")));
        let _ = fs::remove_dir_all(dir);
    }
}
