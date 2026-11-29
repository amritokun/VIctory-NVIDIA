//! Getting `victory.exe`: the newest release's (Stable), or built here from the newest `main`
//! (Latest), and victory.exe's own downloads (NVIDIA's, AMD's and Microsoft's files).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::config::{Channel, channel_dir, launcher_dir, victory_exe};
use crate::task::{Reporter, output_line};

pub const REPO: &str = "trustno1-coder/VIctory-NVIDIA";
const UA: &str = concat!("victory-launcher/", env!("CARGO_PKG_VERSION"));

/// What is newest on GitHub for a channel.
#[derive(Clone, Debug)]
pub struct Latest {
    /// The release's tag, or main's commit (short).
    pub version: String,
    /// `2026-11-26`.
    pub date: String,
    /// The release's `victory.exe`, or main's source archive.
    pub url: String,
    /// The release asset's SHA-256, where GitHub gives it.
    pub sha256: Option<String>,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    published_at: Option<String>,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
}

#[derive(Deserialize)]
struct CommitInfo {
    sha: String,
    commit: CommitBody,
}

#[derive(Deserialize)]
struct CommitBody {
    committer: Option<Who>,
}

#[derive(Deserialize)]
struct Who {
    date: Option<String>,
}

/// Checked against the certificates Windows trusts (as a browser is), so that a PC whose
/// antivirus or network inspects HTTPS still downloads.
fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .user_agent(UA)
        .build()
        .into()
}

fn get_json<T: serde::de::DeserializeOwned>(url: &str) -> Result<T> {
    let mut resp = agent()
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .with_context(|| format!("asking GitHub ({url})"))?;
    resp.body_mut()
        .read_json::<T>()
        .context("reading GitHub's answer")
}

pub fn latest(channel: Channel) -> Result<Latest> {
    match channel {
        Channel::Stable => {
            let r: Release = get_json(&format!(
                "https://api.github.com/repos/{REPO}/releases/latest"
            ))?;
            let asset = r
                .assets
                .into_iter()
                .find(|a| a.name.eq_ignore_ascii_case("victory.exe"))
                .context("the newest release has no victory.exe")?;
            Ok(Latest {
                version: r.tag_name,
                date: day(r.published_at.as_deref()),
                url: asset.browser_download_url,
                sha256: asset
                    .digest
                    .and_then(|d| d.strip_prefix("sha256:").map(str::to_ascii_lowercase)),
            })
        }
        Channel::Main => {
            let c: CommitInfo =
                get_json(&format!("https://api.github.com/repos/{REPO}/commits/main"))?;
            Ok(Latest {
                version: c.sha.chars().take(8).collect(),
                date: day(c.commit.committer.and_then(|w| w.date).as_deref()),
                url: format!("https://codeload.github.com/{REPO}/zip/{}", c.sha),
                sha256: None,
            })
        }
    }
}

fn day(iso: Option<&str>) -> String {
    iso.map(|d| d.chars().take(10).collect())
        .unwrap_or_default()
}

/// Downloads `url` to `to`, with progress, checking `sha256` where given.
fn download(r: &Reporter, url: &str, to: &Path, sha256: Option<&str>) -> Result<()> {
    let resp = agent()
        .get(url)
        .call()
        .with_context(|| format!("downloading {url}"))?;
    let total = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    let mut reader = resp.into_body().into_with_config().limit(2 << 30).reader();
    let part = to.with_extension("part");
    let mut file =
        std::fs::File::create(&part).with_context(|| format!("creating {}", part.display()))?;
    let (mut hash, mut done, mut buf) = (Sha256::new(), 0u64, vec![0u8; 1 << 16]);
    loop {
        let n = reader.read(&mut buf).context("downloading")?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])?;
        hash.update(&buf[..n]);
        done += n as u64;
        r.progress(total.map(|t| done as f32 / t.max(1) as f32));
    }
    file.flush()?;
    drop(file);
    if let Some(want) = sha256 {
        let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if got != want {
            let _ = std::fs::remove_file(&part);
            bail!("the download is damaged (SHA-256 {got}, expected {want}); try again");
        }
        r.line(format!("SHA-256 checked: {got}"));
    }
    std::fs::rename(&part, to).with_context(|| format!("moving it to {}", to.display()))?;
    Ok(())
}

/// Puts a new `victory.exe` in place for `channel`, keeping the one before as
/// `victory.prev.exe` (Updates, "go back").
fn put_in_place(channel: Channel, new_exe: &Path, version: &str) -> Result<()> {
    let dir = channel_dir(channel);
    let exe = victory_exe(channel);
    if exe.is_file() {
        let _ = std::fs::copy(&exe, dir.join("victory.prev.exe"));
        let _ = std::fs::copy(dir.join("version.txt"), dir.join("version.prev.txt"));
    }
    std::fs::copy(new_exe, &exe)
        .with_context(|| format!("replacing {} (is the game still running?)", exe.display()))?;
    std::fs::write(dir.join("version.txt"), version)?;
    Ok(())
}

/// Installs or updates `channel` to `latest`.
pub fn install(r: &Reporter, channel: Channel, latest: &Latest) -> Result<()> {
    let dir = channel_dir(channel);
    std::fs::create_dir_all(&dir)?;
    match channel {
        Channel::Stable => {
            r.step(format!("Downloading victory.exe {}", latest.version));
            let tmp = dir.join("victory.download.exe");
            download(r, &latest.url, &tmp, latest.sha256.as_deref())?;
            put_in_place(channel, &tmp, &latest.version)?;
            let _ = std::fs::remove_file(tmp);
        }
        Channel::Main => {
            let cargo = cargo().context(
                "no Rust (cargo) on this PC: install the build tools from Updates first",
            )?;
            let src_root = launcher_dir().join("src");
            std::fs::create_dir_all(&src_root)?;
            r.step(format!("Downloading main ({})", latest.version));
            let zip = src_root.join("main.zip");
            download(r, &latest.url, &zip, None)?;
            r.step("Unpacking");
            let tree = src_root.join("tree");
            if tree.exists() {
                std::fs::remove_dir_all(&tree)
                    .with_context(|| format!("clearing {}", tree.display()))?;
            }
            let mut archive = zip::ZipArchive::new(std::fs::File::open(&zip)?)
                .context("reading the source archive")?;
            archive
                .extract(&tree)
                .context("unpacking the source archive")?;
            let _ = std::fs::remove_file(&zip);
            // codeload puts everything in one folder, `VIctory-NVIDIA-<sha>`.
            let repo = std::fs::read_dir(&tree)?
                .filter_map(Result::ok)
                .map(|e| e.path())
                .find(|p| p.join("Cargo.toml").is_file())
                .context("the source archive has no Cargo.toml")?;
            // The Rust version rust-toolchain.toml asks for (rustup fetches it once).
            let rustup = cargo.with_file_name(if cfg!(windows) {
                "rustup.exe"
            } else {
                "rustup"
            });
            if rustup.is_file() {
                r.step("Getting the Rust version the repository asks for");
                if let Err(e) = r.run(
                    Command::new(&rustup)
                        .args(["toolchain", "install"])
                        .current_dir(&repo),
                    |_| {},
                ) {
                    r.line(format!("(rustup: {e:#}; the build tries anyway)"));
                }
            }
            r.step("Building victory.exe (cargo build --release --locked -p victory)");
            // The build folder stays between updates, so later builds only redo what changed.
            let target = launcher_dir().join("target");
            let mut built = 0u32;
            r.run(
                Command::new(&cargo)
                    .args(["build", "--release", "--locked", "-p", "victory"])
                    .current_dir(&repo)
                    .env("CARGO_TARGET_DIR", &target)
                    .env("CARGO_TERM_COLOR", "never")
                    .env("CARGO_TERM_PROGRESS_WHEN", "never"),
                |line| {
                    if line.trim_start().starts_with("Compiling") {
                        built += 1;
                        // About 450 crates the first time; a rough bar is better than none.
                        r.progress(Some((built as f32 / 450.0).min(0.97)));
                    }
                },
            )?;
            let exe = target.join("release").join("victory.exe");
            anyhow::ensure!(exe.is_file(), "the build did not make {}", exe.display());
            put_in_place(channel, &exe, &latest.version)?;
        }
    }
    r.progress(Some(1.0));
    r.line(format!(
        "victory.exe {} is in {}",
        latest.version,
        dir.display()
    ));
    Ok(())
}

/// Puts `victory.prev.exe` back.
pub fn restore_previous(channel: Channel) -> Result<()> {
    let dir = channel_dir(channel);
    let (exe, prev) = (dir.join("victory.exe"), dir.join("victory.prev.exe"));
    anyhow::ensure!(prev.is_file(), "there is no previous version");
    let (ver, prev_ver) = (dir.join("version.txt"), dir.join("version.prev.txt"));
    // Swapped, so that going back can be undone the same way.
    let swap = dir.join("victory.swap.exe");
    std::fs::rename(&exe, &swap)
        .context("moving the current victory.exe (is the game running?)")?;
    std::fs::rename(&prev, &exe)?;
    std::fs::rename(&swap, &prev)?;
    let (a, b) = (
        std::fs::read_to_string(&ver).unwrap_or_default(),
        std::fs::read_to_string(&prev_ver).unwrap_or_default(),
    );
    std::fs::write(&ver, b)?;
    std::fs::write(&prev_ver, a)?;
    Ok(())
}

/// `cargo`, on the PATH or where rustup puts it (a PATH changed by an install made from here
/// reaches only programs started after it).
pub fn cargo() -> Option<PathBuf> {
    let name = if cfg!(windows) { "cargo.exe" } else { "cargo" };
    let mut places: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).map(|d| d.join(name)).collect())
        .unwrap_or_default();
    if let Some(home) = std::env::var_os("CARGO_HOME") {
        places.push(Path::new(&home).join("bin").join(name));
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        places.push(Path::new(&home).join(".cargo").join("bin").join(name));
    }
    places.into_iter().find(|p| p.is_file())
}

pub fn cargo_version() -> Option<String> {
    output_line(&cargo()?, &["--version"])
}

/// Rust (rustup) and Visual Studio's C++ build tools, through winget. Each asks Windows for
/// permission itself; the Rust version the repository wants is fetched by the first build.
pub fn install_build_tools(r: &Reporter) -> Result<()> {
    let winget = |args: &[&str]| -> Result<()> {
        r.run(
            Command::new("winget").args(args).args([
                "--accept-package-agreements",
                "--accept-source-agreements",
                "--disable-interactivity",
            ]),
            |_| {},
        )
    };
    r.step("Installing Visual Studio C++ build tools (winget, a few GB)");
    winget(&[
        "install",
        "-e",
        "--id",
        "Microsoft.VisualStudio.2022.BuildTools",
        "--override",
        "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended",
    ])
    .or_else(|e| already_installed(r, e))?;
    r.step("Installing Rust (rustup, winget)");
    winget(&["install", "-e", "--id", "Rustlang.Rustup"]).or_else(|e| already_installed(r, e))?;
    anyhow::ensure!(
        cargo().is_some(),
        "Rust was installed but cargo was not found; restart the launcher"
    );
    Ok(())
}

/// winget ends with an error code when the package is already there; the rest of the steps
/// still run and the final check says whether it worked.
fn already_installed(r: &Reporter, e: anyhow::Error) -> Result<()> {
    r.line(format!("(winget: {e:#}; carrying on)"));
    Ok(())
}

/// One of victory.exe's own commands (`get-dlss`, `get-fsr`, `get-d3d12`, `get-mfg`,
/// `clear-shaders`, `preload <folder>`), its output shown.
pub fn victory_command(r: &Reporter, channel: Channel, args: &[String]) -> Result<()> {
    let exe = victory_exe(channel);
    anyhow::ensure!(exe.is_file(), "victory.exe is not installed");
    r.step(format!("victory {}", args.join(" ")));
    r.run(
        Command::new(&exe)
            .args(args)
            .current_dir(channel_dir(channel)),
        |_| {},
    )
}

/// Whether this PC needs Microsoft's newer Direct3D 12 beside victory.exe: Windows 10, or a
/// shader model under 6.6 (`victory shader-model`), as `play.rs` decides.
pub fn needs_d3d12(channel: Channel) -> bool {
    if crate::system::windows_build().is_some_and(|b| b < 22000) {
        return true;
    }
    let model = output_line(&victory_exe(channel), &["shader-model"]);
    !model
        .as_deref()
        .and_then(|m| m.split_once('.'))
        .is_some_and(|(a, b)| {
            (a.parse::<u32>().unwrap_or(0), b.parse::<u32>().unwrap_or(0)) >= (6, 6)
        })
}

#[cfg(test)]
mod tests {
    /// Asks GitHub (network): `cargo test -- --ignored`.
    #[test]
    #[ignore = "asks GitHub: needs the network"]
    fn github_answers() {
        let stable = super::latest(crate::config::Channel::Stable).unwrap();
        assert!(stable.url.ends_with("victory.exe"), "{stable:?}");
        let main = super::latest(crate::config::Channel::Main).unwrap();
        assert_eq!(main.version.len(), 8, "{main:?}");
    }
}
