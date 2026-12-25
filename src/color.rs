//! `LS_COLORS`-style colouring.

use std::collections::HashMap;
use std::env;

use crate::cli::ColorWhen;
use crate::entry::{Entry, FileType};

/// Used with `-C` when neither TREE_COLORS nor LS_COLORS is set.
const DEFAULT_TYPES: &str = "no=00:fi=00:di=01;34:ln=01;36:pi=40;33:so=01;35:\
                             bd=40;33;01:cd=40;33;01:or=40;31;01:ex=01;32";
const DEFAULT_EXTENSIONS: &[(&str, &str)] = &[
    ("01;32", "bat BAT btm BTM cmd CMD com COM dll DLL exe EXE"),
    (
        "01;31",
        "arj bz2 deb gz lzh rpm tar taz tb2 tbz tbz2 tgz tz2 z Z zip ZIP zoo",
    ),
    (
        "01;35",
        "asf ASF avi AVI bmp BMP flac FLAC gif GIF jpg JPG jpeg JPEG m2a M2a m2v M2V mov MOV \
         mp3 MP3 mpeg MPEG mpg MPG ogg OGG ppm rm RM tga TGA tif TIF wav WAV wmv WMV xbm xpm",
    ),
];

#[derive(Debug, Default)]
pub struct Colors {
    enabled: bool,
    types: HashMap<String, String>,
    /// Suffixes, including the dot, with their colours. Later ones win.
    suffixes: Vec<(String, String)>,
}

impl Colors {
    pub fn from_env(when: ColorWhen, is_terminal: bool) -> Self {
        let var = |name: &str| env::var(name).ok().filter(|v| !v.is_empty());
        let spec = var("TREE_COLORS").or_else(|| var("LS_COLORS"));
        // Windows does without, as its consoles all understand the same codes.
        let has_terminal_type = cfg!(windows) || env::var_os("TERM").is_some();
        let enabled = match when {
            _ if !has_terminal_type => false,
            ColorWhen::Always => true,
            ColorWhen::Never => false,
            ColorWhen::Auto => {
                env::var_os("CLICOLOR_FORCE").is_some()
                    || is_terminal
                        && env::var_os("NO_COLOR").is_none()
                        && (spec.is_some() || env::var_os("CLICOLOR").is_some())
            }
        };
        if !enabled {
            return Colors::default();
        }
        spec.map_or_else(Colors::builtin, |spec| Colors::parse(&spec))
    }

    fn builtin() -> Self {
        let mut colors = Colors::parse(DEFAULT_TYPES);
        for (color, extensions) in DEFAULT_EXTENSIONS {
            for ext in extensions.split(' ') {
                colors
                    .suffixes
                    .push((format!(".{ext}"), (*color).to_owned()));
            }
        }
        colors
    }

    fn parse(spec: &str) -> Self {
        let mut colors = Colors {
            enabled: true,
            ..Colors::default()
        };
        for (key, color) in spec.split(':').filter_map(|item| item.split_once('=')) {
            if let Some(suffix) = key.strip_prefix('*') {
                colors.suffixes.push((suffix.to_owned(), color.to_owned()));
            } else {
                colors.types.insert(key.to_owned(), color.to_owned());
            }
        }
        colors
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    fn kind(&self, key: &str) -> Option<&str> {
        self.types.get(key).map(String::as_str)
    }

    /// The colour of an entry's own name.
    pub fn entry(&self, entry: &Entry) -> Option<&str> {
        if let Some(link) = &entry.link {
            return match (&link.meta, self.kind("ln")) {
                (None, link_color) => self.kind("or").or(link_color),
                (Some(meta), Some("target")) => {
                    self.file(meta.file_type(), meta.mode, entry.name.as_encoded_bytes())
                }
                (Some(_), link_color) => link_color,
            };
        }
        self.file(
            entry.file_type,
            entry.meta.mode,
            entry.name.as_encoded_bytes(),
        )
    }

    /// The colour of what a link points at.
    pub fn target(&self, entry: &Entry) -> Option<&str> {
        let link = entry.link.as_ref()?;
        match &link.meta {
            Some(meta) => self.file(meta.file_type(), meta.mode, link.target.as_encoded_bytes()),
            None => self.kind("mi").or_else(|| self.kind("fi")),
        }
    }

    fn file(&self, file_type: FileType, mode: u32, name: &[u8]) -> Option<&str> {
        let special = |set: bool, key| if set { self.kind(key) } else { None };
        let color = match file_type {
            FileType::Dir => {
                let sticky = mode & 0o1000 != 0;
                let writable = mode & 0o002 != 0;
                special(sticky && writable, "tw")
                    .or_else(|| special(writable, "ow"))
                    .or_else(|| special(sticky, "st"))
                    .or_else(|| self.kind("di"))
            }
            // A root, whose target is not looked up.
            FileType::Link => match self.kind("ln") {
                Some("target") => Some("01;36"),
                color => color,
            },
            FileType::Fifo => self.kind("pi"),
            FileType::Socket => self.kind("so"),
            FileType::Char => self.kind("cd"),
            FileType::Block => self.kind("bd"),
            FileType::File | FileType::Unknown => special(mode & 0o4000 != 0, "su")
                .or_else(|| special(mode & 0o2000 != 0, "sg"))
                .or_else(|| special(mode & 0o111 != 0, "ex"))
                .or_else(|| {
                    self.suffixes
                        .iter()
                        .rev()
                        .find(|(suffix, _)| name.ends_with(suffix.as_bytes()))
                        .map(|(_, color)| color.as_str())
                })
                .or_else(|| self.kind("fi")),
        };
        color.or_else(|| self.kind("no"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entry::Meta;

    fn file(mode: u32, name: &str) -> Entry {
        Entry {
            name: name.into(),
            file_type: Meta {
                mode,
                ..Meta::default()
            }
            .file_type(),
            meta: Meta {
                mode,
                ..Meta::default()
            },
            ..Entry::default()
        }
    }

    #[test]
    fn precedence() {
        let colors = Colors::parse("di=1:ex=2:*.tar=3:*.b.tar=4:su=");
        assert_eq!(colors.entry(&file(0o040755, "d.tar")), Some("1"));
        assert_eq!(colors.entry(&file(0o100755, "a.tar")), Some("2"));
        assert_eq!(colors.entry(&file(0o100644, "a.tar")), Some("3"));
        assert_eq!(colors.entry(&file(0o100644, "a.b.tar")), Some("4"));
        assert_eq!(colors.entry(&file(0o100644, "a.txt")), None);
    }
}
