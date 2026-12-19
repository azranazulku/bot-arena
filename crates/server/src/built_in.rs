use std::error::Error;
use std::fs;
use std::path::Path;

use arena_store::{BotFiles, NewBot, Store, hash};

/// Adds every `.elf` file in `dir` to the ladder as a built-in bot, so that there is always
/// somebody to play against.
pub async fn add_built_in_bots(
    store: &Store,
    files: &BotFiles,
    dir: &Path,
) -> Result<(), Box<dyn Error>> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        let Some(name) = path.file_stem().and_then(|name| name.to_str()) else {
            continue;
        };
        if path.extension().is_none_or(|extension| extension != "elf") {
            continue;
        }
        let program = fs::read(&path)?;
        let bot = NewBot {
            name,
            sha256: hash(&program),
            size: i32::try_from(program.len())?,
        };
        let save = async { files.save(&program).map(drop) };
        store.set_built_in_bot(bot, save).await?;
    }
    Ok(())
}
