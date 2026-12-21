//! The Files view's **Network** chip: connecting to file servers without remembering how.
//!
//! The page is a grid of tiles in up to four sections, each with the icon theme's server icons:
//!
//! - **Connect**: the address being typed (`smb://nas/media`), ready for Enter;
//! - **Connected**: the locations gvfs has mounted now (here or in the file manager);
//! - **Recent servers**: addresses connected to from here before;
//! - **New connection**: one tile per protocol (Samba, SSH, FTP, NFS, AppleTalk, WebDAV); it
//!   puts `smb://` in the field, and the hint under the grid says what to type after it.
//!
//! Typing narrows the tiles. Connecting itself, and browsing what was connected, is in `folders`.

use super::launcher_view::LauncherView;
use super::scope::Quick;
use crate::support::network;
use aujar_config::icon_theme;
use aujar_ipc::SearchHit;
use std::{ops::Range, path::Path};

/// The `file_kind` of the Network chip (see `chips::FILE_KINDS`).
pub const NETWORK_KIND: &str = "network";

/// New-connection tiles: `net:new:<scheme>://`; Enter puts the prefix in the field.
const NEW_PREFIX: &str = "net:new:";

/// Recent servers shown at most.
const RECENT_MAX: usize = 10;

/// The short name on a protocol's tile.
fn tile_name(scheme: &str) -> &'static str {
    match scheme {
        "smb" => "Samba",
        "sftp" | "ssh" => "SSH",
        "ftp" | "ftps" => "FTP",
        "nfs" => "NFS",
        "afp" => "AppleTalk",
        "dav" | "davs" => "WebDAV",
        _ => "Server",
    }
}

/// `smb://nas/media` without its scheme, for a tile's title.
fn without_scheme(address: &str) -> &str {
    address
        .split_once("://")
        .map_or(address, |(_, rest)| rest)
        .trim_end_matches('/')
}

fn scheme(address: &str) -> &str {
    address.split_once("://").map_or("", |(scheme, _)| scheme)
}

fn server_icon(scheme: &str) -> Option<String> {
    let [specific, remote, server] = icon_theme::server_icon_names(scheme);

    icon_theme::place_icon(&[specific, remote, server])
}

fn tile(id: String, title: String, caption: String, kind: &str, score: u32) -> SearchHit {
    SearchHit {
        id,
        title,
        subtitle: None,
        kind: kind.to_owned(),
        score,
        icon: None,
        detail: Some(format!("caption:{caption}")),
        weather: None,
        quote: None,
    }
}

/// The prefix a new-connection tile puts in the field (`smb://`).
pub fn new_connection_prefix(hit: &SearchHit) -> Option<&str> {
    hit.id.strip_prefix(NEW_PREFIX)
}

/// `smb://` typed with no server after it yet: the protocol's name, for the hint.
fn incomplete_address(text: &str) -> Option<&'static str> {
    let (scheme, rest) = text.split_once("://")?;

    rest.is_empty()
        .then(|| {
            network::PROTOCOLS
                .iter()
                .find(|(known, _)| *known == scheme)
        })
        .flatten()
        .map(|(_, name)| *name)
}

impl LauncherView {
    /// The Network chip of the Files view is on (and no folder is being browsed).
    pub fn on_network_page(&self) -> bool {
        self.scope == Some(Quick::Files)
            && self.file_kind == Some(NETWORK_KIND)
            && self.folder.is_none()
    }

    /// Whether `hits` are the network page's tiles.
    pub fn is_network_grid(&self, hits: &[SearchHit]) -> bool {
        self.on_network_page() && !hits.is_empty() && !super::grid::apps_as_list()
    }

    /// The page's tiles for what is typed, in section order (the scores keep it through the
    /// launcher's sort), and the hint shown under them, if any.
    pub fn network_page_hits(&self) -> (Vec<SearchHit>, Option<String>) {
        let text = self.query.trim();
        let lower = text.to_lowercase();
        let matches = |words: &[&str]| {
            lower.is_empty()
                || words
                    .iter()
                    .any(|word| word.to_lowercase().contains(&lower))
        };
        let mut hits = Vec::new();
        let typed = network::server_address(text).map(|(address, _)| address);

        if let Some(address) = &typed {
            let mut hit = tile(
                network::connect_hit(address, "").id,
                without_scheme(address).to_owned(),
                format!("Connect \u{b7} {}", tile_name(scheme(address))),
                "network",
                4_000,
            );

            hit.icon = server_icon(scheme(address));
            hits.push(hit);
        }

        // Connected now: browsed with Enter, like any folder.
        let mounts = network::mounts_dir();

        for (order, path) in network::connected().iter().enumerate() {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let title = super::folders::folder_label(path);
            let protocol = network::scheme_of(&name).unwrap_or_default();

            if !matches(&[&title, protocol]) {
                continue;
            }

            let mut hit = tile(
                format!("files:open:{}", path.display()),
                title,
                tile_name(protocol).to_owned(),
                "folder",
                3_000 - order as u32,
            );

            hit.icon = icon_theme::folder_icon(path, mounts.as_deref());
            hits.push(hit);
        }

        // Connected to from here before, most recent first.
        let mut recent: Vec<_> = self
            .history
            .entries
            .iter()
            .filter_map(|entry| Some((entry.id.strip_prefix("net:connect:")?, entry.last_used)))
            .filter(|(address, _)| typed.as_deref() != Some(*address))
            .filter(|(address, _)| matches(&[address]))
            .collect();

        recent.sort_by_key(|(_, used)| std::cmp::Reverse(*used));

        for (order, (address, _)) in recent.into_iter().take(RECENT_MAX).enumerate() {
            let mut hit = tile(
                format!("net:connect:{address}"),
                without_scheme(address).to_owned(),
                tile_name(scheme(address)).to_owned(),
                "network",
                2_000 - order as u32,
            );

            hit.icon = server_icon(scheme(address));
            hits.push(hit);
        }

        // A new connection: the protocols, until an address is being typed.
        if typed.is_none() {
            for (order, scheme) in network::OFFERED.iter().enumerate() {
                let prefix = format!("{scheme}://");

                if !matches(&[tile_name(scheme), network::protocol_name(scheme), &prefix])
                    && !prefix.starts_with(&lower)
                {
                    continue;
                }

                let mut hit = tile(
                    format!("{NEW_PREFIX}{prefix}"),
                    tile_name(scheme).to_owned(),
                    prefix,
                    "network",
                    1_000 - order as u32,
                );

                hit.icon = server_icon(scheme);
                hits.push(hit);
            }
        }

        let hint = if let Some(name) = incomplete_address(&lower) {
            Some(format!(
                "{name}: type the server after {lower}, e.g. {lower}nas/share, then Enter"
            ))
        } else if typed.is_none() && !lower.is_empty() && hits.is_empty() {
            Some("Type a server address such as smb://nas/share or sftp://user@host".to_owned())
        } else if lower.is_empty() && hits.iter().all(|hit| hit.id.starts_with(NEW_PREFIX)) {
            Some(
                "Pick a protocol, or type an address such as smb://nas/share \u{2014} \
                 a server that wants a password asks for it in the file manager"
                    .to_owned(),
            )
        } else {
            None
        };

        (hits, hint)
    }

    /// The network page's sections over the results: their titles and ranges.
    pub fn network_sections(&self) -> Vec<(&'static str, Range<usize>)> {
        let section = |hit: &SearchHit| match hit.score {
            4_000.. => "Connect",
            3_000.. => "Connected",
            2_000.. => "Recent servers",
            _ => "New connection",
        };
        let mut sections: Vec<(&'static str, Range<usize>)> = Vec::new();

        for (index, hit) in self.results.iter().enumerate() {
            let title = section(hit);

            match sections.last_mut() {
                Some((last, range)) if *last == title => range.end = index + 1,
                _ => sections.push((title, index..index + 1)),
            }
        }

        sections
    }

    /// Lengths of the page's sections, for where each tile sits among the list's children.
    pub fn network_section_lengths(&self, hits: &[SearchHit]) -> Vec<usize> {
        let mut lengths: Vec<usize> = Vec::new();
        let mut last = None;

        for hit in hits {
            let band = hit.score / 1_000;

            if last == Some(band) {
                if let Some(length) = lengths.last_mut() {
                    *length += 1;
                }
            } else {
                lengths.push(1);
                last = Some(band);
            }
        }

        lengths
    }

    /// Remember a server that connected, for the page's "Recent servers".
    pub fn remember_server(&mut self, address: &str) {
        self.history.record(
            &format!("net:connect:{address}"),
            &format!("Connect to {address}"),
            Some(network::protocol_name(scheme(address))),
            "network",
            None,
        );

        let _ = self.history.save();
    }

    /// Backspace in a connected location: back to the network page rather than gvfs's folder
    /// of all locations.
    pub fn leave_location(&mut self, folder: &Path) -> bool {
        if !network::is_location(folder) {
            return false;
        }

        self.folder = None;
        self.file_kind = Some(NETWORK_KIND);
        self.reselect = Some(format!("files:open:{}", folder.display()));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_are_named_for_people() {
        assert_eq!(tile_name("smb"), "Samba");
        assert_eq!(tile_name("ssh"), "SSH");
        assert_eq!(without_scheme("smb://nas/media/"), "nas/media");
        assert_eq!(scheme("sftp://pi"), "sftp");
    }

    #[test]
    fn a_bare_prefix_asks_for_the_server() {
        assert_eq!(incomplete_address("smb://"), Some("Samba"));
        assert_eq!(incomplete_address("smb://nas"), None);
        assert_eq!(incomplete_address("gopher://"), None);
    }

    #[test]
    fn new_connection_tiles_carry_their_prefix() {
        let hit = tile(
            format!("{NEW_PREFIX}nfs://"),
            "NFS".into(),
            "nfs://".into(),
            "network",
            1,
        );

        assert_eq!(new_connection_prefix(&hit), Some("nfs://"));
        assert_eq!(crate::support::files::tile_caption(&hit), Some("nfs://"));
    }
}
