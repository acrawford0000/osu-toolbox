//! Locate game data without crawling drives or launching anything.
use super::{Manager, Window};
use score_engine::GameSource;
use std::path::{Path, PathBuf};

#[derive(Default)]
struct Locations {
    stable: Vec<PathBuf>,
    lazer: Vec<PathBuf>,
}

impl Locations {
    fn defaults(data: Option<PathBuf>, local: Option<PathBuf>, home: Option<PathBuf>) -> Self {
        let mut result = Self::default();
        if let Some(data) = data {
            result.lazer.push(data.join("osu"));
        }
        if cfg!(windows) {
            if let Some(local) = local {
                result.stable.push(local.join("osu!"));
            }
        } else if cfg!(target_os = "macos") {
            let bundle = "Applications/osu!.app/Contents/Resources/drive_c/osu!";
            result.stable.push(Path::new("/").join(bundle));
            if let Some(home) = home {
                result.stable.push(home.join(bundle));
            }
        } else if let Some(home) = home {
            result.lazer.push(home.join(".local/share/osu"));
            result.lazer.push(home.join(".var/app/sh.ppy.osu/data/osu"));
            let user = std::env::var_os("USER").or_else(|| home.file_name().map(ToOwned::to_owned));
            for prefix in std::env::var_os("WINEPREFIX")
                .map(PathBuf::from)
                .into_iter()
                .chain([home.join(".wine")])
            {
                let drive = prefix.join("drive_c");
                result.stable.push(drive.join("osu!"));
                if let Some(ref user) = user
                    && Path::new(user).file_name() == Some(user.as_os_str())
                {
                    result
                        .stable
                        .push(drive.join("users").join(user).join("AppData/Local/osu!"));
                }
            }
        }
        result
    }

    #[cfg(windows)]
    fn registered(&mut self) {
        use winreg::{RegKey, enums::HKEY_CLASSES_ROOT};
        let classes = RegKey::predef(HKEY_CLASSES_ROOT);
        for key in [
            "osustable.Uri.osu",
            "osustable.File.osz",
            "osustable.File.osr",
            "osu!",
        ] {
            if let Ok(command) = classes
                .open_subkey(format!(r"{key}\shell\open\command"))
                .and_then(|key| key.get_value::<String, _>(""))
                && let Some(root) = registered_folder(&command)
            {
                self.stable.push(root);
            }
        }
    }
}

#[cfg(windows)]
fn registered_folder(command: &str) -> Option<PathBuf> {
    let command = command.trim();
    let exe = if let Some(rest) = command.strip_prefix('"') {
        rest.split_once('"')?.0
    } else {
        command.split_ascii_whitespace().next()?
    };
    let path = Path::new(exe);
    (path.is_absolute() && path.file_name()?.eq_ignore_ascii_case("osu!.exe"))
        .then_some(path.parent()?.to_path_buf())
}

pub(super) fn candidates(window: &Window) -> Vec<GameSource> {
    let paths = window.path();
    let locations = Locations::defaults(
        paths.data_dir().ok(),
        paths.local_data_dir().ok(),
        paths.home_dir().ok(),
    );
    #[cfg(windows)]
    let locations = {
        let mut locations = locations;
        locations.registered();
        locations
    };
    score_engine::discover(&locations.stable, &locations.lazer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_defaults_include_each_client() {
        let home = std::env::temp_dir().join("Test User");
        let locations = Locations::defaults(
            Some(home.join("Data")),
            Some(home.join("Local")),
            Some(home.clone()),
        );
        assert!(locations.lazer.contains(&home.join("Data/osu")));
        let stable = if cfg!(windows) {
            "Local/osu!"
        } else if cfg!(target_os = "macos") {
            "Applications/osu!.app/Contents/Resources/drive_c/osu!"
        } else {
            ".wine/drive_c/osu!"
        };
        assert!(locations.stable.contains(&home.join(stable)));
        #[cfg(target_os = "linux")]
        assert!(
            locations
                .lazer
                .contains(&home.join(".var/app/sh.ppy.osu/data/osu"))
        );
    }

    #[cfg(windows)]
    #[test]
    fn registration_only_accepts_the_stable_executable() {
        assert_eq!(
            registered_folder(r#""E:\My Games\osu!\osu!.exe" "%1""#),
            Some(PathBuf::from(r"E:\My Games\osu!"))
        );
        assert_eq!(
            registered_folder(r"D:\Games\osu!.exe %1"),
            Some(PathBuf::from(r"D:\Games"))
        );
        for command in [
            r"C:\osu!\other.exe",
            r"helper.exe C:\osu!.exe",
            r"relative\osu!.exe",
        ] {
            assert!(registered_folder(command).is_none());
        }
    }
}
