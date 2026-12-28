//! Finding Stockfish on this computer, and fetching the official build when there is none.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

use sha2::{Digest, Sha256};

use crate::system;

/// The official Stockfish 19 release for 64-bit Windows, pinned by checksum.
const URL: &str =
    "https://github.com/official-stockfish/Stockfish/releases/download/sf_19/stockfish-windows-x86-64-universal.zip";
const SHA256: &str = "3c8bf1f9ea66a09350a40df4f632288285ac206d99f33ab5842c408fc30b48a7";
const PROGRAM: &str = "stockfish/stockfish-windows-x86-64-universal.exe";

/// Whether a file name looks like a Stockfish program.
fn is_engine_name(name: &str) -> bool {
    let name = name.to_lowercase();
    name.starts_with("stockfish") && if cfg!(windows) { name.ends_with(".exe") } else { !name.contains('.') }
}

/// Stockfish from the environment, `PATH`, or the folders people unpack it into.
pub fn find(data_dir: &Path) -> Option<String> {
    let named = env::var_os("STOCKFISH_PATH").map(PathBuf::from).filter(|p| p.is_file());
    // The Blood version of this app downloads the same program into its own folder.
    let mut places = vec![data_dir.join("engine"), data_dir.with_file_name("chess-tutor").join("engine")];
    if let Some(home) = env::home_dir() {
        places.extend(["Downloads", "Desktop", "Documents", "stockfish"].map(|d| home.join(d)));
    }
    let shared: &[&str] = if cfg!(windows) { &["C:/Program Files/Stockfish", "C:/stockfish"] } else { &["/usr/games"] };
    places.extend(shared.iter().map(PathBuf::from));
    let found = named
        .or_else(|| system::which(&[if cfg!(windows) { "stockfish.exe" } else { "stockfish" }]))
        .or_else(|| places.iter().find_map(|p| search(p, 2)))?;
    Some(found.to_string_lossy().into_owned())
}

/// Looks in `dir`, and `depth` levels down through folders named after Stockfish.
fn search(dir: &Path, depth: u32) -> Option<PathBuf> {
    let entries: Vec<PathBuf> = fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).collect();
    let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if let Some(hit) = entries.iter().find(|p| is_engine_name(&name(p)) && p.is_file()) {
        return Some(hit.clone());
    }
    let depth = depth.checked_sub(1)?;
    let folders = entries.iter().filter(|p| name(p).to_lowercase().contains("stockfish") && p.is_dir());
    folders.into_iter().find_map(|p| search(p, depth))
}

/// Downloads, checks and unpacks Stockfish into `data_dir`, giving the program's path.
pub fn install(data_dir: &Path) -> Result<String, String> {
    let failed = |e: &dyn std::fmt::Display| format!("Could not install Stockfish: {e}.");
    let reply = system::web(Duration::from_secs(900)).get(URL).call().map_err(|e| failed(&e))?;
    if !reply.status().is_success() {
        return Err(failed(&format!("the server answered {}", reply.status())));
    }
    let zip = reply.into_body().into_with_config().limit(400_000_000).read_to_vec().map_err(|e| failed(&e))?;
    let program = unpack(&zip, SHA256, &data_dir.join("engine")).map_err(|e| failed(&e))?;
    Ok(program.to_string_lossy().into_owned())
}

fn unpack(zip: &[u8], sha256: &str, dir: &Path) -> io::Result<PathBuf> {
    let sum: String = Sha256::digest(zip).iter().map(|b| format!("{b:02x}")).collect();
    if sum != sha256 {
        return Err(io::Error::other("the download did not match its checksum"));
    }
    let mut archive = zip::ZipArchive::new(io::Cursor::new(zip))?;
    let mut packed = archive.by_name(PROGRAM)?;
    let program = dir.join(PROGRAM);
    fs::create_dir_all(program.parent().unwrap_or(dir))?;
    io::copy(&mut packed, &mut fs::File::create(&program)?)?;
    Ok(program)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_download_with_the_wrong_checksum_is_refused() {
        let error = unpack(b"not stockfish", SHA256, Path::new("/nowhere")).unwrap_err();
        assert!(error.to_string().contains("checksum"));
    }

    #[test]
    fn only_programs_named_after_stockfish_count() {
        assert!(is_engine_name(if cfg!(windows) { "Stockfish-19.exe" } else { "stockfish-19" }));
        assert!(!is_engine_name("stockfish.zip"));
        assert!(!is_engine_name("fish.exe"));
    }
}
