//! The binary `.dat` tables the game names by file: the cache loader's
//! `*_cache_y.dat`, `metadata.dat` and `audioworldsectorsinfo.dat`.

use std::path::Path;

use or_io::gta5::data::audio_world_sectors::AudioWorldSectors;
use or_io::gta5::data::cache_loader::CacheFile;
use or_io::gta5::data::social_club_metadata::SocialClubMetadata;
use or_io::gta5::data::world_dat::WorldDat;

/// One of the tables, as its file name says.
#[derive(Debug, Clone, PartialEq)]
pub enum DatTable {
    CacheFile(CacheFile),
    SocialClubMetadata(SocialClubMetadata),
    AudioWorldSectors(AudioWorldSectors),
}

impl DatTable {
    /// Reads `data` as the table `path`'s file name names.
    pub fn open(path: &Path, data: &[u8]) -> Result<Self, String> {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let table = match WorldDat::of_name(name) {
            Some(WorldDat::CacheFile) => CacheFile::from_bytes(data).map(Self::CacheFile),
            Some(WorldDat::SocialClubMetadata) => {
                SocialClubMetadata::from_bytes(data).map(Self::SocialClubMetadata)
            }
            Some(WorldDat::AudioWorldSectors) => {
                AudioWorldSectors::from_bytes(data).map(Self::AudioWorldSectors)
            }
            _ => {
                return Err(format!(
                    "{name} is not a *_cache_y.dat, metadata.dat or audioworldsectorsinfo.dat"
                ));
            }
        };
        table.map_err(|e| format!("Parse error: {e}"))
    }

    pub fn save(&self) -> Result<Vec<u8>, String> {
        match self {
            Self::CacheFile(cache) => cache.to_bytes(),
            Self::SocialClubMetadata(metadata) => metadata.to_bytes(),
            Self::AudioWorldSectors(grid) => grid.to_bytes(),
        }
        .map_err(|e| e.to_string())
    }

    pub fn held_bytes(&self) -> usize {
        match self {
            Self::CacheFile(cache) => {
                std::mem::size_of_val(cache.file_dates.as_slice())
                    + std::mem::size_of_val(cache.map_data_store.as_slice())
                    + std::mem::size_of_val(cache.interior_proxies.as_slice())
                    + std::mem::size_of_val(cache.bounds_store.as_slice())
            }
            Self::SocialClubMetadata(metadata) => metadata.body.len(),
            Self::AudioWorldSectors(grid) => std::mem::size_of_val(grid.sectors.as_slice()),
        }
    }
}
