// Frozen oracle copy of `parse_paths` from commit 188d9d5 (src/scan.rs, lines 125-554).
// Used only by tests to verify that optimized behavior stays byte-for-byte identical.

use std::{
    collections::{BTreeSet, HashSet},
    sync::LazyLock,
};

use regex::Regex;

use crate::{
    path::{CommonPath, StrictPath},
    prelude::SKIP,
    resource::{
        config::{Root, root},
        manifest::{Game, GameFileConstraint, GameFileEntry, IdSet, Os, Store, Tag, placeholder},
    },
    scan::steam::{self, SteamShortcut},
};

fn check_windows_path(path: &str) -> &str {
    match Os::HOST {
        Os::Windows => path,
        _ => SKIP,
    }
}

fn check_nonwindows_path(path: &str) -> &str {
    match Os::HOST {
        Os::Windows => SKIP,
        _ => path,
    }
}

/// Returns paths to check and whether they require case-sensitive matching.
fn old_parse_paths(
    path: &str,
    data: &GameFileEntry,
    root: &Root,
    install_dir: Option<impl AsRef<str>>,
    full_install_dir: Option<&StrictPath>,
    ids: &IdSet,
    manifest_dir: &StrictPath,
    steam_shortcut: Option<&SteamShortcut>,
    platform: Os,
) -> HashSet<(StrictPath, bool)> {
    use crate::resource::manifest::placeholder as p;

    const DRIVE_C: &str = "C:";

    let mut paths = HashSet::new();

    macro_rules! add_path {
        ($path:expr) => {
            paths.insert(($path, platform.is_case_sensitive()))
        };
    }
    macro_rules! add_path_insensitive {
        ($path:expr) => {
            paths.insert(($path, false))
        };
    }

    // Since STORE_USER_ID becomes `*`, we don't want to end up with an invalid `**`.
    let path = path
        .replace(&format!("*{}", p::STORE_USER_ID), p::STORE_USER_ID)
        .replace(&format!("{}*", p::STORE_USER_ID), p::STORE_USER_ID);

    let install_dir = install_dir
        .map(|x| globset::escape(x.as_ref()))
        .unwrap_or(SKIP.to_string());
    let full_install_dir = full_install_dir
        .map(|x| x.globbable())
        .unwrap_or_else(|| SKIP.to_string());

    let root_globbable = if root.is_game_specific() {
        // Pre-expansion, so still needs globbing
        root.path().render().replace(p::GAME, &install_dir)
    } else {
        // Post-expansion, so no need for further globbing
        root.path().globbable()
    };
    let manifest_dir_globbable = manifest_dir.globbable();

    let data_dir = CommonPath::Data.get_globbable().unwrap_or(SKIP);
    let data_local_dir = CommonPath::DataLocal.get_globbable().unwrap_or(SKIP);
    let data_local_low_dir = CommonPath::DataLocalLow.get_globbable().unwrap_or(SKIP);
    let config_dir = CommonPath::Config.get_globbable().unwrap_or(SKIP);
    let home = CommonPath::Home.get_globbable().unwrap_or(SKIP);
    let document_dir = CommonPath::Document.get_globbable().unwrap_or(SKIP);
    let public_dir = CommonPath::Public.get_globbable().unwrap_or(SKIP);
    let saved_games_dir = CommonPath::SavedGames.get_globbable();

    add_path!(
        path.replace(p::ROOT, &root_globbable)
            .replace(p::GAME, &install_dir)
            .replace(p::BASE, &full_install_dir)
            .replace(p::HOME, home)
            .replace(p::STORE_USER_ID, "*")
            .replace(p::OS_USER_NAME, &crate::prelude::OS_USERNAME)
            .replace(p::WIN_APP_DATA, check_windows_path(data_dir))
            .replace(p::WIN_LOCAL_APP_DATA, check_windows_path(data_local_dir))
            .replace(p::WIN_LOCAL_APP_DATA_LOW, check_windows_path(data_local_low_dir))
            .replace(p::WIN_DOCUMENTS, check_windows_path(document_dir))
            .replace(p::WIN_PUBLIC, check_windows_path(public_dir))
            .replace(p::WIN_PROGRAM_DATA, check_windows_path("C:/ProgramData"))
            .replace(p::WIN_DIR, check_windows_path("C:/Windows"))
            .replace(p::XDG_DATA, check_nonwindows_path(data_dir))
            .replace(p::XDG_CONFIG, check_nonwindows_path(config_dir))
    );

    match root.store() {
        Store::Faugus => {
            if Os::HOST == Os::Linux && root_globbable.ends_with(root::Faugus::FLATPAK_SUFFIX) {
                // Faugus is installed via Flatpak.
                add_path!(
                    path.replace(
                        p::XDG_DATA,
                        check_nonwindows_path(&format!("{}/../../data", root_globbable)),
                    )
                    .replace(
                        p::XDG_CONFIG,
                        check_nonwindows_path(&format!("{}/../../config", root_globbable)),
                    )
                    .replace(p::STORE_USER_ID, "*")
                    .replace(p::OS_USER_NAME, &crate::prelude::OS_USERNAME)
                );
            }
        }
        Store::Gog => {
            if Os::HOST == Os::Linux {
                add_path!(
                    path.replace(p::GAME, &format!("{install_dir}/game"))
                        .replace(p::BASE, &format!("{}/{}/game", root_globbable, install_dir))
                );
            }
        }
        Store::Heroic => {
            if Os::HOST == Os::Linux && root_globbable.ends_with(root::Heroic::FLATPAK_SUFFIX) {
                // Heroic is installed via Flatpak.
                add_path!(
                    path.replace(
                        p::XDG_DATA,
                        check_nonwindows_path(&format!("{}/../../data", root_globbable)),
                    )
                    .replace(
                        p::XDG_CONFIG,
                        check_nonwindows_path(&format!("{}/../../config", root_globbable)),
                    )
                    .replace(p::STORE_USER_ID, "*")
                    .replace(p::OS_USER_NAME, &crate::prelude::OS_USERNAME)
                );
            }
        }
        Store::Lutris => {
            if Os::HOST == Os::Linux
                && (root_globbable.ends_with(root::Lutris::FLATPAK_SUFFIX_DATA)
                    || root_globbable.ends_with(root::Lutris::FLATPAK_SUFFIX_CONFIG))
            {
                // Lutris is installed via Flatpak.
                add_path!(
                    path.replace(
                        p::XDG_DATA,
                        check_nonwindows_path(&format!("{}/../../data", root_globbable)),
                    )
                    .replace(
                        p::XDG_CONFIG,
                        check_nonwindows_path(&format!("{}/../../config", root_globbable)),
                    )
                    .replace(p::STORE_USER_ID, "*")
                    .replace(p::OS_USER_NAME, &crate::prelude::OS_USERNAME)
                );
            }
        }
        Store::Steam => {
            if let Some(steam_shortcut) = steam_shortcut
                && let Some(start_dir) = &steam_shortcut.start_dir
                && let Ok(start_dir) = start_dir.interpret()
            {
                add_path!(path.replace(p::BASE, &start_dir));
            }

            if Os::HOST == Os::Linux {
                if root_globbable.ends_with(root::Steam::FLATPAK_SUFFIX) {
                    // Steam is installed via Flatpak.
                    add_path!(
                        path.replace(p::STORE_USER_ID, "*")
                            .replace(p::OS_USER_NAME, &crate::prelude::OS_USERNAME)
                            .replace(p::XDG_DATA, &format!("{}../../.local/share", root_globbable))
                            .replace(p::XDG_CONFIG, &format!("{}../../.config", root_globbable))
                    );
                }

                for id in ids.steam(steam_shortcut.map(|x| x.id)) {
                    let prefix = format!("{}/{}/drive_c", root_globbable, steam::compatdata_subpath(id));
                    let path2 = path
                        .replace(DRIVE_C, &prefix)
                        .replace(p::ROOT, &root_globbable)
                        .replace(p::GAME, &install_dir)
                        .replace(p::BASE, &full_install_dir)
                        .replace(p::HOME, &format!("{prefix}/users/steamuser"))
                        .replace(p::STORE_USER_ID, "*")
                        .replace(p::OS_USER_NAME, "steamuser")
                        .replace(p::WIN_PUBLIC, &format!("{prefix}/users/Public"))
                        .replace(p::WIN_PROGRAM_DATA, &format!("{prefix}/ProgramData"))
                        .replace(p::WIN_DIR, &format!("{prefix}/windows"))
                        .replace(p::XDG_DATA, check_nonwindows_path(data_dir))
                        .replace(p::XDG_CONFIG, check_nonwindows_path(config_dir));
                    add_path_insensitive!(
                        path2
                            .replace(p::WIN_DOCUMENTS, &format!("{prefix}/users/steamuser/Documents"))
                            .replace(p::WIN_APP_DATA, &format!("{prefix}/users/steamuser/AppData/Roaming"))
                            .replace(
                                p::WIN_LOCAL_APP_DATA,
                                &format!("{prefix}/users/steamuser/AppData/Local")
                            )
                            .replace(
                                p::WIN_LOCAL_APP_DATA_LOW,
                                &format!("{prefix}/users/steamuser/AppData/LocalLow")
                            )
                    );
                    add_path_insensitive!(
                        path2
                            .replace(p::WIN_DOCUMENTS, &format!("{prefix}/users/steamuser/My Documents"))
                            .replace(p::WIN_APP_DATA, &format!("{prefix}/users/steamuser/Application Data"))
                            .replace(
                                p::WIN_LOCAL_APP_DATA,
                                &format!("{prefix}/users/steamuser/Local Settings/Application Data"),
                            )
                    );

                    if data.when.iter().any(|x| x.store == Some(Store::Uplay)) {
                        let ubisoft = format!("{prefix}/Program Files (x86)/Ubisoft/Ubisoft Game Launcher");
                        add_path!(
                            path.replace(DRIVE_C, &prefix)
                                .replace(p::ROOT, &ubisoft)
                                .replace(p::GAME, &install_dir)
                                .replace(p::BASE, &format!("{}/{}", ubisoft, install_dir))
                                .replace(p::STORE_USER_ID, "*")
                                .replace(p::OS_USER_NAME, "steamuser")
                        );
                    }
                }
            }
        }
        Store::OtherHome => {
            add_path!(
                path.replace(p::ROOT, &root_globbable)
                    .replace(p::GAME, &install_dir)
                    .replace(p::BASE, &format!("{}/{}", root_globbable, install_dir))
                    .replace(p::STORE_USER_ID, "*")
                    .replace(p::OS_USER_NAME, &crate::prelude::OS_USERNAME)
                    .replace(p::WIN_APP_DATA, check_windows_path("<home>/AppData/Roaming"))
                    .replace(p::WIN_LOCAL_APP_DATA, check_windows_path("<home>/AppData/Local"))
                    .replace(p::WIN_LOCAL_APP_DATA_LOW, check_windows_path("<home>/AppData/LocalLow"))
                    .replace(p::WIN_DOCUMENTS, check_windows_path("<home>/Documents"))
                    .replace(p::WIN_PUBLIC, check_windows_path(public_dir))
                    .replace(p::WIN_PROGRAM_DATA, check_windows_path("C:/ProgramData"))
                    .replace(p::WIN_DIR, check_windows_path("C:/Windows"))
                    .replace(p::XDG_DATA, check_nonwindows_path("<home>/.local/share"))
                    .replace(p::XDG_CONFIG, check_nonwindows_path("<home>/.config"))
                    .replace(p::HOME, &root_globbable)
            );
        }
        Store::OtherWine => {
            let prefix = format!("{}/drive_*", root_globbable);
            let path2 = path
                .replace(p::ROOT, &root_globbable)
                .replace(p::GAME, &install_dir)
                .replace(p::BASE, &format!("{}/{}", root_globbable, install_dir))
                .replace(p::HOME, &format!("{prefix}/users/*"))
                .replace(p::STORE_USER_ID, "*")
                .replace(p::OS_USER_NAME, "*")
                .replace(p::WIN_PUBLIC, &format!("{prefix}/users/Public"))
                .replace(p::WIN_PROGRAM_DATA, &format!("{prefix}/ProgramData"))
                .replace(p::WIN_DIR, &format!("{prefix}/windows"))
                .replace(p::XDG_DATA, check_nonwindows_path(data_dir))
                .replace(p::XDG_CONFIG, check_nonwindows_path(config_dir));

            let path2 = if Os::HOST == Os::Linux {
                path2.replace(DRIVE_C, &prefix)
            } else {
                path2
            };

            add_path_insensitive!(
                path2
                    .replace(p::WIN_DOCUMENTS, &format!("{prefix}/users/*/Documents"))
                    .replace(p::WIN_APP_DATA, &format!("{prefix}/users/*/AppData/Roaming"))
                    .replace(p::WIN_LOCAL_APP_DATA, &format!("{prefix}/users/*/AppData/Local"))
                    .replace(p::WIN_LOCAL_APP_DATA_LOW, &format!("{prefix}/users/*/AppData/LocalLow"))
            );
            add_path_insensitive!(
                path2
                    .replace(p::WIN_DOCUMENTS, &format!("{prefix}/users/*/My Documents"))
                    .replace(p::WIN_APP_DATA, &format!("{prefix}/users/*/Application Data"))
                    .replace(
                        p::WIN_LOCAL_APP_DATA,
                        &format!("{prefix}/users/*/Local Settings/Application Data"),
                    )
            );
        }
        Store::OtherWindows => {
            add_path!(
                path.replace(p::HOME, &format!("{}/Users/*", root_globbable))
                    .replace(p::STORE_USER_ID, "*")
                    .replace(p::OS_USER_NAME, "*")
                    .replace(p::WIN_APP_DATA, &format!("{}/Users/*/AppData/Roaming", root_globbable))
                    .replace(
                        p::WIN_LOCAL_APP_DATA,
                        &format!("{}/Users/*/AppData/Local", root_globbable),
                    )
                    .replace(
                        p::WIN_LOCAL_APP_DATA_LOW,
                        &format!("{}/Users/*/AppData/LocalLow", root_globbable),
                    )
                    .replace(p::WIN_DOCUMENTS, &format!("{}/Users/*/Documents", root_globbable))
                    .replace(p::WIN_PUBLIC, &format!("{}/Users/Public", root_globbable))
                    .replace(p::WIN_PROGRAM_DATA, &format!("{}/ProgramData", root_globbable))
                    .replace(p::WIN_DIR, &format!("{}/Windows", root_globbable))
            );
        }
        Store::OtherLinux => {
            add_path!(
                path.replace(p::HOME, &format!("{}/home/*", root_globbable))
                    .replace(p::STORE_USER_ID, "*")
                    .replace(p::OS_USER_NAME, "*")
                    .replace(p::XDG_DATA, &format!("{}/home/*/.local/share", root_globbable))
                    .replace(p::XDG_CONFIG, &format!("{}/home/*/.config", root_globbable))
            );
        }
        Store::OtherMac => {
            add_path!(
                path.replace(p::HOME, &format!("{}/Users/*", root_globbable))
                    .replace(p::STORE_USER_ID, "*")
                    .replace(p::OS_USER_NAME, "*")
                    .replace(p::XDG_DATA, &format!("{}/Users/*/Library", root_globbable))
                    .replace(
                        p::XDG_CONFIG,
                        &format!("{}/Users/*/Library/Preferences", root_globbable),
                    )
            );
        }
        Store::Ea
        | Store::Epic
        | Store::GogGalaxy
        | Store::Legendary
        | Store::Microsoft
        | Store::Origin
        | Store::Prime
        | Store::Uplay
        | Store::Other => {}
    }

    if Os::HOST == Os::Windows {
        if let Some(saved_games_dir) = saved_games_dir {
            add_path!(
                path.replace(p::GAME, &install_dir)
                    .replace(p::STORE_USER_ID, "*")
                    .replace(p::OS_USER_NAME, &crate::prelude::OS_USERNAME)
                    .replace("<home>/Saved Games/", &format!("{saved_games_dir}/"))
                    .replace("<home>\\Saved Games\\", &format!("{saved_games_dir}/"))
                    .replace(p::HOME, home)
            );
        }

        static VIRTUALIZED: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#"^C:[\\/](Program Files|Program Files \(x86\)|Windows|ProgramData)[\\/]"#).unwrap()
        });
        let expanded: HashSet<_> = paths
            .iter()
            .filter_map(
                |(p, c)| match VIRTUALIZED.replace(p, format!("{}/VirtualStore/${{1}}/", data_local_dir)) {
                    std::borrow::Cow::Borrowed(_) => None,
                    std::borrow::Cow::Owned(p) => Some((p, *c)),
                },
            )
            .collect();
        paths.extend(expanded);
    } else {
        if Os::HOST == Os::Linux {
            // Default XDG paths, in case we're in a Flatpak context.
            add_path!(
                path.replace(p::GAME, &install_dir)
                    .replace(p::STORE_USER_ID, "*")
                    .replace(p::OS_USER_NAME, &crate::prelude::OS_USERNAME)
                    .replace(p::XDG_DATA, "<home>/.local/share")
                    .replace(p::XDG_CONFIG, "<home>/.config")
                    .replace(p::HOME, home)
            );
        }

        if let Some(flatpak_id) = ids.flatpak.as_ref() {
            add_path!(
                path.replace(p::HOME, home)
                    .replace(p::STORE_USER_ID, "*")
                    .replace(p::OS_USER_NAME, "*")
                    .replace(p::XDG_DATA, &format!("{home}/.var/app/{flatpak_id}/data"))
                    .replace(p::XDG_CONFIG, &format!("{home}/.var/app/{flatpak_id}/config"))
            );

            if root.store() == Store::OtherHome {
                let home = &root_globbable;
                add_path!(
                    path.replace(p::HOME, home)
                        .replace(p::STORE_USER_ID, "*")
                        .replace(p::OS_USER_NAME, "*")
                        .replace(p::XDG_DATA, &format!("{home}/.var/app/{flatpak_id}/data"))
                        .replace(p::XDG_CONFIG, &format!("{home}/.var/app/{flatpak_id}/config"))
                );
            }
        }
    }

    let paths = if path.contains(p::STORE_GAME_ID) {
        let mut expanded = HashSet::new();

        for (p, c) in paths {
            match root.store() {
                Store::Gog => {
                    for id in ids.gog() {
                        expanded.insert((p.replace(p::STORE_GAME_ID, &id.to_string()), c));
                    }
                }
                Store::Lutris => {
                    if let Some(id) = ids.lutris.as_ref() {
                        expanded.insert((p.replace(p::STORE_GAME_ID, id), c));
                    }
                }
                Store::Steam => {
                    for id in ids.steam(steam_shortcut.map(|x| x.id)) {
                        expanded.insert((p.replace(p::STORE_GAME_ID, &id.to_string()), c));
                    }
                }
                _ => continue,
            }
        }

        expanded
    } else {
        paths
    };

    paths
        .into_iter()
        // This excludes `SKIP` and any other unmatched placeholders.
        .filter(|(p, _)| !p.contains('<'))
        .map(|(p, c)| (StrictPath::relative(p, Some(manifest_dir_globbable.clone())), c))
        .collect()
}

fn check(
    path: &str,
    data: &GameFileEntry,
    root: &Root,
    install_dir: Option<&str>,
    full_install_dir: Option<&StrictPath>,
    ids: &IdSet<'_>,
    manifest_dir: &StrictPath,
    steam_shortcut: Option<&SteamShortcut>,
    platform: Os,
) {
    let new = super::parse_paths(
        path,
        data,
        root,
        install_dir,
        full_install_dir,
        ids,
        manifest_dir,
        steam_shortcut,
        platform,
    );
    let old = old_parse_paths(
        path,
        data,
        root,
        install_dir,
        full_install_dir,
        ids,
        manifest_dir,
        steam_shortcut,
        platform,
    );
    if new != old {
        panic!(
            "frozen parse_paths diverged\n  path={path:?}\n  platform={platform:?}\n  root={root:?}\n  install_dir={install_dir:?}\n  full_install_dir={full_install_dir:?}\n  ids: steam={:?} steam_extra={:?} gog={:?} gog_extra={:?} lutris={:?} flatpak={:?}\n  manifest_dir={manifest_dir:?}\n  steam_shortcut={steam_shortcut:?}\n  data={data:?}\n  new={new:?}\n  old={old:?}",
            ids.steam, ids.steam_extra, ids.gog, ids.gog_extra, ids.lutris, ids.flatpak,
        );
    }
}

#[test]
fn parse_paths_matches_frozen_copy() {
    let platforms = [Os::Windows, Os::Linux, Os::Mac];

    let root_paths: Vec<String> = vec![
        "/root".to_string(),
        "/games/My [Lib] {x}".to_string(),
        "/games/<home>/root".to_string(),
        SKIP.to_string(),
        "/games/<game>/dir".to_string(),
        format!("/home/user/{}", root::Steam::FLATPAK_SUFFIX),
        format!("/home/user/{}", root::Heroic::FLATPAK_SUFFIX),
        format!("/home/user/{}", root::Lutris::FLATPAK_SUFFIX_DATA),
        format!("/home/user/{}", root::Lutris::FLATPAK_SUFFIX_CONFIG),
        format!("/home/user/{}", root::Faugus::FLATPAK_SUFFIX),
    ];
    assert_eq!(root_paths.len(), 10);

    let mut manifest_paths: Vec<String> = Vec::new();
    for ph in placeholder::ALL {
        manifest_paths.push(format!("{ph}/x"));
    }
    manifest_paths.extend(
        [
            "<winAppData>/<game>/save",
            "<base>/saves/*.sav",
            "<home>/.config/<game>",
            "<root>/userdata/<storeUserId>/<storeGameId>/remote",
            "*<storeUserId>*",
            "<storeUserId>*/x",
            "C:/Games/<game>",
            "<winDir>/x.ini",
            "<xdgData>/<game>",
            "<xdgConfig>/<game>",
            "<osUserName>/x",
            "/plain/save",
            "<nope>/x",
            "<winAppData>/<home>/<xdgConfig>/x",
            "<xdgData>/<xdgConfig>/<storeGameId>/<nope>",
            "<home>/Saved Games/<game>",
        ]
        .into_iter()
        .map(String::from),
    );
    assert_eq!(manifest_paths.len(), 32);

    let install_dirs: [Option<&str>; 3] = [None, Some("Game Dir"), Some("Weird [x]")];
    let full_install_dirs: [Option<StrictPath>; 2] = [None, Some(StrictPath::new("/games/Full Dir"))];

    let mut games = vec![Game::default()];

    let mut steam_only = Game::default();
    steam_only.steam.id = Some(100);
    games.push(steam_only);

    let mut steam_extra_game = Game::default();
    steam_extra_game.steam.id = Some(100);
    steam_extra_game.id.steam_extra.insert(101);
    steam_extra_game.id.steam_extra.insert(102);
    games.push(steam_extra_game);

    let mut gog_game = Game::default();
    gog_game.gog.id = Some(200);
    gog_game.id.gog_extra.insert(201);
    games.push(gog_game);

    let mut flatpak_game = Game::default();
    flatpak_game.id.flatpak = Some("org.example.Game".to_string());
    games.push(flatpak_game);

    let mut combo_game = Game::default();
    combo_game.steam.id = Some(300);
    combo_game.id.steam_extra.insert(301);
    combo_game.gog.id = Some(400);
    combo_game.id.gog_extra.insert(401);
    combo_game.id.lutris = Some("my-lutris-slug".to_string());
    combo_game.id.flatpak = Some("org.example.Combo".to_string());
    games.push(combo_game);
    assert_eq!(games.len(), 6);

    let shortcuts: [Option<SteamShortcut>; 3] = [
        None,
        Some(SteamShortcut {
            id: 202,
            start_dir: Some(StrictPath::new("/games/Shortcut Dir [x]")),
            exe: None,
        }),
        Some(SteamShortcut {
            id: 203,
            start_dir: None,
            exe: Some(StrictPath::new("/games/shortcut.exe")),
        }),
    ];

    let data_entries: [GameFileEntry; 2] = [
        GameFileEntry::default(),
        GameFileEntry {
            tags: BTreeSet::from([Tag::Save, Tag::Config]),
            when: BTreeSet::from([GameFileConstraint {
                os: Some(Os::Linux),
                store: Some(Store::Uplay),
            }]),
        },
    ];

    let manifest_dir = StrictPath::new("/manifest");

    // Broad core cross product: platforms x all stores x root path styles x manifest paths.
    for (pi, platform) in platforms.into_iter().enumerate() {
        for (si, store) in Store::ALL.iter().copied().enumerate() {
            for (ri, root_path) in root_paths.iter().enumerate() {
                let root = Root::new(root_path.as_str(), store);
                for (mi, manifest_path) in manifest_paths.iter().enumerate() {
                    let game = &games[(si + ri + mi) % games.len()];
                    let ids = game.all_ids();
                    let install_dir = install_dirs[(mi + pi) % install_dirs.len()];
                    let full_install_dir = full_install_dirs[(si + ri) % full_install_dirs.len()].as_ref();
                    let steam_shortcut = shortcuts[(si + mi + pi) % shortcuts.len()].as_ref();
                    let data = &data_entries[(ri + mi) % data_entries.len()];

                    check(
                        manifest_path,
                        data,
                        &root,
                        install_dir,
                        full_install_dir,
                        &ids,
                        &manifest_dir,
                        steam_shortcut,
                        platform,
                    );
                }
            }
        }
    }

    // Focused contexts exercising every install/full-install/ids/shortcut/data combination.
    let contexts: Vec<(Os, Root, &str)> = vec![
        (
            Os::Windows,
            Root::new("/root", Store::Other),
            "<winAppData>/<game>/save",
        ),
        (Os::Linux, Root::new("/steam", Store::Steam), "C:/Games/<game>"),
        (
            Os::Linux,
            Root::new("/steam", Store::Steam),
            "<root>/userdata/<storeUserId>/<storeGameId>/remote",
        ),
        (
            Os::Linux,
            Root::new(format!("/home/user/{}", root::Steam::FLATPAK_SUFFIX), Store::Steam),
            "<home>/.config/<game>",
        ),
        (Os::Linux, Root::new("/gog", Store::Gog), "<base>/saves/*.sav"),
        (Os::Linux, Root::new("/heroic", Store::Heroic), "<xdgConfig>/<game>"),
        (
            Os::Linux,
            Root::new(format!("/home/user/{}", root::Heroic::FLATPAK_SUFFIX), Store::Heroic),
            "<xdgData>/<game>",
        ),
        (Os::Linux, Root::new("/lutris", Store::Lutris), "<root>/<storeGameId>/x"),
        (
            Os::Linux,
            Root::new(
                format!("/home/user/{}", root::Lutris::FLATPAK_SUFFIX_DATA),
                Store::Lutris,
            ),
            "<xdgData>/x",
        ),
        (
            Os::Linux,
            Root::new(
                format!("/home/user/{}", root::Lutris::FLATPAK_SUFFIX_CONFIG),
                Store::Lutris,
            ),
            "<xdgConfig>/x",
        ),
        (
            Os::Linux,
            Root::new(format!("/home/user/{}", root::Faugus::FLATPAK_SUFFIX), Store::Faugus),
            "<xdgData>/x",
        ),
        (Os::Mac, Root::new("/other", Store::OtherHome), "<winAppData>/<game>"),
        (Os::Windows, Root::new("/other", Store::OtherWine), "C:/Games/<game>"),
        (Os::Mac, Root::new("/other", Store::OtherWindows), "<winDocuments>/x"),
        (Os::Linux, Root::new("/other", Store::OtherLinux), "<xdgData>/<game>"),
        (Os::Windows, Root::new("/other", Store::OtherMac), "<xdgConfig>/<game>"),
        (Os::Windows, Root::new(SKIP, Store::Other), "<root>/<winDir>/x"),
        (
            Os::Mac,
            Root::new("/games/<game>/dir", Store::Epic),
            "<game>/saves/<nope>",
        ),
        (Os::Windows, Root::new("/epic", Store::Epic), "*<storeUserId>*"),
        (Os::Linux, Root::new("/uplay", Store::Uplay), "<home>/<storeGameId>/x"),
        (
            Os::Windows,
            Root::new("/games/My [Lib] {x}", Store::Steam),
            "<winProgramData>/x",
        ),
        (
            Os::Mac,
            Root::new("/games/<home>/root", Store::OtherMac),
            "<winAppData>/<home>/<xdgConfig>/x",
        ),
    ];
    assert_eq!(contexts.len(), 22);

    for (platform, root, manifest_path) in &contexts {
        for game in &games {
            let ids = game.all_ids();
            for install_dir in install_dirs {
                for full_install_dir in &full_install_dirs {
                    let full_install_dir = full_install_dir.as_ref();
                    for shortcut in &shortcuts {
                        for data in &data_entries {
                            check(
                                manifest_path,
                                data,
                                root,
                                install_dir,
                                full_install_dir,
                                &ids,
                                &manifest_dir,
                                shortcut.as_ref(),
                                *platform,
                            );
                        }
                    }
                }
            }
        }
    }
}
