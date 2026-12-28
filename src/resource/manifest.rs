use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
#[cfg(unix)]
use std::time::Duration;
use std::time::SystemTime;

use crate::{
    lang::TRANSLATOR,
    prelude::{Error, Security, StrictPath, app_dir, get_reqwest_blocking_client},
    resource::{
        ResourceFile, SaveableResourceFile,
        cache::{self, Cache},
        config::{Config, CustomGame, Integration, ManifestConfig},
    },
    scan::layout::escape_folder_name,
};

pub mod placeholder {
    pub const ROOT: &str = "<root>";
    pub const GAME: &str = "<game>";
    pub const BASE: &str = "<base>";
    pub const HOME: &str = "<home>";
    pub const STORE_GAME_ID: &str = "<storeGameId>";
    pub const STORE_USER_ID: &str = "<storeUserId>";
    pub const OS_USER_NAME: &str = "<osUserName>";
    pub const WIN_APP_DATA: &str = "<winAppData>";
    pub const WIN_LOCAL_APP_DATA: &str = "<winLocalAppData>";
    pub const WIN_LOCAL_APP_DATA_LOW: &str = "<winLocalAppDataLow>";
    pub const WIN_DOCUMENTS: &str = "<winDocuments>";
    pub const WIN_PUBLIC: &str = "<winPublic>";
    pub const WIN_PROGRAM_DATA: &str = "<winProgramData>";
    pub const WIN_DIR: &str = "<winDir>";
    pub const XDG_DATA: &str = "<xdgData>";
    pub const XDG_CONFIG: &str = "<xdgConfig>";

    pub const ALL: &[&str] = &[
        ROOT,
        GAME,
        BASE,
        HOME,
        STORE_GAME_ID,
        STORE_USER_ID,
        OS_USER_NAME,
        WIN_APP_DATA,
        WIN_LOCAL_APP_DATA,
        WIN_LOCAL_APP_DATA_LOW,
        WIN_DOCUMENTS,
        WIN_PUBLIC,
        WIN_PROGRAM_DATA,
        WIN_DIR,
        XDG_DATA,
        XDG_CONFIG,
    ];
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
    bitcode::Encode,
    bitcode::Decode,
)]
#[serde(rename_all = "camelCase")]
pub enum Os {
    Windows,
    Linux,
    Mac,
    #[default]
    #[serde(other)]
    Other,
}

impl Os {
    const WINDOWS: bool = cfg!(target_os = "windows");
    const MAC: bool = cfg!(target_os = "macos");
    const LINUX: bool = cfg!(target_os = "linux");
    pub const HOST: Os = if Self::WINDOWS {
        Self::Windows
    } else if Self::MAC {
        Self::Mac
    } else if Self::LINUX {
        Self::Linux
    } else {
        Self::Other
    };

    pub fn is_case_sensitive(&self) -> bool {
        match self {
            Self::Windows | Self::Mac => false,
            Self::Linux | Self::Other => true,
        }
    }
}

impl From<&str> for Os {
    fn from(value: &str) -> Self {
        match value.to_lowercase().as_str() {
            "windows" => Self::Windows,
            "linux" => Self::Linux,
            "mac" | "macos" => Self::Mac,
            _ => Self::Other,
        }
    }
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    Eq,
    PartialEq,
    Ord,
    PartialOrd,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
    bitcode::Encode,
    bitcode::Decode,
    strum::VariantArray,
)]
#[serde(rename_all = "camelCase")]
pub enum Store {
    Ea,
    Epic,
    Faugus,
    Gog,
    GogGalaxy,
    Heroic,
    Legendary,
    Lutris,
    Microsoft,
    Origin,
    Prime,
    Steam,
    Uplay,
    OtherHome,
    OtherWine,
    OtherWindows,
    OtherLinux,
    OtherMac,
    #[default]
    #[serde(other)]
    Other,
}

impl Store {
    pub const ALL: &'static [Self] = <Self as strum::VariantArray>::VARIANTS;
}

impl ToString for Store {
    fn to_string(&self) -> String {
        TRANSLATOR.store(self)
    }
}

#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
    bitcode::Encode,
    bitcode::Decode,
)]
#[serde(rename_all = "camelCase")]
pub enum Tag {
    Save,
    Config,
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Secondary {
    pub id: String,
    pub path: StrictPath,
    pub integration: Integration,
    pub data: Manifest,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum Source {
    #[default]
    Primary,
    Custom,
    Secondary(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Manifest(pub BTreeMap<String, Game>);

#[derive(
    Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize, bitcode::Encode, bitcode::Decode,
)]
#[serde(default, rename_all = "camelCase")]
pub struct Game {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub files: BTreeMap<String, GameFileEntry>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub install_dir: BTreeMap<String, GameInstallDirEntry>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub launch: BTreeMap<String, Vec<GameLaunchEntry>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub registry: BTreeMap<String, GameRegistryEntry>,
    #[serde(skip_serializing_if = "SteamMetadata::is_empty")]
    pub steam: SteamMetadata,
    #[serde(skip_serializing_if = "GogMetadata::is_empty")]
    pub gog: GogMetadata,
    #[serde(skip_serializing_if = "IdMetadata::is_empty")]
    pub id: IdMetadata,
    #[serde(skip_serializing_if = "CloudMetadata::is_empty")]
    pub cloud: CloudMetadata,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<Note>,
    #[serde(skip)]
    #[bitcode(skip)]
    pub sources: BTreeSet<Source>,
    #[serde(skip)]
    #[bitcode(skip)]
    pub wine_prefix: Vec<String>,
}

impl Game {
    /// This is intended for secondary manifests.
    fn normalize_relative_paths(&mut self) {
        fn normalize_key(k: &str) -> String {
            use placeholder::BASE;
            if let Some(k) = k.strip_prefix("./") {
                format!("{BASE}/{k}")
            } else if let Some(k) = k.strip_prefix(".\\") {
                format!("{BASE}/{k}")
            } else if let Some(k) = k.strip_prefix("../") {
                format!("{BASE}/../{k}")
            } else if let Some(k) = k.strip_prefix("..\\") {
                format!("{BASE}/../{k}")
            } else {
                k.to_string()
            }
        }

        self.files = self.files.iter().map(|(k, v)| (normalize_key(k), v.clone())).collect();
        self.launch = self.launch.iter().map(|(k, v)| (normalize_key(k), v.clone())).collect();
    }

    pub fn all_ids(&self) -> IdSet {
        IdSet {
            steam: self.steam.id,
            gog: self.gog.id,
            flatpak: self.id.flatpak.as_ref(),
            gog_extra: &self.id.gog_extra,
            lutris: self.id.lutris.as_ref(),
            steam_extra: &self.id.steam_extra,
        }
    }

    pub fn is_from_manifest(&self) -> bool {
        self.sources.iter().any(|source| match source {
            Source::Primary => true,
            Source::Custom => false,
            Source::Secondary(_) => true,
        })
    }
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize, bitcode::Encode, bitcode::Decode,
)]
#[serde(default, rename_all = "camelCase")]
pub struct GameFileEntry {
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub tags: BTreeSet<Tag>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub when: BTreeSet<GameFileConstraint>,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize, bitcode::Encode, bitcode::Decode,
)]
pub struct GameInstallDirEntry {}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize, bitcode::Encode, bitcode::Decode,
)]
#[serde(default, rename_all = "camelCase")]
pub struct GameLaunchEntry {
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub when: BTreeSet<GameLaunchConstraint>,
}

#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    bitcode::Encode,
    bitcode::Decode,
)]
#[serde(default, rename_all = "camelCase")]
pub struct GameLaunchConstraint {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub os: Option<Os>,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize, bitcode::Encode, bitcode::Decode,
)]
#[serde(default, rename_all = "camelCase")]
pub struct GameRegistryEntry {
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub tags: BTreeSet<Tag>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub when: BTreeSet<GameRegistryConstraint>,
}

#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    bitcode::Encode,
    bitcode::Decode,
)]
#[serde(default, rename_all = "camelCase")]
pub struct GameFileConstraint {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub os: Option<Os>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub store: Option<Store>,
}

#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    bitcode::Encode,
    bitcode::Decode,
)]
#[serde(default, rename_all = "camelCase")]
pub struct GameRegistryConstraint {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub store: Option<Store>,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize, bitcode::Encode, bitcode::Decode,
)]
#[serde(default, rename_all = "camelCase")]
pub struct SteamMetadata {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<u32>,
}

impl SteamMetadata {
    pub fn is_empty(&self) -> bool {
        self.id.is_none()
    }
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize, bitcode::Encode, bitcode::Decode,
)]
#[serde(default, rename_all = "camelCase")]
pub struct GogMetadata {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<u64>,
}

impl GogMetadata {
    pub fn is_empty(&self) -> bool {
        self.id.is_none()
    }
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize, bitcode::Encode, bitcode::Decode,
)]
#[serde(default, rename_all = "camelCase")]
pub struct IdMetadata {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flatpak: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub gog_extra: BTreeSet<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lutris: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub steam_extra: BTreeSet<u32>,
}

impl IdMetadata {
    pub fn is_empty(&self) -> bool {
        let Self {
            flatpak,
            gog_extra,
            lutris,
            steam_extra,
        } = self;

        flatpak.is_none() && gog_extra.is_empty() && lutris.is_none() && steam_extra.is_empty()
    }
}

pub struct IdSet<'a> {
    pub steam: Option<u32>,
    #[allow(unused)]
    pub gog: Option<u64>,
    pub flatpak: Option<&'a String>,
    #[allow(unused)]
    pub gog_extra: &'a BTreeSet<u64>,
    #[allow(unused)]
    pub lutris: Option<&'a String>,
    pub steam_extra: &'a BTreeSet<u32>,
}

impl<'a> IdSet<'a> {
    pub fn steam(&'a self, shortcut: Option<u32>) -> impl Iterator<Item = u32> + 'a {
        std::iter::once(self.steam)
            .chain(self.steam_extra.iter().map(|x| Some(*x)))
            .chain(std::iter::once(shortcut))
            .flatten()
    }

    pub fn gog(&'a self) -> impl Iterator<Item = u64> + 'a {
        std::iter::once(self.gog)
            .chain(self.gog_extra.iter().map(|x| Some(*x)))
            .flatten()
    }
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize, bitcode::Encode, bitcode::Decode,
)]
#[serde(default, rename_all = "camelCase")]
pub struct CloudMetadata {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub epic: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub gog: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub origin: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub steam: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub uplay: bool,
}

impl CloudMetadata {
    pub fn is_empty(&self) -> bool {
        let Self {
            epic,
            gog,
            origin,
            steam,
            uplay,
        } = self;

        !epic && !gog && !origin && !steam && !uplay
    }
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize, bitcode::Encode, bitcode::Decode,
)]
#[serde(default, rename_all = "camelCase")]
pub struct Note {
    pub message: String,
    #[serde(skip)]
    #[bitcode(skip)]
    pub source: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ManifestUpdate {
    pub url: String,
    pub etag: Option<String>,
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub modified: bool,
}

impl ResourceFile for Manifest {
    const FILE_NAME: &'static str = "manifest.yaml";
}

#[cfg(unix)]
const STAMP_SETTLE: Duration = Duration::from_secs(2);
const CACHE_PREFIX: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    ":",
    env!("LUDUSAVI_MANIFEST_SCHEMA_HASH"),
    ":"
);
const CACHE_CHUNK_SIZE: usize = 256;

#[derive(bitcode::Encode, bitcode::Decode)]
struct CacheIndex<'a> {
    titles: &'a str,
    title_ends: Vec<u32>,
    aliases: Vec<(u32, &'a str)>,
    chunk_ends: Vec<u32>,
}

#[derive(Clone, Debug)]
pub struct ManifestSnapshot {
    cache: Arc<std::fs::File>,
    secondaries: Arc<Vec<Secondary>>,
}

impl ManifestSnapshot {
    pub fn load_full(&self, config: &Config) -> Option<Manifest> {
        let mut file = &*self.cache;
        std::io::Seek::seek(&mut file, std::io::SeekFrom::Start(0)).ok()?;
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut file, &mut bytes).ok()?;
        let (_, _, body) = Manifest::split_cache(&bytes)?;
        let mut manifest = Manifest::decode_cache(body)?;
        for game in manifest.0.values_mut() {
            game.sources.insert(Source::Primary);
        }
        for secondary in self.secondaries.iter() {
            manifest.incorporate_secondary_manifest(secondary.clone());
        }
        manifest.add_custom_games(config);
        Some(manifest)
    }
}

impl Manifest {
    /// Binary copy of the parsed primary manifest, because parsing the YAML is slow: `version:schema:sha1:stamp`,
    /// a newline, a little-endian u32 index length, a bitcode index (concatenated titles, their end offsets,
    /// sparse aliases, and chunk end offsets), then bitcode-encoded 256-game chunks. The stamp is the YAML
    /// file's metadata, so a settled, unchanged file skips reading and hashing it.
    fn cache_path() -> StrictPath {
        app_dir().joined("cache/manifest.bin")
    }

    fn content_sha1(content: &[u8]) -> String {
        use sha1::Digest;
        format!("{:x}", sha1::Sha1::digest(content))
    }

    fn cache_header(sha: &str, stamp: &str) -> String {
        format!("{CACHE_PREFIX}{sha}:{stamp}")
    }

    fn parse_cache_header(header: &str) -> Option<(&str, &str)> {
        let rest = header.strip_prefix(CACHE_PREFIX)?;
        rest.split_once(':')
    }

    /// Returns the sha1, stamp, and body bytes, or `None` if the cache is not for this version and schema.
    fn split_cache(bytes: &[u8]) -> Option<(&str, &str, &[u8])> {
        let newline = bytes.iter().position(|&b| b == b'\n')?;
        let header = std::str::from_utf8(&bytes[..newline]).ok()?;
        let (sha, stamp) = Self::parse_cache_header(header)?;
        Some((sha, stamp, &bytes[newline + 1..]))
    }

    fn read_cache_header(file: &mut std::fs::File) -> Option<String> {
        let mut header = Vec::new();
        let mut buf = [0u8; 256];
        loop {
            let n = std::io::Read::read(file, &mut buf).ok()?;
            if n == 0 {
                return None;
            }
            if let Some(newline) = buf[..n].iter().position(|&b| b == b'\n') {
                header.extend_from_slice(&buf[..newline]);
                let header_len = header.len() as u64 + 1;
                std::io::Seek::seek(file, std::io::SeekFrom::Start(header_len)).ok()?;
                return String::from_utf8(header).ok();
            }
            header.extend_from_slice(&buf[..n]);
            if header.len() > 1024 {
                return None;
            }
        }
    }

    /// Body layout: a little-endian u32 index length, the bitcode index, then 256-game chunks of bitcode-encoded
    /// `Game` values without their titles (aliases are kept sparsely in the index).
    fn encode_cache(manifest: &Manifest) -> Vec<u8> {
        let mut titles = String::new();
        let mut title_ends = Vec::with_capacity(manifest.0.len());
        let mut aliases = Vec::new();
        for (pos, (title, game)) in manifest.0.iter().enumerate() {
            titles.push_str(title);
            title_ends.push(titles.len() as u32);
            if let Some(alias) = game.alias.as_deref() {
                aliases.push((pos as u32, alias));
            }
        }

        let mut chunks = Vec::new();
        let mut chunk_ends = Vec::new();
        let mut chunk = Vec::with_capacity(CACHE_CHUNK_SIZE);
        for game in manifest.0.values() {
            let mut game = game.clone();
            game.alias = None;
            chunk.push(game);
            if chunk.len() == CACHE_CHUNK_SIZE {
                chunks.extend_from_slice(&bitcode::encode(&chunk));
                chunk_ends.push(chunks.len() as u32);
                chunk.clear();
            }
        }
        if !chunk.is_empty() {
            chunks.extend_from_slice(&bitcode::encode(&chunk));
            chunk_ends.push(chunks.len() as u32);
        }

        let index = CacheIndex {
            titles: &titles,
            title_ends,
            aliases,
            chunk_ends,
        };
        let index = bitcode::encode(&index);
        let mut out = Vec::with_capacity(4 + index.len() + chunks.len());
        out.extend_from_slice(&(index.len() as u32).to_le_bytes());
        out.extend_from_slice(&index);
        out.extend_from_slice(&chunks);
        out
    }

    fn validate_index(index: &CacheIndex<'_>, chunks_len: u64) -> Option<()> {
        let title_count = index.title_ends.len();
        let mut prev_end = 0usize;
        let mut prev_title: Option<&str> = None;
        for (i, &end) in index.title_ends.iter().enumerate() {
            let end = usize::try_from(end).ok()?;
            let blank_first = i == 0 && end == 0;
            if (!blank_first && end <= prev_end) || end > index.titles.len() || !index.titles.is_char_boundary(end) {
                return None;
            }
            let title = index.titles.get(prev_end..end)?;
            if prev_title.is_some_and(|prev| title <= prev) {
                return None;
            }
            prev_title = Some(title);
            prev_end = end;
        }
        if prev_end != index.titles.len() {
            return None;
        }

        let mut prev_pos: Option<usize> = None;
        for &(pos, _) in &index.aliases {
            let pos = usize::try_from(pos).ok()?;
            if pos >= title_count || prev_pos.is_some_and(|prev| pos <= prev) {
                return None;
            }
            prev_pos = Some(pos);
        }

        if index.chunk_ends.len() != title_count.div_ceil(CACHE_CHUNK_SIZE) {
            return None;
        }
        let mut prev_end = 0u64;
        for &end in &index.chunk_ends {
            let end = u64::from(end);
            if end <= prev_end {
                return None;
            }
            prev_end = end;
        }
        if prev_end != chunks_len {
            return None;
        }
        Some(())
    }

    fn cached_title<'a>(index: &CacheIndex<'a>, pos: usize) -> Option<&'a str> {
        let end = usize::try_from(*index.title_ends.get(pos)?).ok()?;
        let start = if pos == 0 {
            0
        } else {
            usize::try_from(*index.title_ends.get(pos - 1)?).ok()?
        };
        let titles: &'a str = index.titles;
        titles.get(start..end)
    }

    fn lookup_cached_title(index: &CacheIndex<'_>, name: &str) -> Option<usize> {
        let (mut lo, mut hi) = (0, index.title_ends.len());
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            match Self::cached_title(index, mid)?.cmp(name) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => return Some(mid),
            }
        }
        None
    }

    fn cached_alias<'a>(index: &CacheIndex<'a>, pos: u32) -> Option<&'a str> {
        let i = index.aliases.binary_search_by_key(&pos, |(p, _)| *p).ok()?;
        index.aliases.get(i).map(|(_, alias)| *alias)
    }

    fn decode_cache(bytes: &[u8]) -> Option<Manifest> {
        let index_len = usize::try_from(u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?)).ok()?;
        let index_end = 4usize.checked_add(index_len)?;
        let index_bytes = bytes.get(4..index_end)?;
        let chunks_bytes = bytes.get(index_end..)?;
        let index: CacheIndex<'_> = bitcode::decode(index_bytes).ok()?;
        Self::validate_index(&index, u64::try_from(chunks_bytes.len()).ok()?)?;

        let title_count = index.title_ends.len();
        let mut games = Vec::with_capacity(title_count);
        let mut chunk_start = 0usize;
        let mut pos = 0usize;
        let mut alias_pos = 0usize;
        for &chunk_end in &index.chunk_ends {
            let chunk_end = usize::try_from(chunk_end).ok()?;
            let chunk_bytes = chunks_bytes.get(chunk_start..chunk_end)?;
            let chunk: Vec<Game> = bitcode::decode(chunk_bytes).ok()?;
            let expected = title_count.checked_sub(pos)?.min(CACHE_CHUNK_SIZE);
            if chunk.len() != expected {
                return None;
            }
            for mut game in chunk {
                let title = Self::cached_title(&index, pos)?.to_string();
                game.alias = if alias_pos < index.aliases.len() && index.aliases[alias_pos].0 as usize == pos {
                    let alias = index.aliases[alias_pos].1.to_string();
                    alias_pos += 1;
                    Some(alias)
                } else {
                    None
                };
                games.push((title, game));
                pos += 1;
            }
            chunk_start = chunk_end;
        }
        if pos != title_count || alias_pos != index.aliases.len() {
            return None;
        }
        Some(Manifest(games.into_iter().collect()))
    }

    #[cfg(unix)]
    fn stamp(metadata: &std::fs::Metadata) -> String {
        use std::os::unix::fs::MetadataExt;
        format!(
            "{}-{}-{}-{}.{}-{}.{}",
            metadata.dev(),
            metadata.ino(),
            metadata.len(),
            metadata.mtime(),
            metadata.mtime_nsec(),
            metadata.ctime(),
            metadata.ctime_nsec(),
        )
    }

    #[cfg(not(unix))]
    fn stamp(_metadata: &std::fs::Metadata) -> String {
        String::new()
    }

    /// Linux timestamps tick coarsely, so only trust a stamp that has been still for a while.
    #[cfg(unix)]
    fn is_settled(metadata: &std::fs::Metadata, now: SystemTime) -> bool {
        use std::os::unix::fs::MetadataExt;
        let Ok(now) = now.duration_since(std::time::UNIX_EPOCH) else {
            return false;
        };
        let settled = |secs: i64, nsec: i64| {
            let (Ok(secs), Ok(nsec)) = (u64::try_from(secs), u32::try_from(nsec)) else {
                return false;
            };
            Duration::from_secs(secs)
                .checked_add(Duration::from_nanos(u64::from(nsec)))
                .and_then(|time| now.checked_sub(time))
                .is_some_and(|age| age >= STAMP_SETTLE)
        };
        settled(metadata.mtime(), metadata.mtime_nsec()) && settled(metadata.ctime(), metadata.ctime_nsec())
    }

    #[cfg(not(unix))]
    fn is_settled(_metadata: &std::fs::Metadata, _now: SystemTime) -> bool {
        false
    }

    fn save_cache_for_content(cache_path: &StrictPath, content: &str, manifest: Manifest) -> Manifest {
        let sha = Self::content_sha1(content.as_bytes());
        let body = Self::encode_cache(&manifest);
        Self::save_cache_logged(cache_path, &Self::cache_header(&sha, ""), &body);
        manifest
    }

    fn save_cache_logged(cache_path: &StrictPath, header: &str, body: &[u8]) {
        if let Err(e) = Self::save_cache(cache_path, header, body) {
            log::warn!("Unable to write manifest cache: {cache_path:?} - {e}");
        }
    }

    fn load_cached(path: &StrictPath, cache_path: &StrictPath) -> Result<Self, crate::prelude::AnyError> {
        Self::load_cached_at(path, cache_path, SystemTime::now())
    }

    fn load_cached_at(
        path: &StrictPath,
        cache_path: &StrictPath,
        now: SystemTime,
    ) -> Result<Self, crate::prelude::AnyError> {
        let pre = match path.metadata() {
            Ok(metadata) => metadata,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default().initialize()),
            Err(e) => return Err(e.into()),
        };
        let cached = cache_path.as_std_path_buf().and_then(std::fs::read).ok();
        let header = cached.as_deref().and_then(Self::split_cache);
        let pre_stamp = Self::stamp(&pre);
        if let Some((_, cached_stamp, body)) = header
            && !cached_stamp.is_empty()
            && cached_stamp == pre_stamp
            && let Some(manifest) = Self::decode_cache(body)
        {
            return Ok(manifest);
        }

        let raw = std::fs::read(path.as_std_path_buf()?)?;
        let post = path.metadata()?;
        let sha = Self::content_sha1(&raw);
        let stamp = if pre_stamp.is_empty()
            || pre_stamp != Self::stamp(&post)
            || !Self::is_settled(&pre, now)
            || !Self::is_settled(&post, now)
        {
            String::new()
        } else {
            pre_stamp
        };
        if let Some((cached_sha, cached_stamp, body)) = header
            && cached_sha == sha.as_str()
            && let Some(manifest) = Self::decode_cache(body)
        {
            if !stamp.is_empty() && stamp != cached_stamp {
                Self::save_cache_logged(cache_path, &Self::cache_header(&sha, &stamp), body);
            }
            return Ok(manifest);
        }

        let content = String::from_utf8(raw)?;
        let manifest = Self::load_from_string(&content)?;
        Self::save_cache_logged(
            cache_path,
            &Self::cache_header(&sha, &stamp),
            &Self::encode_cache(&manifest),
        );
        Ok(manifest)
    }

    /// Readers must never see a partial or mixed file, so publish a complete temporary file by rename.
    fn save_cache(cache_path: &StrictPath, header: &str, body: &[u8]) -> std::io::Result<()> {
        use std::io::Write;
        let staged = cache_path.stage()?;
        {
            let mut file = std::fs::File::create(staged.path().as_std_path_buf()?)?;
            file.write_all(header.as_bytes())?;
            file.write_all(b"\n")?;
            file.write_all(body)?;
        }
        staged.commit()?;
        Ok(())
    }

    fn file_name_for(url: &str, primary: bool) -> String {
        if primary {
            Self::FILE_NAME.to_string()
        } else {
            let encoded = escape_folder_name(url.trim_end_matches(".yaml"));
            format!("manifest-{encoded}.yaml")
        }
    }

    pub fn path_for(url: &str, primary: bool) -> StrictPath {
        if primary {
            Self::path()
        } else {
            app_dir().joined(Self::file_name_for(url, primary))
        }
    }

    pub fn load() -> Result<Self, Error> {
        Self::load_cached(&Self::path(), &Self::cache_path())
            .map(|mut manifest: Self| {
                for game in manifest.0.values_mut() {
                    game.sources.insert(Source::Primary);
                }
                manifest
            })
            .map_err(|e| Error::ManifestInvalid {
                why: format!("{e}"),
                identifier: None,
            })
    }

    pub fn load_partial(config: &Config, names: &[String]) -> Option<(Self, ManifestSnapshot)> {
        Self::load_partial_at(&Self::path(), &Self::cache_path(), config, names)
    }

    fn load_partial_at(
        path: &StrictPath,
        cache_path: &StrictPath,
        config: &Config,
        names: &[String],
    ) -> Option<(Self, ManifestSnapshot)> {
        if names.is_empty() || !config.manifest.enable {
            return None;
        }
        let metadata = path.metadata().ok()?;
        let stamp = Self::stamp(&metadata);
        if stamp.is_empty() {
            return None;
        }

        let mut file = std::fs::File::open(cache_path.as_std_path_buf().ok()?).ok()?;
        let file_len = file.metadata().ok()?.len();
        let header = Self::read_cache_header(&mut file)?;
        let (sha, cached_stamp) = Self::parse_cache_header(&header)?;
        if sha.is_empty() || cached_stamp.is_empty() || cached_stamp != stamp {
            return None;
        }

        let header_len = header.len() as u64 + 1;
        let index_len_at = header_len.checked_add(4)?;
        if index_len_at > file_len {
            return None;
        }
        let mut len_bytes = [0u8; 4];
        std::io::Read::read_exact(&mut file, &mut len_bytes).ok()?;
        let index_len = u64::from(u32::from_le_bytes(len_bytes));
        let chunks_start = index_len_at.checked_add(index_len)?;
        if chunks_start > file_len {
            return None;
        }
        let mut index_bytes = vec![0u8; usize::try_from(index_len).ok()?];
        std::io::Read::read_exact(&mut file, &mut index_bytes).ok()?;
        let index: CacheIndex<'_> = bitcode::decode(&index_bytes).ok()?;
        Self::validate_index(&index, file_len - chunks_start)?;

        let secondaries = Self::collect_secondary_manifests(config);
        let mut needed: BTreeSet<String> = names.iter().cloned().collect();
        let mut edges: HashMap<String, Vec<String>> = HashMap::new();
        fn add_edge(edges: &mut HashMap<String, Vec<String>>, from: &str, to: &str) {
            edges.entry(from.to_string()).or_default().push(to.to_string());
            edges.entry(to.to_string()).or_default().push(from.to_string());
        }
        for &(pos, target) in &index.aliases {
            let pos = usize::try_from(pos).ok()?;
            let title = Self::cached_title(&index, pos)?;
            add_edge(&mut edges, title, target);
        }
        for custom in &config.custom_games {
            if custom.ignore || custom.name.is_empty() || custom.name.trim() != custom.name {
                continue;
            }
            needed.insert(custom.name.clone());
            if let Some(alias) = custom.alias.as_deref() {
                add_edge(&mut edges, &custom.name, alias);
            }
        }
        for secondary in &secondaries {
            for (name, game) in &secondary.data.0 {
                if name.is_empty() || name.trim() != name {
                    continue;
                }
                needed.insert(name.clone());
                if let Some(alias) = game.alias.as_deref() {
                    add_edge(&mut edges, name, alias);
                }
            }
        }

        let mut queue: Vec<String> = needed.iter().cloned().collect();
        while let Some(name) = queue.pop() {
            if let Some(neighbors) = edges.get(&name) {
                for neighbor in neighbors {
                    if needed.insert(neighbor.clone()) {
                        queue.push(neighbor.clone());
                    }
                }
            }
        }

        let mut positions = BTreeSet::new();
        for name in &needed {
            if let Some(pos) = Self::lookup_cached_title(&index, name) {
                positions.insert(pos);
            }
        }
        let mut chunks_needed = BTreeSet::new();
        for &pos in &positions {
            chunks_needed.insert(pos / CACHE_CHUNK_SIZE);
        }

        let title_count = index.title_ends.len();
        let mut manifest = BTreeMap::new();
        for chunk_index in chunks_needed {
            let chunk_start = if chunk_index == 0 {
                0u64
            } else {
                u64::from(*index.chunk_ends.get(chunk_index - 1)?)
            };
            let chunk_end = u64::from(*index.chunk_ends.get(chunk_index)?);
            std::io::Seek::seek(
                &mut file,
                std::io::SeekFrom::Start(chunks_start.checked_add(chunk_start)?),
            )
            .ok()?;
            let len = usize::try_from(chunk_end - chunk_start).ok()?;
            let mut buf = vec![0u8; len];
            std::io::Read::read_exact(&mut file, &mut buf).ok()?;
            let chunk: Vec<Game> = bitcode::decode(&buf).ok()?;
            let chunk_first = chunk_index.checked_mul(CACHE_CHUNK_SIZE)?;
            let expected = title_count.checked_sub(chunk_first)?.min(CACHE_CHUNK_SIZE);
            if chunk.len() != expected {
                return None;
            }
            for (i, mut game) in chunk.into_iter().enumerate() {
                let pos = chunk_first + i;
                if positions.contains(&pos) {
                    let title = Self::cached_title(&index, pos)?.to_string();
                    game.alias = Self::cached_alias(&index, u32::try_from(pos).ok()?).map(str::to_string);
                    game.sources.insert(Source::Primary);
                    manifest.insert(title, game);
                }
            }
        }
        let mut manifest = Manifest(manifest);
        let secondaries = Arc::new(secondaries);
        manifest.incorporate_secondary_manifests(secondaries.as_ref().clone());
        manifest.add_custom_games(config);
        Some((
            manifest,
            ManifestSnapshot {
                cache: Arc::new(file),
                secondaries,
            },
        ))
    }

    pub fn should_update(url: &str, cache: &cache::Manifests, force: bool, primary: bool) -> bool {
        if force {
            return true;
        }
        if !Self::path_for(url, primary).exists() {
            return true;
        }
        match cache.get(url) {
            None => true,
            Some(cached) => {
                let now = chrono::offset::Utc::now();
                now.signed_duration_since(cached.checked.unwrap_or_default())
                    .num_hours()
                    >= 24
            }
        }
    }

    pub fn update(
        config: ManifestConfig,
        cache: cache::Manifests,
        force: bool,
        network_security: Security,
    ) -> Vec<Result<Option<ManifestUpdate>, Error>> {
        let mut out = vec![];

        if config.enable || force {
            out.push(Self::update_one(config.url(), &cache, force, true, network_security));
        }

        for secondary in config.secondary_manifest_urls(force) {
            out.push(Self::update_one(secondary, &cache, force, false, network_security));
        }

        out
    }

    fn update_one(
        url: &str,
        cache: &cache::Manifests,
        force: bool,
        primary: bool,
        network_security: Security,
    ) -> Result<Option<ManifestUpdate>, Error> {
        let identifier = (!primary).then(|| url.to_string());
        let cannot_update = || Error::ManifestCannotBeUpdated {
            identifier: identifier.clone(),
        };

        if !Self::should_update(url, cache, force, primary) {
            return Ok(None);
        }

        let path = Self::path_for(url, primary);

        let mut req = get_reqwest_blocking_client(network_security)
            .get(url)
            .header(reqwest::header::USER_AGENT, &*crate::prelude::USER_AGENT);
        let old_etag = cache.get(url).and_then(|x| x.etag.clone());
        if let Some(etag) = old_etag.as_ref()
            && path.exists()
        {
            req = req.header(reqwest::header::IF_NONE_MATCH, etag);
        }
        let mut res = req.send().map_err(|e| {
            log::error!(
                "Unable to download manifest: {url} - {e} | {:?}",
                std::error::Error::source(&e)
            );
            cannot_update()
        })?;
        match res.status() {
            reqwest::StatusCode::OK => {
                app_dir().create_dirs().map_err(|e| {
                    log::error!("Unable to create directory for manifest: {url} - {e}");
                    cannot_update()
                })?;

                // Ensure that the manifest data is valid before we save it.
                let mut manifest_bytes = vec![];
                res.copy_to(&mut manifest_bytes).map_err(|e| {
                    log::error!(
                        "Unable to read manifest to bytes: {url} - {e} | {:?}",
                        std::error::Error::source(&e)
                    );
                    cannot_update()
                })?;
                let manifest_string = String::from_utf8(manifest_bytes).map_err(|e| {
                    log::error!("Unable to read manifest to string: {url} - {e}");
                    cannot_update()
                })?;
                let manifest = match Self::load_from_string(&manifest_string) {
                    Ok(manifest) => manifest,
                    Err(e) => {
                        log::error!("Unable to parse manifest: {url} - {e}");
                        return Err(Error::ManifestInvalid {
                            why: e.to_string(),
                            identifier: identifier.clone(),
                        });
                    }
                };

                path.write_with_content(&manifest_string).map_err(|e| {
                    log::error!("Unable to write manifest: {url} -> {path:?} - {e}");
                    cannot_update()
                })?;

                if primary {
                    Self::save_cache_for_content(&Self::cache_path(), &manifest_string, manifest);
                }

                let new_etag = res
                    .headers()
                    .get(reqwest::header::ETAG)
                    .map(|etag| String::from_utf8_lossy(etag.as_bytes()).to_string());

                Ok(Some(ManifestUpdate {
                    url: url.to_string(),
                    etag: new_etag,
                    timestamp: chrono::offset::Utc::now(),
                    modified: true,
                }))
            }
            reqwest::StatusCode::NOT_MODIFIED => Ok(Some(ManifestUpdate {
                url: url.to_string(),
                etag: old_etag,
                timestamp: chrono::offset::Utc::now(),
                modified: false,
            })),
            status => {
                log::error!("Got unexpected status for manifest: {url} - {status}");
                Err(cannot_update())
            }
        }
    }

    pub fn update_mut(config: &Config, cache: &mut Cache, force: bool) -> Result<(), Error> {
        let mut error = None;

        let updates = Self::update(
            config.manifest.clone(),
            cache.manifests.clone(),
            force,
            config.runtime.network_security,
        );
        for update in updates {
            match update {
                Ok(Some(update)) => {
                    cache.update_manifest(update);
                    cache.save();
                }
                Ok(None) => {}
                Err(e) => {
                    if error.is_none() {
                        error = Some(e);
                    }
                }
            }
        }

        if let Some(error) = error {
            return Err(error);
        }
        Ok(())
    }

    pub fn map_steam_ids_to_names(&self) -> HashMap<u32, String> {
        let mut out = HashMap::new();

        for (k, v) in &self.0 {
            if let Some(id) = v.steam.id {
                out.insert(id, k.to_string());
            }
            for id in &v.id.steam_extra {
                out.insert(*id, k.to_string());
            }
        }

        out
    }

    pub fn map_gog_ids_to_names(&self) -> HashMap<u64, String> {
        let mut out = HashMap::new();

        for (k, v) in &self.0 {
            if let Some(id) = v.gog.id {
                out.insert(id, k.to_string());
            }
            for id in &v.id.gog_extra {
                out.insert(*id, k.to_string());
            }
        }

        out
    }

    pub fn map_lutris_ids_to_names(&self) -> HashMap<String, String> {
        self.0
            .iter()
            .filter_map(|(k, v)| v.id.lutris.as_ref().map(|id| (id.to_string(), k.to_owned())))
            .collect()
    }

    pub fn incorporate_extensions(&mut self, config: &Config) {
        if !config.manifest.enable {
            self.0.clear();
        }

        let secondaries = Self::collect_secondary_manifests(config);
        self.incorporate_secondary_manifests(secondaries);
        self.add_custom_games(config);
    }

    pub fn with_extensions(mut self, config: &Config) -> Self {
        self.incorporate_extensions(config);
        self
    }

    pub fn add_custom_games(&mut self, config: &Config) {
        for custom_game in &config.custom_games {
            let name = &custom_game.name;

            if custom_game.ignore {
                continue;
            }
            if name.is_empty() {
                log::warn!("ignoring custom game with blank name: '{name}'");
                continue;
            }
            if name.trim() != name {
                log::warn!("ignoring custom game with outer whitespace: '{name}'");
                continue;
            }

            self.add_custom_game(custom_game.clone());
        }
    }

    pub fn add_custom_game(&mut self, custom: CustomGame) {
        if let Some(stored) = self.0.get_mut(&custom.name) {
            match custom.integration {
                Integration::Override => {
                    stored.alias = custom.alias;
                    stored.files = custom
                        .files
                        .into_iter()
                        .map(|x| (x, GameFileEntry::default()))
                        .collect();
                    stored.registry = custom
                        .registry
                        .into_iter()
                        .map(|x| (x, GameRegistryEntry::default()))
                        .collect();
                    stored.install_dir = custom
                        .install_dir
                        .into_iter()
                        .map(|x| (x, GameInstallDirEntry::default()))
                        .collect();
                    stored.launch = custom.executables.into_iter().map(|x| (x, vec![])).collect();
                    // We intentionally don't carry over the cloud info for custom games.
                    // If you choose not to back up games with cloud support,
                    // you probably still want to back up your customized versions of such games.
                    stored.cloud = CloudMetadata::default();
                    stored.sources.insert(Source::Custom);
                    stored.wine_prefix = custom.wine_prefix;
                }
                Integration::Extend => {
                    if custom.alias.is_some() {
                        stored.alias = custom.alias;
                    }
                    for item in custom.files {
                        stored.files.entry(item).or_default();
                    }
                    for item in custom.registry {
                        stored.registry.entry(item).or_default();
                    }
                    for item in custom.install_dir {
                        stored.install_dir.entry(item).or_default();
                    }
                    for item in custom.executables {
                        stored.launch.entry(item).or_default();
                    }
                    stored.cloud = CloudMetadata::default();
                    stored.sources.insert(Source::Custom);
                    stored.wine_prefix.extend(custom.wine_prefix);
                }
            }
        } else {
            let game = Game {
                alias: custom.alias,
                files: custom
                    .files
                    .into_iter()
                    .map(|x| (x, GameFileEntry::default()))
                    .collect(),
                registry: custom
                    .registry
                    .into_iter()
                    .map(|x| (x, GameRegistryEntry::default()))
                    .collect(),
                install_dir: custom
                    .install_dir
                    .into_iter()
                    .map(|x| (x, GameInstallDirEntry::default()))
                    .collect(),
                launch: custom.executables.into_iter().map(|x| (x, vec![])).collect(),
                sources: BTreeSet::from_iter([Source::Custom]),
                wine_prefix: custom.wine_prefix,
                ..Default::default()
            };

            self.0.insert(custom.name, game);
        }
    }

    fn collect_secondary_manifests(config: &Config) -> Vec<Secondary> {
        let mut out = config.manifest.load_secondary_manifests();
        for root in &config.roots {
            for (path, secondary) in root.find_secondary_manifests() {
                out.push(Secondary {
                    id: path.render(),
                    path,
                    integration: Integration::Extend,
                    data: secondary,
                });
            }
        }
        out
    }

    fn incorporate_secondary_manifests(&mut self, secondaries: Vec<Secondary>) {
        for secondary in secondaries {
            self.incorporate_secondary_manifest(secondary);
        }
    }

    pub fn load_secondary_manifests(&mut self, config: &Config) {
        self.incorporate_secondary_manifests(Self::collect_secondary_manifests(config));
    }

    pub fn incorporate_secondary_manifest(&mut self, secondary: Secondary) {
        log::debug!("incorporating secondary manifest: {}", secondary.id);
        let manifest = secondary.data.0;

        for (name, mut game) in manifest {
            if name.is_empty() {
                log::warn!("ignoring secondary manifest game with blank name: '{name}'");
                continue;
            }
            if name.trim() != name {
                log::warn!("ignoring secondary manifest game with outer whitespace: '{name}'");
                continue;
            }

            game.normalize_relative_paths();

            if secondary.integration == Integration::Extend
                && let Some(standard) = self.0.get_mut(&name)
            {
                log::debug!("extending game from secondary manifest: {name}");

                standard.files.extend(game.files);
                standard.launch.extend(game.launch);
                standard.registry.extend(game.registry);

                if let Some(folder) = secondary.path.parent().and_then(|x| x.leaf()) {
                    standard.install_dir.insert(folder, GameInstallDirEntry {});
                }
                standard.install_dir.extend(game.install_dir);

                if standard.steam.is_empty() {
                    standard.steam = game.steam;
                }

                if standard.gog.is_empty() {
                    standard.gog = game.gog;
                }

                if standard.id.flatpak.is_none() {
                    standard.id.flatpak = game.id.flatpak;
                }
                if standard.id.lutris.is_none() {
                    standard.id.lutris = game.id.lutris;
                }
                standard.id.gog_extra.extend(game.id.gog_extra);
                standard.id.steam_extra.extend(game.id.steam_extra);

                for note in &mut game.notes {
                    note.source = Some(secondary.id.clone());
                }
                standard.notes.extend(game.notes);

                standard.sources.insert(Source::Secondary(secondary.id.clone()));
            } else {
                if self.0.contains_key(&name) {
                    log::debug!("overriding game from secondary manifest: {name}");
                } else {
                    log::debug!("adding game from secondary manifest: {name}");
                }

                if let Some(folder) = secondary.path.parent().and_then(|x| x.leaf()) {
                    game.install_dir.insert(folder, GameInstallDirEntry {});
                }

                for note in &mut game.notes {
                    note.source = Some(secondary.id.clone());
                }

                game.sources.insert(Source::Secondary(secondary.id.clone()));

                self.0.insert(name, game);
            }
        }
    }

    pub fn processable_titles(&self) -> impl Iterator<Item = &String> {
        self.processable_games().map(|(k, _)| k)
    }

    pub fn processable_games(&self) -> impl Iterator<Item = (&String, &Game)> {
        self.0.iter().filter(|(_, v)| {
            let Game {
                alias,
                files,
                install_dir: _,
                launch: _,
                registry,
                steam,
                gog,
                id,
                cloud: _,
                notes: _,
                sources: _,
                wine_prefix: _,
            } = &v;
            alias.is_none()
                && (!files.is_empty() || !registry.is_empty() || !steam.is_empty() || !gog.is_empty() || !id.is_empty())
        })
    }

    pub fn primary_titles(&self) -> BTreeSet<String> {
        self.0
            .iter()
            .filter_map(|(k, v)| v.alias.is_none().then_some(k))
            .cloned()
            .collect()
    }

    pub fn resolve_alias(&self, name: &str) -> Option<String> {
        let mut i = 0;
        let mut lookup = name;
        loop {
            if i >= 100 {
                return None;
            }

            let game = self.0.get(lookup)?;
            match game.alias.as_ref() {
                Some(alias) => {
                    lookup = alias.as_str();
                }
                None => {
                    return if i == 0 { None } else { Some(lookup.to_string()) };
                }
            }

            i += 1;
        }
    }

    pub fn aliases(&self) -> HashMap<String, String> {
        self.0
            .keys()
            .filter_map(|k| self.resolve_alias(k).map(|t| (k.clone(), t)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use pretty_assertions::assert_eq;
    use velcro::{btree_map, btree_set, hash_map};

    use super::*;
    use crate::testing::s;

    fn cache_paths(dir: &tempfile::TempDir) -> (StrictPath, StrictPath) {
        let dir = StrictPath::from(dir.path());
        (dir.joined("manifest.yaml"), dir.joined("manifest.bin"))
    }

    fn decode_cache(bytes: &[u8]) -> (String, Manifest) {
        let split = bytes.iter().position(|&b| b == b'\n').unwrap();
        (
            String::from_utf8(bytes[..split].to_vec()).unwrap(),
            Manifest::decode_cache(&bytes[split + 1..]).unwrap(),
        )
    }

    #[test]
    fn cached_manifest_matches_yaml_and_is_reused() {
        let dir = tempfile::tempdir().unwrap();
        let (yaml, cache) = cache_paths(&dir);
        let content = r#"
game:
  alias: other
  files:
    save:
      tags: [save]
      when: [{os: windows, store: steam}]
  launch:
    "<base>/game.exe":
      - when: [{os: windows}]
    "<base>/game.app": [{}]
  registry:
    key:
      tags: [config]
      when: [{store: epic}]
  installDir: {Game: {}}
  steam: {id: 123}
  gog: {id: 456}
  id: {flatpak: com.example.Game, gogExtra: [1, 2], steamExtra: [3, 4], lutris: slug}
  cloud: {steam: true, gog: true}
  notes: [{message: hello}]
"#;
        yaml.write_with_content(content).unwrap();
        let expected = Manifest::load_from_string(content).unwrap();

        assert_eq!(expected, Manifest::load_cached(&yaml, &cache).unwrap());
        let (_, stored) = decode_cache(&std::fs::read(cache.as_std_path_buf().unwrap()).unwrap());
        assert_eq!(expected, stored);
        assert_eq!(expected, Manifest::load_cached(&yaml, &cache).unwrap());
    }

    #[test]
    fn changed_manifest_invalidates_cache_even_with_same_size_and_mtime() {
        let dir = tempfile::tempdir().unwrap();
        let (yaml, cache) = cache_paths(&dir);
        yaml.write_with_content("first: {}\n").unwrap();
        Manifest::load_cached(&yaml, &cache).unwrap();
        let old_time = filetime::FileTime::from_last_modification_time(&yaml.metadata().unwrap());
        yaml.write_with_content("other: {}\n").unwrap();
        filetime::set_file_mtime(yaml.as_std_path_buf().unwrap(), old_time).unwrap();

        let expected = Manifest::load_from_string("other: {}\n").unwrap();
        assert_eq!(expected, Manifest::load_cached(&yaml, &cache).unwrap());
    }

    #[test]
    fn unusable_cache_falls_back_to_yaml() {
        let dir = tempfile::tempdir().unwrap();
        let (yaml, cache) = cache_paths(&dir);
        yaml.write_with_content("game: {}\n").unwrap();
        let expected = Manifest::load_from_string("game: {}\n").unwrap();

        cache.write_with_content("{").unwrap();
        assert_eq!(expected, Manifest::load_cached(&yaml, &cache).unwrap());

        let stale = Manifest::load_from_string("stale: {}\n").unwrap();
        Manifest::save_cache(
            &cache,
            "0.0.0:0000000000000000:deadbeef:deadbeef",
            &Manifest::encode_cache(&stale),
        )
        .unwrap();
        assert_eq!(expected, Manifest::load_cached(&yaml, &cache).unwrap());

        std::fs::remove_file(cache.as_std_path_buf().unwrap()).unwrap();
        std::fs::create_dir(cache.as_std_path_buf().unwrap()).unwrap();
        assert_eq!(expected, Manifest::load_cached(&yaml, &cache).unwrap());
    }

    #[test]
    fn truncated_cache_falls_back_to_yaml() {
        let dir = tempfile::tempdir().unwrap();
        let (yaml, cache) = cache_paths(&dir);
        let content = "game:\n  files:\n    <home>/save.dat: {}\n";
        yaml.write_with_content(content).unwrap();
        Manifest::load_cached(&yaml, &cache).unwrap();

        let path = cache.as_std_path_buf().unwrap();
        let good = std::fs::read(&path).unwrap();
        let body_start = good.iter().position(|&b| b == b'\n').unwrap() + 1;
        std::fs::write(&path, &good[..body_start + (good.len() - body_start) / 2]).unwrap();
        assert_eq!(
            Manifest::load_from_string(content).unwrap(),
            Manifest::load_cached(&yaml, &cache).unwrap()
        );
        assert_eq!(good, std::fs::read(&path).unwrap());
    }

    #[test]
    fn cache_is_replaced_rather_than_rewritten_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let (yaml, cache) = cache_paths(&dir);
        yaml.write_with_content("first: {}\n").unwrap();
        Manifest::load_cached(&yaml, &cache).unwrap();
        let mut reader = std::fs::File::open(cache.as_std_path_buf().unwrap()).unwrap();

        yaml.write_with_content("second: {}\n").unwrap();
        Manifest::load_cached(&yaml, &cache).unwrap();

        // A reader of the previous cache must still see that whole generation, never a mix.
        let mut old = Vec::new();
        std::io::Read::read_to_end(&mut reader, &mut old).unwrap();
        let (_, old) = decode_cache(&old);
        assert_eq!(Manifest::load_from_string("first: {}\n").unwrap(), old);
        assert_eq!(2, std::fs::read_dir(dir.path()).unwrap().count());
    }

    #[test]
    fn can_parse_game_with_no_fields() {
        let manifest = Manifest::load_from_string(
            r#"
            game: {}
            "#,
        )
        .unwrap();

        assert_eq!(
            Game {
                alias: None,
                files: Default::default(),
                install_dir: Default::default(),
                launch: Default::default(),
                registry: Default::default(),
                steam: Default::default(),
                gog: Default::default(),
                id: Default::default(),
                cloud: Default::default(),
                notes: Default::default(),
                sources: Default::default(),
                wine_prefix: Default::default(),
            },
            manifest.0["game"],
        );
    }

    #[test]
    fn can_parse_game_with_all_fields() {
        let manifest = Manifest::load_from_string(
            r#"
            game:
              alias: other
              files:
                foo:
                  when:
                    - os: windows
                      store: steam
                  tags:
                    - save
              installDir:
                ExampleGame: {}
              registry:
                bar:
                  when:
                    - store: epic
                  tags:
                    - config
              steam:
                id: 101
              gog:
                id: 102
              id:
                flatpak: com.example.Game
                gogExtra: [10, 11]
                lutris: slug
                steamExtra: [1, 2]
              cloud:
                epic: true
                gog: true
                origin: true
                steam: true
                uplay: true
            "#,
        )
        .unwrap();

        assert_eq!(
            Game {
                alias: Some("other".to_string()),
                files: btree_map! {
                    s("foo"): GameFileEntry {
                        when: btree_set![
                            GameFileConstraint {
                                os: Some(Os::Windows),
                                store: Some(Store::Steam),
                            }
                        ],
                        tags: btree_set![Tag::Save],
                    }
                },
                install_dir: btree_map! {
                    s("ExampleGame"): GameInstallDirEntry {}
                },
                launch: Default::default(),
                registry: btree_map! {
                    s("bar"): GameRegistryEntry {
                        when: btree_set![
                            GameRegistryConstraint {
                                store: Some(Store::Epic),
                            }
                        ],
                        tags: btree_set![Tag::Config]
                    },
                },
                steam: SteamMetadata { id: Some(101) },
                gog: GogMetadata { id: Some(102) },
                id: IdMetadata {
                    flatpak: Some("com.example.Game".to_string()),
                    gog_extra: vec![10, 11].into_iter().collect(),
                    lutris: Some("slug".to_string()),
                    steam_extra: vec![1, 2].into_iter().collect(),
                },
                cloud: CloudMetadata {
                    epic: true,
                    gog: true,
                    origin: true,
                    steam: true,
                    uplay: true
                },
                notes: Default::default(),
                sources: Default::default(),
                wine_prefix: Default::default(),
            },
            manifest.0["game"],
        );
    }

    #[test]
    fn can_parse_game_with_minimal_files() {
        let manifest = Manifest::load_from_string(
            r#"
            game:
              files: {}
            "#,
        )
        .unwrap();

        assert!(manifest.0["game"].files.is_empty());
    }

    #[test]
    fn can_parse_game_with_minimal_files_when() {
        let manifest = Manifest::load_from_string(
            r#"
            game:
              files:
                foo:
                  when: []
            "#,
        )
        .unwrap();

        assert!(manifest.0["game"].files["foo"].when.is_empty());
    }

    #[test]
    fn can_parse_game_with_minimal_files_when_item() {
        let manifest = Manifest::load_from_string(
            r#"
            game:
              files:
                foo:
                  when:
                    - {}
            "#,
        )
        .unwrap();

        assert_eq!(
            &GameFileConstraint { os: None, store: None },
            manifest.0["game"].files["foo"].when.first().unwrap(),
        );
    }

    #[test]
    fn can_parse_game_with_minimal_files_tags() {
        let manifest = Manifest::load_from_string(
            r#"
            game:
              files:
                foo:
                  tags: []
            "#,
        )
        .unwrap();

        assert!(manifest.0["game"].files["foo"].tags.is_empty());
    }

    #[test]
    fn can_parse_game_with_minimal_install_dir() {
        let manifest = Manifest::load_from_string(
            r#"
            game:
              installDir: {}
            "#,
        )
        .unwrap();

        assert!(manifest.0["game"].install_dir.is_empty());
    }

    #[test]
    fn can_parse_game_with_minimal_registry() {
        let manifest = Manifest::load_from_string(
            r#"
            game:
              registry: {}
            "#,
        )
        .unwrap();

        assert!(manifest.0["game"].registry.is_empty());
    }

    #[test]
    fn can_parse_game_with_minimal_registry_when() {
        let manifest = Manifest::load_from_string(
            r#"
            game:
              registry:
                foo:
                  when: []
            "#,
        )
        .unwrap();

        assert!(manifest.0["game"].registry["foo"].when.is_empty());
    }

    #[test]
    fn can_parse_game_with_minimal_registry_when_item() {
        let manifest = Manifest::load_from_string(
            r#"
            game:
              registry:
                foo:
                  when:
                    - {}
            "#,
        )
        .unwrap();

        assert_eq!(
            &GameRegistryConstraint { store: None },
            manifest.0["game"].registry["foo"].when.first().unwrap(),
        );
    }

    #[test]
    fn can_parse_game_with_minimal_registry_tags() {
        let manifest = Manifest::load_from_string(
            r#"
            game:
              registry:
                foo:
                  tags: []
            "#,
        )
        .unwrap();

        assert!(manifest.0["game"].registry["foo"].tags.is_empty());
    }

    #[test]
    fn can_parse_game_with_minimal_steam() {
        let manifest = Manifest::load_from_string(
            r#"
            game:
              steam: {}
            "#,
        )
        .unwrap();

        assert_eq!(SteamMetadata { id: None }, manifest.0["game"].steam);
    }

    #[test]
    fn can_parse_game_with_minimal_gog() {
        let manifest = Manifest::load_from_string(
            r#"
            game:
              gog: {}
            "#,
        )
        .unwrap();

        assert_eq!(GogMetadata { id: None }, manifest.0["game"].gog);
    }

    #[test]
    fn can_get_aliases() {
        let manifest = Manifest::load_from_string(
            r#"
            foo: {}
            bar:
              alias: foo
            baz:
              alias: bar
            "#,
        )
        .unwrap();

        assert_eq!(
            hash_map! {
                "bar".to_string(): "foo".to_string(),
                "baz".to_string(): "foo".to_string(),
            },
            manifest.aliases(),
        );
    }

    #[test]
    fn can_incorporate_custom_game_as_new_entry() {
        use crate::resource::config::{CustomGame, Integration};

        let custom = CustomGame {
            name: "game".to_string(),
            ignore: false,
            integration: Integration::Override,
            alias: Some("other".to_string()),
            prefer_alias: false,
            files: vec!["<home>/save.dat".to_string()],
            registry: vec![r"HKEY_CURRENT_USER\Software\Game".to_string()],
            install_dir: vec!["GameDir".to_string()],
            wine_prefix: vec!["/prefix/custom".to_string()],
            executables: vec!["<base>/game.exe".to_string()],
            retention: None,
            expanded: false,
        };

        let config = Config {
            custom_games: vec![custom],
            ..Default::default()
        };

        let mut manifest = Manifest::default();
        manifest.add_custom_games(&config);

        assert_eq!(
            Game {
                alias: Some("other".to_string()),
                files: btree_map! {
                    "<home>/save.dat".to_string(): GameFileEntry::default(),
                },
                install_dir: btree_map! {
                    "GameDir".to_string(): GameInstallDirEntry::default(),
                },
                launch: btree_map! {
                    "<base>/game.exe".to_string(): vec![],
                },
                registry: btree_map! {
                    r"HKEY_CURRENT_USER\Software\Game".to_string(): GameRegistryEntry::default(),
                },
                sources: BTreeSet::from([Source::Custom]),
                wine_prefix: vec!["/prefix/custom".to_string()],
                ..Default::default()
            },
            manifest.0["game"],
        );
    }

    #[test]
    fn can_incorporate_custom_game_as_override() {
        use crate::resource::config::{CustomGame, Integration};

        let custom = CustomGame {
            name: "game".to_string(),
            ignore: false,
            integration: Integration::Override,
            alias: Some("other".to_string()),
            prefer_alias: false,
            files: vec!["<home>/save.dat".to_string()],
            registry: vec![r"HKEY_CURRENT_USER\Software\Game".to_string()],
            install_dir: vec!["GameDir".to_string()],
            wine_prefix: vec!["/prefix/custom".to_string()],
            executables: vec!["<base>/custom.exe".to_string()],
            retention: None,
            expanded: false,
        };
        let ignored = CustomGame {
            name: "game".to_string(),
            ignore: true,
            integration: Integration::Override,
            alias: None,
            prefer_alias: false,
            files: vec!["<home>/ignored.dat".to_string()],
            registry: vec![],
            install_dir: vec![],
            wine_prefix: vec!["/prefix/ignored".to_string()],
            executables: vec!["<base>/ignored.exe".to_string()],
            retention: None,
            expanded: false,
        };

        let config = Config {
            custom_games: vec![custom, ignored],
            ..Default::default()
        };

        let mut manifest = Manifest::load_from_string(
            r#"
            game:
              files:
                <home>/old.dat: {}
              installDir:
                OldDir: {}
              registry:
                HKEY_CURRENT_USER\Software\Old: {}
              steam:
                id: 123
              cloud:
                epic: true
            "#,
        )
        .unwrap();
        manifest.0.get_mut("game").unwrap().sources.insert(Source::Primary);
        manifest.add_custom_games(&config);

        assert_eq!(
            Game {
                alias: Some("other".to_string()),
                files: btree_map! {
                    "<home>/save.dat".to_string(): GameFileEntry::default(),
                },
                install_dir: btree_map! {
                    "GameDir".to_string(): GameInstallDirEntry::default(),
                },
                launch: btree_map! {
                    "<base>/custom.exe".to_string(): vec![],
                },
                registry: btree_map! {
                    r"HKEY_CURRENT_USER\Software\Game".to_string(): GameRegistryEntry::default(),
                },
                steam: SteamMetadata { id: Some(123) },
                sources: BTreeSet::from([Source::Primary, Source::Custom]),
                wine_prefix: vec!["/prefix/custom".to_string()],
                ..Default::default()
            },
            manifest.0["game"],
        );
    }

    #[test]
    fn can_parse_launch_entries() {
        let manifest = Manifest::load_from_string(
            r#"
            game:
              launch:
                "<base>/game.exe":
                  - arguments: "-windowed"
                    workingDir: "<base>/bin"
                    when:
                      - bit: 64
                        os: windows
                        store: steam
                "<base>/game.app":
                  - when:
                      - os: mac
                        store: steam
            "#,
        )
        .unwrap();

        assert_eq!(
            btree_map! {
                "<base>/game.exe".to_string(): vec![GameLaunchEntry {
                    when: btree_set! {
                        GameLaunchConstraint {
                            os: Some(Os::Windows),
                        }
                    },
                }],
                "<base>/game.app".to_string(): vec![GameLaunchEntry {
                    when: btree_set! {
                        GameLaunchConstraint {
                            os: Some(Os::Mac),
                        }
                    },
                }],
            },
            manifest.0["game"].launch,
        );
    }

    #[test]
    fn can_incorporate_secondary_manifest_as_extend() {
        let mut manifest = Manifest::load_from_string(
            r#"
            game:
              files:
                <home>/primary.dat: {}
              installDir:
                PrimaryDir: {}
              launch:
                <base>/primary.exe: []
              registry:
                HKEY_CURRENT_USER\Software\Primary: {}
              steam:
                id: 123
              gog:
                id: 456
              id:
                flatpak: com.example.Primary
                gogExtra: [1]
                steamExtra: [2]
              cloud:
                steam: true
              notes:
                - message: primary note
            "#,
        )
        .unwrap();
        manifest.0.get_mut("game").unwrap().sources.insert(Source::Primary);

        let secondary_data = Manifest::load_from_string(
            r#"
            game:
              files:
                <home>/secondary.dat: {}
              installDir:
                SecondaryDir: {}
              launch:
                <base>/secondary.exe: []
              registry:
                HKEY_CURRENT_USER\Software\Secondary: {}
              steam:
                id: 999
              gog:
                id: 888
              id:
                flatpak: com.example.Secondary
                gogExtra: [3]
                steamExtra: [4]
              notes:
                - message: secondary note
            new-game:
              files:
                <home>/new.dat: {}
            "#,
        )
        .unwrap();

        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        std::fs::create_dir(&folder).unwrap();
        let secondary_path = folder.join("extra.yaml");
        std::fs::write(&secondary_path, "").unwrap();

        manifest.incorporate_secondary_manifest(Secondary {
            id: "secondary-1".to_string(),
            path: StrictPath::from(secondary_path),
            integration: Integration::Extend,
            data: secondary_data,
        });

        assert_eq!(
            Game {
                files: btree_map! {
                    "<home>/primary.dat".to_string(): GameFileEntry::default(),
                    "<home>/secondary.dat".to_string(): GameFileEntry::default(),
                },
                install_dir: btree_map! {
                    "PrimaryDir".to_string(): GameInstallDirEntry::default(),
                    "SecondaryDir".to_string(): GameInstallDirEntry::default(),
                    "folder".to_string(): GameInstallDirEntry::default(),
                },
                launch: btree_map! {
                    "<base>/primary.exe".to_string(): vec![],
                    "<base>/secondary.exe".to_string(): vec![],
                },
                registry: btree_map! {
                    r"HKEY_CURRENT_USER\Software\Primary".to_string(): GameRegistryEntry::default(),
                    r"HKEY_CURRENT_USER\Software\Secondary".to_string(): GameRegistryEntry::default(),
                },
                steam: SteamMetadata { id: Some(123) },
                gog: GogMetadata { id: Some(456) },
                id: IdMetadata {
                    flatpak: Some("com.example.Primary".to_string()),
                    gog_extra: BTreeSet::from([1, 3]),
                    lutris: None,
                    steam_extra: BTreeSet::from([2, 4]),
                },
                cloud: CloudMetadata {
                    steam: true,
                    ..Default::default()
                },
                notes: vec![
                    Note {
                        message: "primary note".to_string(),
                        source: None,
                    },
                    Note {
                        message: "secondary note".to_string(),
                        source: Some("secondary-1".to_string()),
                    },
                ],
                sources: BTreeSet::from([Source::Primary, Source::Secondary("secondary-1".to_string())]),
                ..Default::default()
            },
            manifest.0["game"],
        );

        assert_eq!(
            Game {
                files: btree_map! {
                    "<home>/new.dat".to_string(): GameFileEntry::default(),
                },
                install_dir: btree_map! {
                    "folder".to_string(): GameInstallDirEntry::default(),
                },
                sources: BTreeSet::from([Source::Secondary("secondary-1".to_string())]),
                ..Default::default()
            },
            manifest.0["new-game"],
        );
    }

    #[test]
    fn can_incorporate_secondary_manifest_as_override() {
        let mut manifest = Manifest::load_from_string(
            r#"
            game:
              alias: OldAlias
              files:
                <home>/primary.dat: {}
              installDir:
                PrimaryDir: {}
              launch:
                <base>/primary.exe: []
              registry:
                HKEY_CURRENT_USER\Software\Primary: {}
              steam:
                id: 123
              gog:
                id: 456
              id:
                flatpak: com.example.Primary
                lutris: primary-slug
                gogExtra: [1]
                steamExtra: [2]
              cloud:
                steam: true
              notes:
                - message: primary note
            untouched:
              files:
                <home>/untouched.dat: {}
            "#,
        )
        .unwrap();
        for game in manifest.0.values_mut() {
            game.sources.insert(Source::Primary);
        }

        let secondary_data = Manifest::load_from_string(
            r#"
            game:
              files:
                <home>/override.dat: {}
              notes:
                - message: override note
            new-game:
              files:
                <home>/new.dat: {}
            "#,
        )
        .unwrap();

        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        std::fs::create_dir(&folder).unwrap();
        let secondary_path = folder.join("override.yaml");
        std::fs::write(&secondary_path, "").unwrap();

        manifest.incorporate_secondary_manifest(Secondary {
            id: "secondary-override".to_string(),
            path: StrictPath::from(secondary_path),
            integration: Integration::Override,
            data: secondary_data,
        });

        assert_eq!(
            Game {
                files: btree_map! {
                    "<home>/override.dat".to_string(): GameFileEntry::default(),
                },
                install_dir: btree_map! {
                    "folder".to_string(): GameInstallDirEntry::default(),
                },
                notes: vec![Note {
                    message: "override note".to_string(),
                    source: Some("secondary-override".to_string()),
                }],
                sources: BTreeSet::from([Source::Secondary("secondary-override".to_string())]),
                ..Default::default()
            },
            manifest.0["game"],
        );

        assert_eq!(
            Game {
                files: btree_map! {
                    "<home>/untouched.dat".to_string(): GameFileEntry::default(),
                },
                sources: BTreeSet::from([Source::Primary]),
                ..Default::default()
            },
            manifest.0["untouched"],
        );

        assert_eq!(
            Game {
                files: btree_map! {
                    "<home>/new.dat".to_string(): GameFileEntry::default(),
                },
                install_dir: btree_map! {
                    "folder".to_string(): GameInstallDirEntry::default(),
                },
                sources: BTreeSet::from([Source::Secondary("secondary-override".to_string())]),
                ..Default::default()
            },
            manifest.0["new-game"],
        );
    }

    #[test]
    fn can_incorporate_multiple_secondary_manifests_with_mixed_integration() {
        let primary = || {
            let mut m = Manifest::load_from_string(
                r#"
                game:
                  files:
                    <home>/primary.dat: {}
                "#,
            )
            .unwrap();
            m.0.get_mut("game").unwrap().sources.insert(Source::Primary);
            m
        };
        let sec1 = Manifest::load_from_string(
            r#"
            game:
              files:
                <home>/sec1.dat: {}
            "#,
        )
        .unwrap();
        let sec2 = Manifest::load_from_string(
            r#"
            game:
              files:
                <home>/sec2.dat: {}
            "#,
        )
        .unwrap();

        // Override followed by Extend: sec1 replaces primary, then sec2 extends sec1.
        let mut m1 = primary();
        m1.incorporate_secondary_manifest(Secondary {
            id: "sec1".to_string(),
            path: StrictPath::default(),
            integration: Integration::Override,
            data: sec1.clone(),
        });
        m1.incorporate_secondary_manifest(Secondary {
            id: "sec2".to_string(),
            path: StrictPath::default(),
            integration: Integration::Extend,
            data: sec2.clone(),
        });
        assert_eq!(
            btree_map! {
                "<home>/sec1.dat".to_string(): GameFileEntry::default(),
                "<home>/sec2.dat".to_string(): GameFileEntry::default(),
            },
            m1.0["game"].files,
        );
        assert_eq!(
            BTreeSet::from([
                Source::Secondary("sec1".to_string()),
                Source::Secondary("sec2".to_string()),
            ]),
            m1.0["game"].sources,
        );

        // Extend followed by Override: sec1 extends primary, then sec2 replaces both.
        let mut m2 = primary();
        m2.incorporate_secondary_manifest(Secondary {
            id: "sec1".to_string(),
            path: StrictPath::default(),
            integration: Integration::Extend,
            data: sec1,
        });
        m2.incorporate_secondary_manifest(Secondary {
            id: "sec2".to_string(),
            path: StrictPath::default(),
            integration: Integration::Override,
            data: sec2,
        });
        assert_eq!(
            btree_map! {
                "<home>/sec2.dat".to_string(): GameFileEntry::default(),
            },
            m2.0["game"].files,
        );
        assert_eq!(
            BTreeSet::from([Source::Secondary("sec2".to_string())]),
            m2.0["game"].sources,
        );
    }

    #[test]
    fn can_load_secondary_manifest_from_config_with_override_integration() {
        use crate::resource::config::SecondaryManifestConfig;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("override.yaml");
        std::fs::write(
            &path,
            r#"
game:
  files:
    <home>/override.dat: {}
"#,
        )
        .unwrap();

        let mut config = Config::default();
        config.manifest.secondary = vec![SecondaryManifestConfig::Local {
            path: StrictPath::from(path),
            enable: true,
            integration: Integration::Override,
        }];

        let manifest = Manifest::load_from_string(
            r#"
            game:
              files:
                <home>/primary.dat: {}
              steam:
                id: 123
            "#,
        )
        .unwrap();
        let mut extend_manifest = manifest.clone();
        extend_manifest
            .0
            .get_mut("game")
            .unwrap()
            .sources
            .insert(Source::Primary);
        let extend_secondary = dir.path().join("extend-secondary.yaml");
        std::fs::write(
            &extend_secondary,
            r#"
            game:
              id:
                lutris: my-lutris-slug
            "#,
        )
        .unwrap();
        let mut extend_config = Config::default();
        extend_config.manifest.secondary = vec![SecondaryManifestConfig::Local {
            path: StrictPath::from(extend_secondary.as_path()),
            enable: true,
            integration: Integration::Extend,
        }];
        extend_manifest.load_secondary_manifests(&extend_config);
        assert_eq!(Some("my-lutris-slug".to_string()), extend_manifest.0["game"].id.lutris);

        let mut manifest = manifest;
        manifest.0.get_mut("game").unwrap().sources.insert(Source::Primary);

        manifest.load_secondary_manifests(&config);

        assert_eq!(
            btree_map! {
                "<home>/override.dat".to_string(): GameFileEntry::default(),
            },
            manifest.0["game"].files,
        );
        assert_eq!(SteamMetadata::default(), manifest.0["game"].steam);
    }

    #[test]
    fn can_incorporate_custom_game_as_extend() {
        let mut manifest = Manifest::load_from_string(
            r#"
            game:
              files:
                <home>/existing.dat:
                  tags: [save]
              installDir:
                OldDir: {}
              launch:
                <base>/old.exe:
                  - when:
                      - os: windows
              registry:
                HKEY_CURRENT_USER\Software\Old:
                  tags: [config]
              steam:
                id: 123
              cloud:
                steam: true
            "#,
        )
        .unwrap();
        let stored = manifest.0.get_mut("game").unwrap();
        stored.sources.insert(Source::Primary);
        stored.wine_prefix = vec![s("/prefix/existing")];

        manifest.add_custom_game(CustomGame {
            name: s("game"),
            ignore: false,
            integration: Integration::Extend,
            alias: Some(s("other")),
            prefer_alias: false,
            files: vec![s("<home>/existing.dat"), s("<home>/extra.dat")],
            registry: vec![s(r"HKEY_CURRENT_USER\Software\New")],
            install_dir: vec![s("NewDir")],
            wine_prefix: vec![s("/prefix/custom")],
            executables: vec![s("<base>/old.exe"), s("<base>/new.exe")],
            retention: None,
            expanded: false,
        });

        assert_eq!(
            Game {
                alias: Some(s("other")),
                files: btree_map! {
                    s("<home>/existing.dat"): GameFileEntry {
                        tags: btree_set![Tag::Save],
                        ..Default::default()
                    },
                    s("<home>/extra.dat"): GameFileEntry::default(),
                },
                install_dir: btree_map! {
                    s("OldDir"): GameInstallDirEntry::default(),
                    s("NewDir"): GameInstallDirEntry::default(),
                },
                launch: btree_map! {
                    s("<base>/old.exe"): vec![GameLaunchEntry {
                        when: btree_set![GameLaunchConstraint { os: Some(Os::Windows) }],
                    }],
                    s("<base>/new.exe"): vec![],
                },
                registry: btree_map! {
                    s(r"HKEY_CURRENT_USER\Software\Old"): GameRegistryEntry {
                        tags: btree_set![Tag::Config],
                        ..Default::default()
                    },
                    s(r"HKEY_CURRENT_USER\Software\New"): GameRegistryEntry::default(),
                },
                steam: SteamMetadata { id: Some(123) },
                cloud: CloudMetadata::default(),
                sources: BTreeSet::from([Source::Primary, Source::Custom]),
                wine_prefix: vec![s("/prefix/existing"), s("/prefix/custom")],
                ..Default::default()
            },
            manifest.0["game"],
        );

        // Extending an aliased entry with alias: None preserves the existing alias.
        manifest.add_custom_game(CustomGame {
            name: s("game"),
            integration: Integration::Extend,
            alias: None,
            files: vec![s("<home>/more.dat")],
            ..Default::default()
        });
        assert_eq!(Some(s("other")), manifest.0["game"].alias);
        assert!(manifest.0["game"].files.contains_key("<home>/more.dat"));
    }

    #[test]
    fn add_custom_games_skips_ignored_empty_and_outer_whitespace_names() {
        let config = Config {
            custom_games: vec![
                CustomGame {
                    name: s(""),
                    files: vec![s("/a")],
                    ..Default::default()
                },
                CustomGame {
                    name: s(" leading"),
                    files: vec![s("/b")],
                    ..Default::default()
                },
                CustomGame {
                    name: s("trailing "),
                    files: vec![s("/c")],
                    ..Default::default()
                },
                CustomGame {
                    name: s("ignored"),
                    ignore: true,
                    files: vec![s("/d")],
                    ..Default::default()
                },
                CustomGame {
                    name: s("valid"),
                    files: vec![s("/e")],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let mut manifest = Manifest::default();
        manifest.add_custom_games(&config);

        assert_eq!(btree_set![s("valid")], manifest.0.keys().cloned().collect());
    }

    #[test]
    fn incorporate_extensions_clears_primary_manifest_when_disabled() {
        use crate::resource::config::SecondaryManifestConfig;

        let dir = tempfile::tempdir().unwrap();
        let secondary_path = dir.path().join("secondary.yaml");
        std::fs::write(
            &secondary_path,
            r#"
secondary-game:
  files:
    <home>/sec.dat: {}
"#,
        )
        .unwrap();

        let config = Config {
            manifest: ManifestConfig {
                enable: false,
                secondary: vec![SecondaryManifestConfig::Local {
                    path: StrictPath::from(secondary_path),
                    enable: true,
                    integration: Integration::Extend,
                }],
                ..Default::default()
            },
            custom_games: vec![CustomGame {
                name: s("custom-game"),
                files: vec![s("<home>/custom.dat")],
                ..Default::default()
            }],
            ..Default::default()
        };

        let mut manifest = Manifest::load_from_string(
            r#"
            primary-game:
              files:
                <home>/primary.dat: {}
            "#,
        )
        .unwrap();
        manifest.incorporate_extensions(&config);

        assert_eq!(
            btree_set![s("custom-game"), s("secondary-game")],
            manifest.0.keys().cloned().collect(),
        );
    }

    #[test]
    fn processable_games_and_primary_titles_filter_aliases_and_empty_entries() {
        let manifest = Manifest::load_from_string(
            r#"
            empty: {}
            launch-only:
              launch:
                <base>/game.exe: []
            alias-game:
              alias: with-files
              files:
                <home>/ignored.dat: {}
            with-files:
              files:
                <home>/save.dat: {}
            with-registry:
              registry:
                HKEY_CURRENT_USER\Software\Game: {}
            steam-only:
              steam:
                id: 10
            gog-only:
              gog:
                id: 20
            id-only-flatpak:
              id:
                flatpak: org.example.Game
            id-only-lutris:
              id:
                lutris: some-slug
            "#,
        )
        .unwrap();

        assert_eq!(
            btree_set![
                s("gog-only"),
                s("id-only-flatpak"),
                s("id-only-lutris"),
                s("steam-only"),
                s("with-files"),
                s("with-registry"),
            ],
            manifest.processable_titles().cloned().collect(),
        );
        assert_eq!(
            manifest.processable_titles().cloned().collect::<BTreeSet<_>>(),
            manifest.processable_games().map(|(k, _)| k.clone()).collect(),
        );
        assert_eq!(
            btree_set![
                s("empty"),
                s("gog-only"),
                s("id-only-flatpak"),
                s("id-only-lutris"),
                s("launch-only"),
                s("steam-only"),
                s("with-files"),
                s("with-registry"),
            ],
            manifest.primary_titles(),
        );
    }

    #[test]
    fn resolve_alias_matches_aliases_map() {
        let manifest = Manifest::load_from_string(
            r#"
            foo: {}
            bar:
              alias: foo
            baz:
              alias: bar
            broken:
              alias: nonexistent
            self-cycle:
              alias: self-cycle
            cycle-a:
              alias: cycle-b
            cycle-b:
              alias: cycle-a
            "#,
        )
        .unwrap();

        assert_eq!(None, manifest.resolve_alias("foo"));
        assert_eq!(None, manifest.resolve_alias("unknown"));
        assert_eq!(Some(s("foo")), manifest.resolve_alias("bar"));
        assert_eq!(Some(s("foo")), manifest.resolve_alias("baz"));
        assert_eq!(None, manifest.resolve_alias("broken"));
        assert_eq!(None, manifest.resolve_alias("self-cycle"));
        assert_eq!(None, manifest.resolve_alias("cycle-a"));
        assert_eq!(None, manifest.resolve_alias("cycle-b"));
        assert_eq!(
            hash_map! {
                s("bar"): s("foo"),
                s("baz"): s("foo"),
            },
            manifest.aliases(),
        );
    }

    #[test]
    fn aliases_detects_cycles_and_broken_targets() {
        let manifest = Manifest::load_from_string(
            r#"
            target: {}
            good:
              alias: target
            broken:
              alias: nonexistent
            self-cycle:
              alias: self-cycle
            cycle-a:
              alias: cycle-b
            cycle-b:
              alias: cycle-a
            "#,
        )
        .unwrap();

        assert_eq!(
            hash_map! {
                s("good"): s("target"),
            },
            manifest.aliases(),
        );
    }

    #[test]
    fn should_update_checks_force_missing_file_missing_cache_and_24h_boundary() {
        crate::resource::with_temp_config_dir(|_dir| {
            let url = "https://example.com/secondary.yaml";
            let now = chrono::offset::Utc::now();

            let recent_cache = btree_map! {
                s(url): cache::Manifest {
                    etag: Some(s("e1")),
                    checked: Some(now - chrono::TimeDelta::hours(23) - chrono::TimeDelta::minutes(59)),
                    updated: None,
                },
            };

            // Force always triggers update even with recent cache.
            assert!(Manifest::should_update(url, &recent_cache, true, false));

            // Missing file triggers update even with recent cache.
            assert!(Manifest::should_update(url, &recent_cache, false, false));

            // Create the cached file on disk.
            let file_path = Manifest::path_for(url, false);
            file_path.create_parent_dir().unwrap();
            file_path.write_with_content("game: {}\n").unwrap();

            // Missing cache entry triggers update.
            assert!(Manifest::should_update(url, &cache::Manifests::new(), false, false));

            // Cache entry without `checked` timestamp defaults to epoch (>= 24h) -> update.
            let unchecked_cache = btree_map! {
                s(url): cache::Manifest {
                    etag: None,
                    checked: None,
                    updated: None,
                },
            };
            assert!(Manifest::should_update(url, &unchecked_cache, false, false));

            // Checked < 24h ago does NOT trigger update.
            assert!(!Manifest::should_update(url, &recent_cache, false, false));

            // Force overrides recent cache when file exists too.
            assert!(Manifest::should_update(url, &recent_cache, true, false));

            // Checked >= 24h ago triggers update.
            let stale_cache = btree_map! {
                s(url): cache::Manifest {
                    etag: Some(s("e1")),
                    checked: Some(now - chrono::TimeDelta::hours(24)),
                    updated: None,
                },
            };
            assert!(Manifest::should_update(url, &stale_cache, false, false));
        });
    }

    #[test]
    fn file_name_for_handles_primary_and_secondary_urls() {
        assert_eq!(
            "manifest.yaml",
            Manifest::file_name_for("https://example.com/any.yaml", true),
        );
        assert_eq!(
            "manifest-https___example.com_sub_extra.yaml",
            Manifest::file_name_for("https://example.com/sub/extra.yaml", false),
        );
        assert_eq!(
            "manifest-https___example.com_data.yaml",
            Manifest::file_name_for("https://example.com/data", false),
        );
    }

    #[test]
    fn save_cache_for_content_populates_cache_hit_for_load_cached() {
        let dir = tempfile::tempdir().unwrap();
        let (yaml, cache) = cache_paths(&dir);
        let content = "game:\n  files:\n    <home>/save.dat: {}\n";
        yaml.write_with_content(content).unwrap();

        let parsed = Manifest::load_from_string(content).unwrap();
        let returned = Manifest::save_cache_for_content(&cache, content, parsed.clone());
        assert_eq!(parsed, returned);
        assert!(cache.exists());

        let (header, stored) = decode_cache(&std::fs::read(cache.as_std_path_buf().unwrap()).unwrap());
        assert_eq!(
            Manifest::cache_header(&Manifest::content_sha1(content.as_bytes()), ""),
            header,
        );
        assert!(header.ends_with(':'));
        assert_eq!(parsed, stored);
        assert_eq!(parsed, Manifest::load_cached(&yaml, &cache).unwrap());
    }

    fn future_now() -> SystemTime {
        SystemTime::now() + Duration::from_secs(3600)
    }

    /// A replacement file has a new inode.
    #[cfg(unix)]
    fn replace_with_new_file(path: &StrictPath, content: &str) {
        let target = path.as_std_path_buf().unwrap();
        let tmp = target.with_file_name("replacement.yaml");
        std::fs::write(&tmp, content).unwrap();
        std::fs::rename(&tmp, target).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn matching_stamp_skips_reading_and_hashing_yaml() {
        let dir = tempfile::tempdir().unwrap();
        let (yaml, cache) = cache_paths(&dir);
        yaml.write_with_content("cached: {}\n").unwrap();
        let now = future_now();
        let expected = Manifest::load_cached_at(&yaml, &cache, now).unwrap();

        // Keep the recorded stamp but corrupt the sha: only a hit that never reads the YAML can pass.
        let path = cache.as_std_path_buf().unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let split = bytes.iter().position(|&b| b == b'\n').unwrap();
        let header = String::from_utf8(bytes[..split].to_vec()).unwrap();
        let (rest, stamp) = header.rsplit_once(':').unwrap();
        let (prefix, _) = rest.rsplit_once(':').unwrap();
        assert!(!stamp.is_empty());
        let mut tampered = format!("{prefix}:deadbeef:{stamp}\n").into_bytes();
        tampered.extend_from_slice(&bytes[split + 1..]);
        std::fs::write(&path, tampered).unwrap();

        assert_eq!(expected, Manifest::load_cached_at(&yaml, &cache, now).unwrap());

        // Once the file no longer matches the stamp, the real content wins.
        yaml.write_with_content("changed: {}\n").unwrap();
        assert_eq!(
            Manifest::load_from_string("changed: {}\n").unwrap(),
            Manifest::load_cached_at(&yaml, &cache, now).unwrap(),
        );
    }

    #[test]
    fn recently_written_manifest_records_empty_stamp() {
        let dir = tempfile::tempdir().unwrap();
        let (yaml, cache) = cache_paths(&dir);
        yaml.write_with_content("game: {}\n").unwrap();

        Manifest::load_cached_at(&yaml, &cache, SystemTime::now()).unwrap();

        let (header, _) = decode_cache(&std::fs::read(cache.as_std_path_buf().unwrap()).unwrap());
        assert!(header.ends_with(':'), "unexpected header: {header}");
    }

    #[cfg(unix)]
    #[test]
    fn later_load_records_settled_stamp_and_reuses_cache_body() {
        let dir = tempfile::tempdir().unwrap();
        let (yaml, cache) = cache_paths(&dir);
        yaml.write_with_content("game: {}\n").unwrap();
        let expected = Manifest::load_cached_at(&yaml, &cache, SystemTime::now()).unwrap();
        let path = cache.as_std_path_buf().unwrap();
        let before = std::fs::read(&path).unwrap();
        let (before_header, _) = decode_cache(&before);
        assert!(before_header.ends_with(':'));

        assert_eq!(expected, Manifest::load_cached_at(&yaml, &cache, future_now()).unwrap());

        let after = std::fs::read(&path).unwrap();
        let (after_header, _) = decode_cache(&after);
        assert!(!after_header.ends_with(':'));
        assert_eq!(
            before_header.rsplit_once(':').unwrap().0,
            after_header.rsplit_once(':').unwrap().0,
        );
        let body_of = |bytes: &[u8]| bytes[bytes.iter().position(|&b| b == b'\n').unwrap() + 1..].to_vec();
        assert_eq!(body_of(&before), body_of(&after));
    }

    #[cfg(unix)]
    #[test]
    fn same_content_with_new_stamp_reuses_cached_body_and_updates_stamp() {
        let dir = tempfile::tempdir().unwrap();
        let (yaml, cache) = cache_paths(&dir);
        yaml.write_with_content("original: {}\n").unwrap();
        let now = future_now();
        Manifest::load_cached_at(&yaml, &cache, now).unwrap();

        let path = cache.as_std_path_buf().unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let split = bytes.iter().position(|&b| b == b'\n').unwrap();
        let old_header = String::from_utf8(bytes[..split].to_vec()).unwrap();
        let (prefix, old_stamp) = old_header.rsplit_once(':').unwrap();
        assert!(!old_stamp.is_empty());
        // A different valid cached manifest proves the reused body wins over parsing the YAML.
        let cached = Manifest::load_from_string("cached: {}\n").unwrap();
        let mut tampered = format!("{prefix}:{old_stamp}\n").into_bytes();
        tampered.extend_from_slice(&Manifest::encode_cache(&cached));
        std::fs::write(&path, tampered).unwrap();

        replace_with_new_file(&yaml, "original: {}\n");

        assert_eq!(cached, Manifest::load_cached_at(&yaml, &cache, now).unwrap());
        let after = std::fs::read(&path).unwrap();
        let (new_header, stored) = decode_cache(&after);
        assert_eq!(cached, stored);
        assert_ne!(old_header, new_header);
        assert!(!new_header.ends_with(':'));
    }

    #[cfg(unix)]
    #[test]
    fn changed_size_or_replaced_file_after_recorded_stamp_reparses_yaml() {
        let now = future_now();

        let dir = tempfile::tempdir().unwrap();
        let (yaml, cache) = cache_paths(&dir);
        yaml.write_with_content("first: {}\n").unwrap();
        Manifest::load_cached_at(&yaml, &cache, now).unwrap();
        yaml.write_with_content("second: {}\n").unwrap();
        assert_eq!(
            Manifest::load_from_string("second: {}\n").unwrap(),
            Manifest::load_cached_at(&yaml, &cache, now).unwrap(),
        );

        let dir = tempfile::tempdir().unwrap();
        let (yaml, cache) = cache_paths(&dir);
        yaml.write_with_content("first: {}\n").unwrap();
        Manifest::load_cached_at(&yaml, &cache, now).unwrap();
        replace_with_new_file(&yaml, "other: {}\n");
        assert_eq!(
            Manifest::load_from_string("other: {}\n").unwrap(),
            Manifest::load_cached_at(&yaml, &cache, now).unwrap(),
        );
    }

    #[cfg(unix)]
    #[test]
    fn in_place_same_size_edit_after_recorded_stamp_reparses_yaml() {
        let dir = tempfile::tempdir().unwrap();
        let (yaml, cache) = cache_paths(&dir);
        yaml.write_with_content("first: {}\n").unwrap();
        let now = future_now();
        Manifest::load_cached_at(&yaml, &cache, now).unwrap();
        let old_time = filetime::FileTime::from_last_modification_time(&yaml.metadata().unwrap());
        std::thread::sleep(Duration::from_millis(50));
        yaml.write_with_content("other: {}\n").unwrap();
        filetime::set_file_mtime(yaml.as_std_path_buf().unwrap(), old_time).unwrap();

        assert_eq!(
            Manifest::load_from_string("other: {}\n").unwrap(),
            Manifest::load_cached_at(&yaml, &cache, now).unwrap(),
        );
    }

    #[test]
    fn cache_with_wrong_version_or_schema_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let (yaml, cache) = cache_paths(&dir);
        yaml.write_with_content("game: {}\n").unwrap();
        let expected = Manifest::load_from_string("game: {}\n").unwrap();
        let now = future_now();

        let cached = Manifest::load_from_string("cached: {}\n").unwrap();
        let valid_header = Manifest::cache_header(&Manifest::content_sha1(b"game: {}\n"), "stamp");
        let parts: Vec<&str> = valid_header.splitn(4, ':').collect();
        assert_eq!(4, parts.len());
        let body = Manifest::encode_cache(&cached);
        for bad_header in [
            format!("{}-wrong:{}:{}:stamp", parts[0], parts[1], parts[2]),
            format!("{}:{}-wrong:{}:stamp", parts[0], parts[1], parts[2]),
        ] {
            let mut bytes = format!("{bad_header}\n").into_bytes();
            bytes.extend_from_slice(&body);
            std::fs::write(cache.as_std_path_buf().unwrap(), &bytes).unwrap();

            assert_eq!(expected, Manifest::load_cached_at(&yaml, &cache, now).unwrap());
            let (header, _) = decode_cache(&std::fs::read(cache.as_std_path_buf().unwrap()).unwrap());
            assert!(header.starts_with(CACHE_PREFIX), "unexpected header: {header}");
        }
    }

    #[test]
    fn cache_round_trips_across_chunk_boundaries() {
        for count in [0usize, 1, 256, 257, 600] {
            let mut manifest = Manifest::default();
            for i in 0..count {
                let mut files = BTreeMap::new();
                files.insert(
                    format!("<home>/存档{i}.dat"),
                    GameFileEntry {
                        tags: btree_set![Tag::Save],
                        when: BTreeSet::new(),
                    },
                );
                manifest.0.insert(
                    format!("游戏{i}"),
                    Game {
                        alias: (i % 5 == 0).then(|| format!("别名{i}")),
                        files,
                        steam: SteamMetadata {
                            id: (i % 3 == 0).then_some(i as u32),
                        },
                        notes: if i % 7 == 0 {
                            vec![Note {
                                message: format!("笔记{i}"),
                                source: None,
                            }]
                        } else {
                            vec![]
                        },
                        ..Default::default()
                    },
                );
            }
            let body = Manifest::encode_cache(&manifest);
            assert_eq!(Some(manifest), Manifest::decode_cache(&body), "count {count}",);
        }
    }

    #[test]
    fn truncated_cache_body_is_rejected_at_every_byte() {
        let mut manifest = Manifest::default();
        for i in 0..3 {
            manifest.0.insert(
                format!("游戏{i}"),
                Game {
                    alias: (i == 1).then(|| s("别名")),
                    files: BTreeMap::from([(format!("<home>/存档{i}.dat"), GameFileEntry::default())]),
                    ..Default::default()
                },
            );
        }
        let body = Manifest::encode_cache(&manifest);
        for len in 0..body.len() {
            assert_eq!(None, Manifest::decode_cache(&body[..len]), "truncated to {len}");
        }
        assert_eq!(Some(manifest), Manifest::decode_cache(&body));
    }

    #[test]
    fn truncated_cache_file_at_every_byte_falls_back_to_yaml() {
        let dir = tempfile::tempdir().unwrap();
        let (yaml, cache) = cache_paths(&dir);
        let content = "game:\n  files:\n    <home>/save.dat: {}\nother: {}\n";
        yaml.write_with_content(content).unwrap();
        let expected = Manifest::load_from_string(content).unwrap();
        Manifest::load_cached_at(&yaml, &cache, SystemTime::now()).unwrap();
        let path = cache.as_std_path_buf().unwrap();
        let good = std::fs::read(&path).unwrap();
        for len in 0..good.len() {
            std::fs::write(&path, &good[..len]).unwrap();
            assert_eq!(
                expected,
                Manifest::load_cached_at(&yaml, &cache, SystemTime::now()).unwrap(),
                "truncated to {len}",
            );
        }
    }

    #[cfg(unix)]
    fn settled_cache(yaml: &StrictPath, cache: &StrictPath, content: &str) {
        yaml.write_with_content(content).unwrap();
        Manifest::load_cached_at(yaml, cache, future_now()).unwrap();
    }

    #[cfg(unix)]
    fn expected_with_extensions(content: &str, config: &Config) -> Manifest {
        let mut manifest = Manifest::load_from_string(content).unwrap();
        for game in manifest.0.values_mut() {
            game.sources.insert(Source::Primary);
        }
        manifest.with_extensions(config)
    }

    #[cfg(unix)]
    #[test]
    fn load_partial_matches_full_for_aliases_and_plain_names() {
        let dir = tempfile::tempdir().unwrap();
        let (yaml, cache) = cache_paths(&dir);
        let content = r#"
plain:
  files:
    <home>/plain.dat: {}
target:
  files:
    <home>/target.dat: {}
rev:
  alias: target
chain-mid:
  alias: target
chain-top:
  alias: chain-mid
cycle-a:
  alias: cycle-b
cycle-b:
  alias: cycle-a
broken:
  alias: missing
"#;
        settled_cache(&yaml, &cache, content);
        let config = Config::default();
        let full = expected_with_extensions(content, &config);
        for (requested, expected_names) in [
            ("plain", vec!["plain"]),
            ("target", vec!["target", "rev", "chain-mid", "chain-top"]),
            ("rev", vec!["target", "rev", "chain-mid", "chain-top"]),
            ("chain-top", vec!["target", "rev", "chain-mid", "chain-top"]),
            ("cycle-a", vec!["cycle-a", "cycle-b"]),
            ("broken", vec!["broken"]),
        ] {
            let (partial, _) = Manifest::load_partial_at(&yaml, &cache, &config, &[requested.to_string()]).unwrap();
            for name in expected_names {
                assert!(partial.0.contains_key(name), "{requested} missing {name}");
                assert_eq!(full.0.get(name), partial.0.get(name), "{requested}: {name}");
            }
            for (name, game) in &partial.0 {
                assert_eq!(full.0.get(name), Some(game), "{requested}: {name}");
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn load_partial_matches_full_with_custom_games_and_secondary_manifests() {
        use crate::resource::config::SecondaryManifestConfig;

        let dir = tempfile::tempdir().unwrap();
        let (yaml, cache) = cache_paths(&dir);
        let content = r#"
game:
  files:
    <home>/primary.dat: {}
over:
  files:
    <home>/old.dat: {}
keep:
  files:
    <home>/keep.dat: {}
"#;
        settled_cache(&yaml, &cache, content);

        let extend_path = StrictPath::from(dir.path().join("secondary-extend.yaml"));
        std::fs::write(
            extend_path.as_std_path_buf().unwrap(),
            r#"
game:
  files:
    <home>/secondary-extend.dat: {}
from-secondary:
  files:
    <home>/secondary-new.dat: {}
"#,
        )
        .unwrap();
        let override_path = StrictPath::from(dir.path().join("secondary-override.yaml"));
        std::fs::write(
            override_path.as_std_path_buf().unwrap(),
            r#"
over:
  files:
    <home>/secondary-override.dat: {}
override-new:
  files:
    <home>/override-new.dat: {}
"#,
        )
        .unwrap();

        let mut config = Config::default();
        config.manifest.secondary = vec![
            SecondaryManifestConfig::Local {
                path: extend_path,
                enable: true,
                integration: Integration::Extend,
            },
            SecondaryManifestConfig::Local {
                path: override_path,
                enable: true,
                integration: Integration::Override,
            },
        ];
        config.custom_games = vec![
            CustomGame {
                name: s("game"),
                integration: Integration::Extend,
                alias: Some(s("renamed")),
                files: vec![s("<home>/custom-extend.dat")],
                ..Default::default()
            },
            CustomGame {
                name: s("over"),
                integration: Integration::Override,
                alias: Some(s("over-custom-alias")),
                files: vec![s("<home>/custom-override.dat")],
                ..Default::default()
            },
            CustomGame {
                name: s("custom-new"),
                files: vec![s("<home>/custom-new.dat")],
                ..Default::default()
            },
            CustomGame {
                name: s("ignored"),
                ignore: true,
                files: vec![s("<home>/ignored.dat")],
                ..Default::default()
            },
        ];

        let full = expected_with_extensions(content, &config);
        let (partial, _) = Manifest::load_partial_at(&yaml, &cache, &config, &[s("keep"), s("game")]).unwrap();

        for name in ["game", "over", "keep", "from-secondary", "override-new", "custom-new"] {
            assert!(partial.0.contains_key(name), "missing {name}");
            assert_eq!(full.0.get(name), partial.0.get(name), "{name}");
        }
        assert!(!partial.0.contains_key("ignored"));
        for (name, game) in &partial.0 {
            assert_eq!(full.0.get(name), Some(game), "{name}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn load_partial_rejects_stale_empty_and_disabled() {
        let dir = tempfile::tempdir().unwrap();
        let (yaml, cache) = cache_paths(&dir);
        let content = "game:\n  files:\n    <home>/save.dat: {}\n";
        let config = Config::default();
        let names = vec![s("game")];
        settled_cache(&yaml, &cache, content);
        assert!(Manifest::load_partial_at(&yaml, &cache, &config, &names).is_some());

        let mut disabled = Config::default();
        disabled.manifest.enable = false;
        assert!(Manifest::load_partial_at(&yaml, &cache, &disabled, &names).is_none());
        assert!(Manifest::load_partial_at(&yaml, &cache, &config, &[]).is_none());

        yaml.write_with_content("other: {}\n").unwrap();
        assert!(Manifest::load_partial_at(&yaml, &cache, &config, &names).is_none());

        settled_cache(&yaml, &cache, content);
        let path = cache.as_std_path_buf().unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let split = bytes.iter().position(|&b| b == b'\n').unwrap();
        let header = String::from_utf8(bytes[..split].to_vec()).unwrap();
        let (prefix, _) = header.rsplit_once(':').unwrap();
        let mut empty_stamp = format!("{prefix}:\n").into_bytes();
        empty_stamp.extend_from_slice(&bytes[split + 1..]);
        std::fs::write(&path, empty_stamp).unwrap();
        assert!(Manifest::load_partial_at(&yaml, &cache, &config, &names).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn load_partial_rejects_every_cache_truncation() {
        let dir = tempfile::tempdir().unwrap();
        let (yaml, cache) = cache_paths(&dir);
        let content = "game:\n  files:\n    <home>/save.dat: {}\nother: {}\n";
        settled_cache(&yaml, &cache, content);
        let config = Config::default();
        let names = vec![s("game")];
        assert!(Manifest::load_partial_at(&yaml, &cache, &config, &names).is_some());

        let path = cache.as_std_path_buf().unwrap();
        let good = std::fs::read(&path).unwrap();
        for len in 0..good.len() {
            std::fs::write(&path, &good[..len]).unwrap();
            assert!(
                Manifest::load_partial_at(&yaml, &cache, &config, &names).is_none(),
                "truncated to {len}",
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn load_partial_matches_full_across_chunk_boundaries() {
        let dir = tempfile::tempdir().unwrap();
        let (yaml, cache) = cache_paths(&dir);
        let mut content = String::new();
        for i in 0..700 {
            content.push_str(&format!("game-{i:03}:\n  files:\n    <home>/save{i:03}.dat: {{}}\n"));
        }
        settled_cache(&yaml, &cache, &content);
        let config = Config::default();
        let full = expected_with_extensions(&content, &config);
        let positions = [0usize, 255, 256, 511, 512, 699];
        for pos in positions {
            let name = format!("game-{pos:03}");
            assert!(full.0.contains_key(&name));
            let (partial, _) = Manifest::load_partial_at(&yaml, &cache, &config, &[name.clone()]).unwrap();
            assert_eq!(full.0.get(&name), partial.0.get(&name), "{name}");
        }
        let names: Vec<String> = positions.iter().map(|pos| format!("game-{pos:03}")).collect();
        let (partial, _) = Manifest::load_partial_at(&yaml, &cache, &config, &names).unwrap();
        for name in &names {
            assert_eq!(full.0.get(name), partial.0.get(name), "{name}");
        }
    }

    #[test]
    fn decode_cache_rejects_unsorted_and_duplicate_titles() {
        for (titles, title_ends) in [("ba", vec![1u32, 2]), ("aa", vec![1u32, 2])] {
            let chunk_bytes = bitcode::encode(&vec![Game::default(), Game::default()]);
            let index = CacheIndex {
                titles,
                title_ends,
                aliases: vec![],
                chunk_ends: vec![chunk_bytes.len() as u32],
            };
            let index = bitcode::encode(&index);
            let mut bytes = Vec::new();
            bytes.extend_from_slice(&(index.len() as u32).to_le_bytes());
            bytes.extend_from_slice(&index);
            bytes.extend_from_slice(&chunk_bytes);
            assert_eq!(None, Manifest::decode_cache(&bytes), "titles {titles}");
        }
    }

    #[test]
    fn blank_title_round_trips() {
        let mut manifest = Manifest(btree_map! {
            s(""): Game {
                files: btree_map! { s("<home>/blank.dat"): GameFileEntry::default() },
                ..Default::default()
            },
        });
        for i in 0..256 {
            manifest.0.insert(format!("game-{i:03}"), Game::default());
        }
        let body = Manifest::encode_cache(&manifest);
        assert_eq!(Some(manifest), Manifest::decode_cache(&body));
    }

    #[cfg(unix)]
    #[test]
    fn load_full_reads_open_cache_after_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let (yaml, cache) = cache_paths(&dir);
        let content = "game:\n  files:\n    <home>/save.dat: {}\nother: {}\n";
        settled_cache(&yaml, &cache, content);
        let config = Config::default();
        let (partial, snapshot) = Manifest::load_partial_at(&yaml, &cache, &config, &[s("game")]).unwrap();
        assert_eq!(partial.0.len(), 1);

        let replacement = Manifest::load_from_string("replacement: {}\n").unwrap();
        Manifest::save_cache(
            &cache,
            "0.0.0:0000000000000000:replaced:replaced",
            &Manifest::encode_cache(&replacement),
        )
        .unwrap();
        yaml.write_with_content("replacement: {}\n").unwrap();

        let expected = expected_with_extensions(content, &config);
        assert_eq!(Some(expected), snapshot.load_full(&config));
    }

    #[cfg(unix)]
    #[test]
    fn load_full_rejects_damaged_unrequested_chunk() {
        let dir = tempfile::tempdir().unwrap();
        let (yaml, cache) = cache_paths(&dir);
        let mut content = String::new();
        for i in 0..300 {
            content.push_str(&format!("game-{i:03}:\n  files:\n    <home>/save{i:03}.dat: {{}}\n"));
        }
        settled_cache(&yaml, &cache, &content);

        let good = std::fs::read(cache.as_std_path_buf().unwrap()).unwrap();
        let split = good.iter().position(|&b| b == b'\n').unwrap();
        let header = String::from_utf8(good[..split].to_vec()).unwrap();
        let mut body = good[split + 1..].to_vec();
        let index_len = u32::from_le_bytes(body[..4].try_into().unwrap()) as usize;
        let chunks_start = 4 + index_len;
        let first_chunk_end = {
            let index: CacheIndex<'_> = bitcode::decode(&body[4..chunks_start]).unwrap();
            index.chunk_ends[0] as usize
        };
        assert!(chunks_start + first_chunk_end < body.len());
        body[chunks_start + first_chunk_end..].fill(0);
        Manifest::save_cache(&cache, &header, &body).unwrap();

        let config = Config::default();
        let (partial, snapshot) = Manifest::load_partial_at(&yaml, &cache, &config, &[s("game-000")]).unwrap();
        assert!(partial.0.contains_key("game-000"));
        assert_eq!(None, snapshot.load_full(&config));
    }

    #[cfg(unix)]
    #[test]
    fn load_partial_follows_alias_chain_through_custom_and_secondary() {
        use crate::resource::config::SecondaryManifestConfig;

        let dir = tempfile::tempdir().unwrap();
        let (yaml, cache) = cache_paths(&dir);
        let content = r#"
seed:
  alias: custom-mid
target:
  files:
    <home>/target.dat: {}
"#;
        settled_cache(&yaml, &cache, content);

        let secondary_path = StrictPath::from(dir.path().join("secondary.yaml"));
        std::fs::write(
            secondary_path.as_std_path_buf().unwrap(),
            "secondary-mid:\n  alias: target\n",
        )
        .unwrap();
        let mut config = Config::default();
        config.manifest.secondary = vec![SecondaryManifestConfig::Local {
            path: secondary_path,
            enable: true,
            integration: Integration::Extend,
        }];
        config.custom_games = vec![CustomGame {
            name: s("custom-mid"),
            alias: Some(s("secondary-mid")),
            files: vec![s("<home>/custom.dat")],
            ..Default::default()
        }];

        let full = expected_with_extensions(content, &config);
        let (partial, _) = Manifest::load_partial_at(&yaml, &cache, &config, &[s("seed")]).unwrap();
        for name in ["seed", "target", "custom-mid", "secondary-mid"] {
            assert!(partial.0.contains_key(name), "missing {name}");
            assert_eq!(full.0.get(name), partial.0.get(name), "{name}");
        }
        for (name, game) in &partial.0 {
            assert_eq!(full.0.get(name), Some(game), "{name}");
        }
    }

    #[test]
    fn load_cached_returns_empty_manifest_when_file_missing() {
        let dir = tempfile::tempdir().unwrap();
        let (yaml, cache) = cache_paths(&dir);

        assert_eq!(Manifest::default(), Manifest::load_cached(&yaml, &cache).unwrap());
        assert!(!cache.exists());
    }

    #[test]
    fn normalize_relative_paths_rewrites_files_and_launch_entries() {
        let mut game = Game {
            files: btree_map! {
                s("./a.sav"): GameFileEntry::default(),
                s(r".\b.sav"): GameFileEntry::default(),
                s("../c.sav"): GameFileEntry::default(),
                s(r"..\d.sav"): GameFileEntry::default(),
                s("<home>/e.sav"): GameFileEntry::default(),
            },
            launch: btree_map! {
                s("./bin/game"): vec![],
                s(r".\bin\game.exe"): vec![],
                s("../launcher"): vec![],
                s(r"..\launcher.exe"): vec![],
                s("/abs/game"): vec![],
            },
            ..Default::default()
        };

        game.normalize_relative_paths();

        assert_eq!(
            btree_map! {
                s("<base>/a.sav"): GameFileEntry::default(),
                s("<base>/b.sav"): GameFileEntry::default(),
                s("<base>/../c.sav"): GameFileEntry::default(),
                s("<base>/../d.sav"): GameFileEntry::default(),
                s("<home>/e.sav"): GameFileEntry::default(),
            },
            game.files,
        );
        assert_eq!(
            btree_map! {
                s("<base>/bin/game"): vec![],
                s(r"<base>/bin\game.exe"): vec![],
                s("<base>/../launcher"): vec![],
                s("<base>/../launcher.exe"): vec![],
                s("/abs/game"): vec![],
            },
            game.launch,
        );
    }

    #[test]
    fn os_from_str_maps_known_and_unknown_values() {
        assert_eq!(Os::Windows, Os::from("windows"));
        assert_eq!(Os::Windows, Os::from("Windows"));
        assert_eq!(Os::Linux, Os::from("linux"));
        assert_eq!(Os::Linux, Os::from("LINUX"));
        assert_eq!(Os::Mac, Os::from("mac"));
        assert_eq!(Os::Mac, Os::from("MacOS"));
        assert_eq!(Os::Mac, Os::from("macos"));
        assert_eq!(Os::Other, Os::from("freebsd"));
        assert_eq!(Os::Other, Os::from(""));
    }
}
