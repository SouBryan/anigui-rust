//! Listagem fixa do modo `--demo`.

use crate::cloud::{DirectoryListing, FileInfo};

/// Pasta de mentira do modo `--demo`.
pub(crate) fn demo_listing() -> DirectoryListing {
    let entry = |name: &str, date: &str| FileInfo {
        name: name.to_owned(),
        is_directory: true,
        size: 0,
        modified: date.to_owned(),
        extension: None,
    };
    DirectoryListing {
        path: String::new(),
        parent: None,
        files: vec![
            entry("[#Temp]", "2026-09-15T20:35:28"),
            entry("AniGUI (Downloader Oficial)", "2026-10-13T20:09:42"),
            entry("Animes", "2026-11-16T10:00:00"),
            entry("Desenhos", "2026-05-25T10:00:00"),
            entry("Doramas", "2026-04-28T10:00:00"),
            entry("Mangás", "2026-10-12T10:00:00"),
            entry("OSTs", "2026-07-21T10:00:00"),
        ],
    }
}
