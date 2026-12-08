//! Mise à jour automatique depuis les GitHub Releases.
//!
//! Chaque plateforme publie une version installable et une version portable, au format
//! natif de l'OS (pas d'archive). L'appli détecte comment elle a été installée et
//! télécharge le fichier correspondant :
//!
//! | Installation              | Fichier téléchargé                    | Application de la MAJ                 |
//! |---------------------------|---------------------------------------|---------------------------------------|
//! | Windows installé          | `backupfolders-<plat>-setup.exe`      | installeur silencieux au redémarrage  |
//! | Windows portable          | `backupfolders-<plat>-portable.exe`   | remplacement de l'exe en place        |
//! | Linux installé (.deb)     | `backupfolders-<plat>.deb`            | `pkexec dpkg -i` au redémarrage       |
//! | Linux portable (AppImage) | `backupfolders-<plat>.AppImage`       | remplacement de l'AppImage en place   |
//! | macOS (.pkg ou .dmg)      | `backupfolders-<plat>.dmg`            | remplacement du bundle .app en place  |

use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Command;

const REPO: &str = "laxe4k/BackupFolders";
const USER_AGENT: &str = concat!("BackupFolders/", env!("CARGO_PKG_VERSION"));

/// Identifiant de plateforme utilisé dans le nom des assets de release.
pub const PLATFORM: &str = {
    if cfg!(all(windows, target_arch = "aarch64")) {
        "windows-arm64"
    } else if cfg!(windows) {
        "windows-x64"
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "macos-arm64"
    } else if cfg!(target_os = "macos") {
        "macos-intel"
    } else if cfg!(target_arch = "aarch64") {
        "linux-arm64"
    } else {
        "linux-x64"
    }
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallKind {
    WindowsInstaller,
    WindowsPortable,
    LinuxDeb,
    LinuxAppImage,
    MacApp,
    /// Build de dev / binaire nu (ni installé, ni AppImage, ni .app) : pas de MAJ automatique.
    Unsupported,
}

impl InstallKind {
    pub fn label(self) -> &'static str {
        match self {
            InstallKind::WindowsInstaller => "installée",
            InstallKind::LinuxDeb => "installée (.deb)",
            InstallKind::MacApp => "application",
            InstallKind::WindowsPortable | InstallKind::LinuxAppImage => "portable",
            InstallKind::Unsupported => "développement",
        }
    }

    fn asset_name(self) -> Option<String> {
        Some(match self {
            InstallKind::WindowsInstaller => format!("backupfolders-{PLATFORM}-setup.exe"),
            InstallKind::WindowsPortable => format!("backupfolders-{PLATFORM}-portable.exe"),
            InstallKind::LinuxDeb => format!("backupfolders-{PLATFORM}.deb"),
            InstallKind::LinuxAppImage => format!("backupfolders-{PLATFORM}.AppImage"),
            InstallKind::MacApp => format!("backupfolders-{PLATFORM}.dmg"),
            InstallKind::Unsupported => return None,
        })
    }
}

/// Chemin de l'exécutable, mémorisé au premier appel : sous Linux, après remplacement,
/// /proc/self/exe pointe vers « … (deleted) ».
fn current_exe() -> PathBuf {
    static EXE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    EXE.get_or_init(resolve_exe).clone()
}

fn resolve_exe() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.canonicalize().ok().or(Some(p)))
        .map(|p| {
            // Windows : canonicalize renvoie un chemin \\?\C:\… que certains outils refusent.
            let s = p.to_string_lossy();
            match s.strip_prefix(r"\\?\") {
                Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
                _ => p,
            }
        })
        .unwrap_or_default()
}

/// Bundle `.app` contenant l'exécutable (macOS) : …/X.app/Contents/MacOS/exe
fn mac_bundle(exe: &Path) -> Option<PathBuf> {
    let bundle = exe.parent()?.parent()?.parent()?;
    (bundle.extension()? == "app").then(|| bundle.to_path_buf())
}

/// Fichier .AppImage en cours d'exécution (variable posée par le runtime AppImage).
fn appimage() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
}

pub fn install_kind() -> InstallKind {
    let exe = current_exe();
    if cfg!(windows) {
        // L'installeur Inno Setup dépose son désinstalleur à côté de l'exe.
        let installed = exe
            .parent()
            .map(|d| d.join("unins000.exe").is_file())
            .unwrap_or(false);
        if installed {
            InstallKind::WindowsInstaller
        } else {
            InstallKind::WindowsPortable
        }
    } else if cfg!(target_os = "macos") {
        if mac_bundle(&exe).is_some() {
            InstallKind::MacApp
        } else {
            InstallKind::Unsupported
        }
    } else if appimage().is_some() {
        InstallKind::LinuxAppImage
    } else if exe.starts_with("/usr/") {
        InstallKind::LinuxDeb
    } else {
        InstallKind::Unsupported
    }
}

// ════════════════════════════════════════════════════════════════════════════════
// Vérification
// ════════════════════════════════════════════════════════════════════════════════

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Clone, Debug)]
pub struct Release {
    pub version: semver::Version,
    pub asset_name: String,
    pub asset_url: String,
}

fn parse_version(s: &str) -> Option<semver::Version> {
    semver::Version::parse(s.trim().trim_start_matches(['v', 'V'])).ok()
}

pub fn current_version() -> semver::Version {
    parse_version(env!("CARGO_PKG_VERSION")).expect("version Cargo invalide")
}

/// Renvoie la dernière release si elle est plus récente que la version en cours.
pub fn check(kind: InstallKind) -> Result<Option<Release>, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let rel: GhRelease = ureq::get(&url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("Impossible de contacter GitHub : {e}"))?
        .body_mut()
        .read_json()
        .map_err(|e| format!("Réponse GitHub invalide : {e}"))?;

    let Some(version) = parse_version(&rel.tag_name) else {
        return Ok(None);
    };
    if version <= current_version() {
        return Ok(None);
    }
    let asset_name = kind
        .asset_name()
        .ok_or("Mise à jour automatique indisponible pour ce build.")?;
    let asset = rel
        .assets
        .into_iter()
        .find(|a| a.name == asset_name)
        .ok_or_else(|| format!("La release {version} ne contient pas {asset_name}."))?;
    Ok(Some(Release {
        version,
        asset_name,
        asset_url: asset.browser_download_url,
    }))
}

// ════════════════════════════════════════════════════════════════════════════════
// Téléchargement
// ════════════════════════════════════════════════════════════════════════════════

fn work_dir(version: &semver::Version) -> PathBuf {
    std::env::temp_dir()
        .join("backupfolders-update")
        .join(version.to_string())
}

pub fn download(rel: &Release, mut on_progress: impl FnMut(f32)) -> Result<PathBuf, String> {
    use std::io::{Read, Write};

    let dir = work_dir(&rel.version);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(&rel.asset_name);

    let mut resp = ureq::get(&rel.asset_url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| format!("Téléchargement impossible : {e}"))?;
    let total = resp.body().content_length().unwrap_or(0);
    let mut reader = resp.body_mut().as_reader();
    let mut file = std::fs::File::create(&dest).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut done: u64 = 0;
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("Téléchargement interrompu : {e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        done += n as u64;
        if total > 0 {
            on_progress(done as f32 / total as f32);
        }
    }
    file.sync_all().map_err(|e| e.to_string())?;
    if total > 0 && done != total {
        return Err("Téléchargement incomplet.".into());
    }
    Ok(dest)
}

// ════════════════════════════════════════════════════════════════════════════════
// Application
// ════════════════════════════════════════════════════════════════════════════════

fn no_window(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

fn run(cmd: &mut Command) -> Result<(), String> {
    let out = no_window(cmd)
        .output()
        .map_err(|e| format!("{:?} : {e}", cmd.get_program()))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{:?} a échoué : {}",
            cmd.get_program(),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

#[cfg(unix)]
fn make_executable(p: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())
}

/// Copie `.app` depuis l'image disque vers `dest` (macOS).
fn copy_app_from_dmg(dmg: &Path, work: &Path, dest: &Path) -> Result<(), String> {
    let mnt = work.join("mnt");
    let _ = std::fs::create_dir_all(&mnt);
    run(Command::new("hdiutil")
        .args(["attach", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint"])
        .arg(&mnt)
        .arg(dmg))?;
    let result = (|| {
        let app = std::fs::read_dir(&mnt)
            .map_err(|e| e.to_string())?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|x| x == "app"))
            .ok_or("Aucun .app dans l'image disque.")?;
        let _ = std::fs::remove_dir_all(dest);
        run(Command::new("ditto").arg(&app).arg(dest))
    })();
    let _ = run(Command::new("hdiutil").arg("detach").arg(&mnt).arg("-force"));
    result
}

/// Ce qu'il reste à faire après `prepare` pour terminer la mise à jour.
#[derive(Clone, Debug)]
pub enum Pending {
    /// Les fichiers sont déjà remplacés : il suffit de relancer l'appli.
    Relaunch,
    /// Lancer l'installeur Windows silencieux.
    RunInstaller(PathBuf),
    /// Installer le paquet .deb (demande le mot de passe administrateur).
    InstallDeb(PathBuf),
}

/// Prépare la mise à jour téléchargée. Pour les versions portables et macOS,
/// les fichiers de l'appli sont remplacés immédiatement (effectif au prochain lancement).
pub fn prepare(kind: InstallKind, downloaded: &Path) -> Result<Pending, String> {
    let work = downloaded.parent().unwrap_or(Path::new(".")).to_path_buf();
    match kind {
        InstallKind::WindowsInstaller => Ok(Pending::RunInstaller(downloaded.to_path_buf())),
        InstallKind::LinuxDeb => Ok(Pending::InstallDeb(downloaded.to_path_buf())),
        InstallKind::WindowsPortable => {
            self_replace::self_replace(downloaded).map_err(|e| {
                format!("Impossible de remplacer l'exécutable (droits d'écriture ?) : {e}")
            })?;
            let _ = std::fs::remove_dir_all(&work);
            Ok(Pending::Relaunch)
        }
        #[cfg(unix)]
        InstallKind::LinuxAppImage => {
            let target = appimage().ok_or("AppImage introuvable.")?;
            let dir = target.parent().ok_or("Dossier de l'AppImage introuvable.")?;
            // Copie à côté puis renommage atomique : l'AppImage en cours reste montée.
            let tmp = dir.join(".backupfolders-update.AppImage");
            std::fs::copy(downloaded, &tmp)
                .map_err(|e| format!("Impossible d'écrire dans {} : {e}", dir.display()))?;
            make_executable(&tmp)?;
            std::fs::rename(&tmp, &target).map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                format!("Remplacement impossible : {e}")
            })?;
            let _ = std::fs::remove_dir_all(&work);
            Ok(Pending::Relaunch)
        }
        InstallKind::MacApp => {
            let bundle = mac_bundle(&current_exe()).ok_or("Bundle .app introuvable.")?;
            let parent = bundle.parent().ok_or("Dossier du bundle introuvable.")?;
            // Copie à côté du bundle pour que le renommage reste sur le même volume.
            let new_bundle = parent.join(".backupfolders-update.app");
            copy_app_from_dmg(downloaded, &work, &new_bundle).map_err(|e| {
                format!("{e}\nVérifiez que l'appli est dans /Applications (et pas lancée depuis le DMG).")
            })?;
            // Nom unique : un ancien bundle installé par le .pkg (root) peut ne pas être supprimable.
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let old = parent.join(format!(".backupfolders-old-{stamp}.app"));
            std::fs::rename(&bundle, &old).map_err(|e| format!("Remplacement impossible : {e}"))?;
            if let Err(e) = std::fs::rename(&new_bundle, &bundle) {
                let _ = std::fs::rename(&old, &bundle);
                return Err(format!("Remplacement impossible : {e}"));
            }
            let _ = std::fs::remove_dir_all(&old);
            let _ = std::fs::remove_dir_all(&work);
            Ok(Pending::Relaunch)
        }
        _ => Err("Mise à jour automatique indisponible pour ce build.".into()),
    }
}

/// Termine la mise à jour et relance l'appli. L'appelant doit quitter juste après.
pub fn finish(pending: &Pending, relaunch: bool) -> Result<(), String> {
    let exe = current_exe();
    match pending {
        Pending::RunInstaller(setup) => {
            let mut cmd = Command::new(setup);
            cmd.args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS"]);
            if relaunch {
                cmd.arg("/RELAUNCH=1");
            }
            cmd.spawn().map_err(|e| format!("Impossible de lancer l'installeur : {e}"))?;
        }
        Pending::InstallDeb(deb) => {
            let script = if relaunch {
                r#"pkexec dpkg -i "$1" && exec "$2""#
            } else {
                r#"pkexec dpkg -i "$1""#
            };
            Command::new("sh")
                .args(["-c", script, "sh"])
                .arg(deb)
                .arg(&exe)
                .spawn()
                .map_err(|e| format!("Impossible de lancer pkexec : {e}"))?;
        }
        Pending::Relaunch if relaunch => {
            if let Some(bundle) = mac_bundle(&exe) {
                Command::new("open").arg("-n").arg(bundle).spawn()
            } else if let Some(appimage) = appimage() {
                Command::new(appimage).spawn()
            } else {
                no_window(&mut Command::new(&exe)).spawn()
            }
            .map_err(|e| format!("Impossible de relancer l'appli : {e}"))?;
        }
        Pending::Relaunch => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(parse_version("v3.2.0"), parse_version("3.2.0"));
        assert!(parse_version("3.10.0") > parse_version("3.9.1"));
        assert!(parse_version("pas-une-version").is_none());
    }

    #[test]
    fn asset_names() {
        assert_eq!(
            InstallKind::WindowsInstaller.asset_name().unwrap(),
            format!("backupfolders-{PLATFORM}-setup.exe")
        );
        assert_eq!(
            InstallKind::WindowsPortable.asset_name().unwrap(),
            format!("backupfolders-{PLATFORM}-portable.exe")
        );
        assert!(InstallKind::LinuxAppImage.asset_name().unwrap().ends_with(".AppImage"));
        assert!(InstallKind::MacApp.asset_name().unwrap().ends_with(".dmg"));
        assert!(InstallKind::Unsupported.asset_name().is_none());
    }

    #[test]
    #[ignore = "réseau"]
    fn live_check() {
        // La release publiée la plus récente ne doit pas être « plus récente » que la version courante.
        let r = check(InstallKind::WindowsPortable).unwrap();
        println!("{r:?}");
    }
}
