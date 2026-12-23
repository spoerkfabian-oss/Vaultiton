use rusqlite::types::{FromSql, FromSqlResult, ToSql, ToSqlOutput, ValueRef};
use std::path::PathBuf;

macro_rules! id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(pub(crate) i64);

        impl ToSql for $name {
            fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
                self.0.to_sql()
            }
        }

        impl FromSql for $name {
            fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
                i64::column_result(value).map(Self)
            }
        }
    };
}

id! {
    /// A watched folder. Never reused, even after the folder was removed.
    FolderId
}
id! {
    /// A file in the index. Never reused.
    AssetId
}

/// Declares an enum whose values are stored as text keys. Keys are only added,
/// never renamed, because they are in people's databases.
macro_rules! keyed {
    ($(#[$doc:meta])* $name:ident, unknown = $unknown:ident,
     $($(#[$vdoc:meta])* $variant:ident = $key:literal, $label:literal;)+) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name { $($(#[$vdoc])* $variant,)+ }

        impl $name {
            /// All values, in the order in which they are shown.
            pub const ALL: &'static [Self] = &[$(Self::$variant,)+];

            pub(crate) fn key(self) -> &'static str {
                match self { $(Self::$variant => $key,)+ }
            }

            /// The name shown to the user.
            pub fn label(self) -> &'static str {
                match self { $(Self::$variant => $label,)+ }
            }
        }

        impl ToSql for $name {
            fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
                Ok(self.key().into())
            }
        }

        impl FromSql for $name {
            fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
                let key = value.as_str()?;
                let known = Self::ALL.iter().copied().find(|v| v.key() == key);
                Ok(known.unwrap_or(Self::$unknown))
            }
        }
    };
}

keyed! {
    /// The program of the suite a file belongs to.
    App, unknown = Other,
    /// Procedural sound effects.
    Ambiton = "ambiton", "Ambiton";
    /// Wavetable synthesizer.
    Soundify = "soundify", "Soundify";
    /// Songs and samples.
    Musiton = "musiton", "Musiton";
    /// Game engine.
    Ungine = "ungine", "Ungine";
    /// Nothing points to a program of the suite.
    Other = "other", "Other";
}

keyed! {
    /// What a file is.
    Kind, unknown = Data,
    /// Recorded or rendered sound.
    Audio = "audio", "Audio";
    /// MIDI clip.
    Midi = "midi", "MIDI";
    /// Musiton song.
    Song = "song", "Song";
    /// Sound preset.
    Preset = "preset", "Preset";
    /// Ungine material.
    Material = "material", "Material";
    /// Ungine material instance.
    MaterialInstance = "material-instance", "Material instance";
    /// Ungine prefab.
    Prefab = "prefab", "Prefab";
    /// Ungine sound cue.
    SoundCue = "sound-cue", "Sound cue";
    /// 3D model.
    Model = "model", "Model";
    /// Image or texture.
    Image = "image", "Image";
    /// JSON that is none of the above.
    Data = "data", "JSON data";
}

/// A watched folder and what the index knows about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    /// Its id.
    pub id: FolderId,
    /// Where it is.
    pub root: PathBuf,
    /// Files that are there now.
    pub files: u64,
    /// Files with a tag, a note or a favourite mark, including missing ones.
    pub annotated: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// These keys are in people's databases. Only ever append here.
    #[test]
    fn stored_keys_never_change() {
        let apps: Vec<_> = App::ALL.iter().map(|a| a.key()).collect();
        assert_eq!(apps, ["ambiton", "soundify", "musiton", "ungine", "other"]);
        let mut kinds: Vec<_> = Kind::ALL.iter().map(|k| k.key()).collect();
        kinds.sort_unstable();
        assert_eq!(
            kinds,
            [
                "audio",
                "data",
                "image",
                "material",
                "material-instance",
                "midi",
                "model",
                "prefab",
                "preset",
                "song",
                "sound-cue"
            ]
        );
    }
}
