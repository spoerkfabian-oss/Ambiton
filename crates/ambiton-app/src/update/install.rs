//! Works out how this copy was installed, prepares the matching package and
//! installs it with a small script once Ambiton has closed.

use super::release::{Progress, Release, download};
use anyhow::{Context, ensure};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

/// Where the Linux packages install the program.
const LINUX_DIR: &str = "/opt/ambiton";
/// While an update script is younger than this, it may still be waiting for the
/// password, so the files it needs are kept.
const APPLY_GRACE: Duration = Duration::from_secs(30 * 60);

/// How this copy was installed, which decides how it updates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Install {
    /// Windows, unpacked from the zip.
    Portable,
    /// Windows, installed by the setup.
    Setup,
    /// Linux, installed from the `.deb`.
    Deb,
    /// Linux, installed from the `.rpm`.
    Rpm,
}

impl Install {
    pub(super) fn asset(self) -> &'static str {
        match self {
            Self::Portable => "Ambiton-portable.zip",
            Self::Setup => "Ambiton-setup.exe",
            Self::Deb => "Ambiton-linux-amd64.deb",
            Self::Rpm => "Ambiton-linux-x86_64.rpm",
        }
    }

    /// `None` for copies that cannot update themselves.
    pub(super) fn detect() -> Option<Self> {
        let exe = std::env::current_exe().ok()?;
        let dir = exe.parent()?;
        if cfg!(windows) {
            Some(Self::windows(dir))
        } else {
            let deb = Path::new("/var/lib/dpkg/info/ambiton.list").exists();
            let rpm = Path::new("/usr/bin/dnf").exists();
            Self::linux(dir, deb, rpm)
        }
    }

    fn windows(dir: &Path) -> Self {
        // The setup puts its uninstaller next to the program.
        if dir.join("uninstall.exe").exists() {
            Self::Setup
        } else {
            Self::Portable
        }
    }

    fn linux(dir: &Path, deb: bool, rpm: bool) -> Option<Self> {
        if dir != Path::new(LINUX_DIR) {
            None
        } else if deb {
            Some(Self::Deb)
        } else {
            rpm.then_some(Self::Rpm)
        }
    }
}

/// Folder for downloads. On Linux it is private to the user and never in the
/// shared `/tmp`, where someone else could swap a package before it is
/// installed with administrator rights.
pub(super) fn work_dir() -> anyhow::Result<PathBuf> {
    if cfg!(windows) {
        return Ok(std::env::temp_dir().join("ambiton-update"));
    }
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .context("the home folder is unknown")?;
    Ok(cache.join("ambiton-update"))
}

fn make_private_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Left by the Linux script when the package was not installed.
pub(super) fn failed_marker(work: &Path) -> PathBuf {
    work.join("failed")
}

/// A downloaded and checked update. The path is the package, or the unpacked
/// folder for a portable copy.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Ready {
    pub(super) install: Install,
    path: PathBuf,
}

pub(super) fn prepare(
    release: &Release,
    install: Install,
    work: &Path,
    progress: &Progress,
) -> anyhow::Result<Ready> {
    let name = install.asset();
    let asset = release
        .asset(name)
        .with_context(|| format!("the newest release has no {name}"))?;
    make_private_dir(work)?;
    let dir = work.join(format!("build-{}", release.build));
    std::fs::create_dir_all(&dir)?;
    let file = dir.join(name);
    download(asset, &file, progress)?;
    if install != Install::Portable {
        return Ok(Ready {
            install,
            path: file,
        });
    }
    let path = dir.join("files");
    if path.exists() {
        std::fs::remove_dir_all(&path)?;
    }
    zip::ZipArchive::new(std::fs::File::open(&file)?)?.extract(&path)?;
    ensure!(
        path.join("Ambiton.exe").exists(),
        "the update package has no Ambiton.exe"
    );
    Ok(Ready { install, path })
}

fn ps_quote(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "''"))
}

fn sh_quote(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "'\\''"))
}

/// The script that waits until process `pid` has closed, installs `ready` and
/// starts `exe` again.
fn script(ready: &Ready, exe: &Path, pid: u32, work: &Path) -> String {
    let package = &ready.path;
    match ready.install {
        Install::Deb => sh_script(
            &format!(
                "apt-get -o DPkg::Lock::Timeout=300 install -y --no-install-recommends {}",
                sh_quote(package)
            ),
            exe,
            pid,
            work,
        ),
        Install::Rpm => sh_script(
            &format!("dnf install -y {}", sh_quote(package)),
            exe,
            pid,
            work,
        ),
        Install::Portable => {
            // robocopy retries files that are still locked. Exit codes from 8
            // upwards mean that some files could not be copied. Then the old program
            // still runs, so build.txt must keep its number too.
            let dest = exe.parent().unwrap_or(exe);
            ps_script(
                &format!(
                    "robocopy {} {} /E /XF build.txt /R:10 /W:1 /NFL /NDL /NJH /NJS | Out-Null\r\n\
                     if ($LASTEXITCODE -ge 8) {{\r\n\
                     Add-Type -AssemblyName PresentationFramework\r\n\
                     [System.Windows.MessageBox]::Show('The Ambiton update could not replace all files. Please try again or use the setup.', 'Ambiton update') | Out-Null\r\n\
                     }} else {{\r\n\
                     Copy-Item -LiteralPath {} -Destination {}\r\n\
                     }}\r\n\
                     Start-Process -FilePath {}\r\n",
                    ps_quote(package),
                    ps_quote(dest),
                    ps_quote(&package.join("build.txt")),
                    ps_quote(dest),
                    ps_quote(exe)
                ),
                pid,
            )
        }
        // Passive mode replaces the program without asking, then restarts it.
        // Without it the setup offers to reinstall or uninstall instead.
        Install::Setup => ps_script(
            &format!(
                "Start-Process -FilePath {} -ArgumentList '/P','/R'\r\n",
                ps_quote(package)
            ),
            pid,
        ),
    }
}

/// `pkexec` shows the desktop's password dialog. Ambiton starts again even if
/// that is cancelled, and then reports it.
fn sh_script(install: &str, exe: &Path, pid: u32, work: &Path) -> String {
    format!(
        "#!/bin/sh\n\
         while kill -0 {pid} 2>/dev/null; do sleep 0.2; done\n\
         if ! pkexec {install}; then touch {}; fi\n\
         rm -f \"$0\"\n\
         {} >/dev/null 2>&1 &\n",
        sh_quote(&failed_marker(work)),
        sh_quote(exe)
    )
}

fn ps_script(install: &str, pid: u32) -> String {
    // The byte order mark makes Windows PowerShell read the file as UTF-8, which
    // matters for user names with umlauts in the paths.
    format!(
        "\u{feff}$ErrorActionPreference = 'Continue'\r\n\
         Wait-Process -Id {pid} -ErrorAction SilentlyContinue\r\n\
         Start-Sleep -Milliseconds 500\r\n\
         {install}"
    )
}

/// Starts the update script. Ambiton must close right after this.
pub(super) fn launch(ready: &Ready) -> anyhow::Result<()> {
    let exe = std::env::current_exe()?;
    let work = work_dir()?;
    let text = script(ready, &exe, std::process::id(), &work);
    let mut command = if cfg!(windows) {
        let path = work.join("apply-update.ps1");
        std::fs::write(&path, text)?;
        let mut c = Command::new("powershell");
        c.args(["-NoProfile", "-ExecutionPolicy", "Bypass"]);
        c.args(["-WindowStyle", "Hidden", "-File"]).arg(path);
        c
    } else {
        let path = work.join("apply-update.sh");
        std::fs::write(&path, text)?;
        let mut c = Command::new("sh");
        c.arg(path);
        c
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Closing the terminal Ambiton was started from must not stop the update.
        command.process_group(0);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

/// Deletes downloads of builds up to `current`, unless an update is being applied.
pub(super) fn remove_leftovers(work: &Path, current: u64, now: SystemTime) {
    let applying = ["apply-update.sh", "apply-update.ps1"].iter().any(|name| {
        std::fs::metadata(work.join(name))
            .and_then(|m| m.modified())
            .is_ok_and(|t| now.duration_since(t).unwrap_or_default() < APPLY_GRACE)
    });
    if applying {
        return;
    }
    for entry in std::fs::read_dir(work).into_iter().flatten().flatten() {
        let build = entry
            .file_name()
            .to_str()
            .and_then(|n| n.strip_prefix("build-")?.parse::<u64>().ok());
        if build.is_some_and(|b| b <= current) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_release::release;
    use super::*;
    use std::io::Write;
    use std::sync::atomic::Ordering;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ambiton-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn recognizes_how_it_was_installed() {
        let dir = temp("kind");
        assert_eq!(Install::windows(&dir), Install::Portable);
        std::fs::write(dir.join("uninstall.exe"), b"").unwrap();
        assert_eq!(Install::windows(&dir), Install::Setup);
        let opt = Path::new(LINUX_DIR);
        assert_eq!(Install::linux(opt, true, true), Some(Install::Deb));
        assert_eq!(Install::linux(opt, false, true), Some(Install::Rpm));
        assert_eq!(Install::linux(opt, false, false), None);
        assert_eq!(Install::linux(&dir, true, true), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn downloads_and_checks_a_package() {
        let work = temp("download");
        let good = release(Install::Deb, &[7; 200_000]);
        let progress = Progress::default();
        let ready = prepare(&good, Install::Deb, &work, &progress).unwrap();
        assert_eq!(std::fs::read(&ready.path).unwrap(), vec![7; 200_000]);
        assert_eq!(progress.done.load(Ordering::Relaxed), 200_000);

        let mut bad = release(Install::Deb, b"tampered");
        bad.assets[0].sha256 = "00".repeat(32);
        let error = prepare(&bad, Install::Deb, &work, &Progress::default()).unwrap_err();
        assert!(error.to_string().contains("damaged"), "{error}");
        assert!(!ready.path.exists(), "a bad download must be deleted");
        std::fs::remove_dir_all(work).unwrap();
    }

    #[test]
    fn unpacks_a_portable_update() {
        let work = temp("portable");
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("Ambiton.exe", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"new").unwrap();
        let data = zip.finish().unwrap().into_inner();
        let r = release(Install::Portable, &data);
        let ready = prepare(&r, Install::Portable, &work, &Progress::default()).unwrap();
        assert_eq!(
            std::fs::read(ready.path.join("Ambiton.exe")).unwrap(),
            b"new"
        );
        std::fs::remove_dir_all(work).unwrap();
    }

    #[test]
    fn scripts_quote_paths_and_restart() {
        let work = Path::new("/w");
        let make = |install, path: &str, exe: &str| {
            let path = path.into();
            script(&Ready { install, path }, Path::new(exe), 7, work)
        };
        let s = make(Install::Deb, "/it's/a.deb", "/opt/ambiton/ambiton");
        assert!(s.contains("kill -0 7 "));
        assert!(s.contains("install -y --no-install-recommends '/it'\\''s/a.deb'; then"));
        // Windows would join this path with a backslash.
        let marker = sh_quote(&failed_marker(work));
        assert!(s.contains(&format!("then touch {marker}; fi")));
        assert!(s.contains("'/opt/ambiton/ambiton' >/dev/null"));
        assert!(make(Install::Rpm, "/a.rpm", "/x").contains("pkexec dnf install -y '/a.rpm'"));
        let s = make(Install::Portable, "it's", "app/Ambiton.exe");
        assert!(s.contains("Wait-Process -Id 7"));
        assert!(s.contains("robocopy 'it''s' 'app' /E /XF build.txt "));
        let number = ps_quote(&Path::new("it's").join("build.txt"));
        assert!(s.contains(&format!(
            "}} else {{\r\nCopy-Item -LiteralPath {number} -Destination 'app'\r\n}}"
        )));
        assert!(s.contains("Start-Process -FilePath 'app/Ambiton.exe'"));
        assert!(
            make(Install::Setup, "s.exe", "x")
                .ends_with("Start-Process -FilePath 's.exe' -ArgumentList '/P','/R'\r\n")
        );
    }

    /// Runs the real script with a stand-in for `pkexec`.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_linux_script_installs_restarts_and_reports_a_failure() {
        for (exit_code, failed) in [(0, false), (1, true)] {
            let work = temp(&format!("script-{exit_code}"));
            let program = |name: &str, text: String| {
                use std::os::unix::fs::PermissionsExt;
                let path = work.join(name);
                std::fs::write(&path, text).unwrap();
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
                path
            };
            let (log, started) = (work.join("log"), work.join("started"));
            program(
                "pkexec",
                format!(
                    "#!/bin/sh\necho \"$@\" > '{}'\nexit {exit_code}\n",
                    log.display()
                ),
            );
            let exe = program("app", format!("#!/bin/sh\ntouch '{}'\n", started.display()));
            let ready = Ready {
                install: Install::Deb,
                path: work.join("it's.deb"),
            };
            let mut closed = Command::new("true").spawn().unwrap();
            let pid = closed.id();
            closed.wait().unwrap();
            let update = program("apply-update.sh", script(&ready, &exe, pid, &work));
            let path = format!("{}:{}", work.display(), std::env::var("PATH").unwrap());
            Command::new("sh")
                .arg(&update)
                .env("PATH", path)
                .status()
                .unwrap();
            for _ in 0..100 {
                if started.exists() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            assert!(started.exists(), "Ambiton must start again");
            assert!(std::fs::read_to_string(log).unwrap().contains("it's.deb"));
            assert_eq!(failed_marker(&work).exists(), failed);
            std::fs::remove_dir_all(work).unwrap();
        }
    }

    #[test]
    fn leftovers_go_unless_an_update_is_running() {
        let work = temp("leftovers");
        for build in ["build-5", "build-7", "build-9"] {
            std::fs::create_dir(work.join(build)).unwrap();
        }
        std::fs::write(work.join("apply-update.sh"), "").unwrap();
        let now = SystemTime::now();
        remove_leftovers(&work, 7, now);
        assert!(work.join("build-5").exists());
        remove_leftovers(&work, 7, now + APPLY_GRACE * 2);
        assert!(!work.join("build-5").exists() && !work.join("build-7").exists());
        assert!(work.join("build-9").exists());
        std::fs::remove_dir_all(work).unwrap();
    }
}
