//! Recognises what a file is and which program of the suite it belongs to.

use crate::model::{App, Kind};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Raise this when the rules here change. Unchanged files are then read again.
pub(crate) const VERSION: i64 = 2;

/// Larger JSON files are listed, but not read.
const MAX_JSON: u64 = 4 * 1024 * 1024;
const MAX_TEXT: usize = 200;

/// What a file says about itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Content {
    /// Value of the `format` field, such as `ambiton-preset`.
    pub format: String,
    pub title: String,
    pub category: String,
}

/// What the extension says. `None` for files the archive does not list.
pub(crate) fn kind_of(name: &str) -> Option<Kind> {
    let (stem, extension) = name.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    Some(match extension.to_ascii_lowercase().as_str() {
        "wav" | "flac" | "ogg" | "mp3" => Kind::Audio,
        "mid" | "midi" => Kind::Midi,
        "musiton" => Kind::Song,
        "ambiton" => Kind::Preset,
        "json" => Kind::Data,
        "umat" => Kind::Material,
        "uminst" => Kind::MaterialInstance,
        "uprefab" => Kind::Prefab,
        "ucue" => Kind::SoundCue,
        "glb" | "gltf" => Kind::Model,
        "png" => Kind::Image,
        _ => return None,
    })
}

/// True for kinds whose file is JSON with details worth reading.
pub(crate) fn has_content(kind: Kind) -> bool {
    use Kind::*;
    matches!(
        kind,
        Preset | Data | Material | MaterialInstance | Prefab | SoundCue
    )
}

/// Combines the evidence: file types only one program writes, then what the file
/// says, then where it is.
pub(crate) fn classify(kind: Kind, format: &str, location: App) -> (App, Kind) {
    match kind {
        Kind::Song => (App::Musiton, kind),
        // Of the kinds `kind_of` gives, only `.ambiton` is a preset by its name.
        Kind::Preset => (App::Ambiton, kind),
        Kind::Material | Kind::MaterialInstance | Kind::Prefab | Kind::SoundCue => {
            (App::Ungine, kind)
        }
        Kind::Data if format.starts_with("ambiton") => (App::Ambiton, Kind::Preset),
        Kind::Data if format.starts_with("soundify") => (App::Soundify, Kind::Preset),
        // The Soundify preset format is not fixed yet; its folder has to do.
        Kind::Data if location == App::Soundify => (App::Soundify, Kind::Preset),
        _ => (location, kind),
    }
}

/// Reads the details of a JSON file. Broken or huge files have none; an error
/// means that the file could not be read now, for example because it is locked.
pub(crate) fn read_content(path: &Path, size: u64) -> std::io::Result<Content> {
    if size > MAX_JSON {
        return Ok(Content::default());
    }
    let bytes = std::fs::read(path)?;
    Ok(std::str::from_utf8(&bytes).map_or_else(|_| Content::default(), parse_content))
}

fn parse_content(text: &str) -> Content {
    let text = text.trim_start_matches('\u{feff}');
    let Ok(json) = serde_json::from_str::<serde_json::Value>(text) else {
        return Content::default();
    };
    let field = |keys: &[&str]| {
        keys.iter()
            .find_map(|key| json.get(key)?.as_str())
            .map(|value| value.trim().chars().take(MAX_TEXT).collect())
            .unwrap_or_default()
    };
    Content {
        format: field(&["format"]),
        // Ambiton presets have no name; their variant says what they sound like.
        title: field(&["name", "title", "variant"]),
        category: field(&["category"]),
    }
}

/// Finds the program a folder belongs to, looking upwards from it. Remembers
/// folders, so one scan needs one of these.
#[derive(Default)]
pub(crate) struct Locator {
    folders: HashMap<PathBuf, Place>,
}

#[derive(Clone, Copy)]
struct Place {
    app: App,
    is_song: bool,
}

impl Locator {
    /// The program the files directly in `folder` belong to.
    pub fn app(&mut self, folder: &Path) -> App {
        self.place(folder).app
    }

    /// True for a folder like `Energy/` with `Energy.musiton` in it.
    pub fn is_song(&mut self, folder: &Path) -> bool {
        self.place(folder).is_song
    }

    fn place(&mut self, folder: &Path) -> Place {
        if let Some(place) = self.folders.get(folder) {
            return *place;
        }
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        let (mut is_song, mut is_project) = (false, false);
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let file = PathBuf::from(entry.file_name());
            let has = |extension| file.extension().is_some_and(|e| e == extension);
            is_project |= has("ungineproj");
            is_song |= has("musiton") && file.file_stem().is_some_and(|s| *s == *name);
        }
        let app = if is_project {
            App::Ungine
        } else if is_song {
            App::Musiton
        } else if let Some(app) = app_in_name(&name) {
            app
        } else {
            folder.parent().map_or(App::Other, |up| self.app(up))
        };
        let place = Place { app, is_song };
        self.folders.insert(folder.to_owned(), place);
        place
    }
}

/// Finds a program as a whole word, as in `Musiton-fx` or `Ungine Projects`.
fn app_in_name(name: &str) -> Option<App> {
    name.split(|c: char| !c.is_alphanumeric()).find_map(|word| {
        App::ALL
            .iter()
            .copied()
            .filter(|app| *app != App::Other)
            .find(|app| app.label().eq_ignore_ascii_case(word))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn extensions_are_recognised_in_any_case() {
        assert_eq!(kind_of("Kick.WAV"), Some(Kind::Audio));
        assert_eq!(kind_of("a.b.ucue"), Some(Kind::SoundCue));
        assert_eq!(kind_of("Rain.ambiton"), Some(Kind::Preset));
        assert!(has_content(Kind::Preset));
        for name in ["notes.txt", "wav", ".wav", "kick.wav.part", ""] {
            assert_eq!(kind_of(name), None, "{name}");
        }
    }

    #[test]
    fn evidence_is_weighed_in_order() {
        use App::*;
        let cases = [
            // Only one program writes these, wherever they are.
            (Kind::Song, "", Ungine, (Musiton, Kind::Song)),
            (Kind::Material, "", Musiton, (Ungine, Kind::Material)),
            (Kind::Preset, "", Ungine, (Ambiton, Kind::Preset)),
            // The file's own word beats its place.
            (
                Kind::Data,
                "ambiton-preset",
                Musiton,
                (Ambiton, Kind::Preset),
            ),
            (
                Kind::Data,
                "soundify-preset",
                Other,
                (Soundify, Kind::Preset),
            ),
            // Generic types follow their place.
            (Kind::Data, "", Soundify, (Soundify, Kind::Preset)),
            (Kind::Data, "", Ungine, (Ungine, Kind::Data)),
            (Kind::Data, "tiled", Other, (Other, Kind::Data)),
            (Kind::Model, "", Other, (Other, Kind::Model)),
            (Kind::Midi, "", Musiton, (Musiton, Kind::Midi)),
        ];
        for (kind, format, place, expected) in cases {
            assert_eq!(classify(kind, format, place), expected, "{kind:?} {format}");
        }
    }

    #[test]
    fn json_details_are_read_and_bad_json_is_harmless() {
        let ambiton = r#"{"format": "ambiton-preset", "category": "impacts", "variant": "Metal"}"#;
        assert_eq!(
            parse_content(ambiton),
            Content {
                format: "ambiton-preset".into(),
                title: "Metal".into(),
                category: "impacts".into()
            }
        );
        assert_eq!(parse_content("\u{feff}{\"name\": \"Pad\"}").title, "Pad");
        let deep = "[".repeat(100_000);
        for text in ["", "[]", "{", "42", r#"{"name": 5}"#, &deep] {
            assert_eq!(parse_content(text), Content::default());
        }
        let long = format!(r#"{{"name": "{}"}}"#, "ü".repeat(5000));
        assert_eq!(parse_content(&long).title.chars().count(), MAX_TEXT);
    }

    #[test]
    fn huge_json_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.json");
        fs::write(&file, r#"{"name": "Pad"}"#).unwrap();
        assert_eq!(read_content(&file, 15).unwrap().title, "Pad");
        assert_eq!(
            read_content(&file, MAX_JSON + 1).unwrap(),
            Content::default()
        );
        assert!(read_content(&dir.path().join("none"), 1).is_err());
        fs::write(&file, [0xff, 0xd8]).unwrap();
        assert_eq!(read_content(&file, 2).unwrap(), Content::default());
    }

    #[test]
    fn places_point_to_programs() {
        let dir = tempfile::tempdir().unwrap();
        let make = |path: &str| {
            let path = dir.path().join(path);
            fs::create_dir_all(&path).unwrap();
            path
        };
        let textures = make("Game/Content/Textures");
        fs::write(dir.path().join("Game/Game.ungineproj"), "").unwrap();
        let song_audio = make("Energy/audio");
        fs::write(dir.path().join("Energy/Energy.musiton"), "").unwrap();
        // One song lying around does not make a whole folder Musiton's.
        let mixed = make("Mixed");
        fs::write(mixed.join("Energy.musiton"), "").unwrap();
        let mut locator = Locator::default();
        assert_eq!(locator.app(&textures), App::Ungine);
        assert_eq!(locator.app(&song_audio), App::Musiton);
        assert!(locator.is_song(&dir.path().join("Energy")));
        assert!(!locator.is_song(&song_audio));
        assert_eq!(locator.app(&mixed), App::Other);
        assert_eq!(locator.app(&make("Ambiton exports/loud")), App::Ambiton);
        assert_eq!(locator.app(&make("Musiton/Ungine Sounds")), App::Ungine);
        assert_eq!(locator.app(&make("Musitonality")), App::Other);
    }
}
