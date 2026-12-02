use nu_plugin::EngineInterface;
use nu_protocol::LabeledError;
use std::path::PathBuf;

/// Resolve a path string to an absolute `PathBuf`.
///
/// Uses the engine's current directory when available, falling back to
/// `std::env::current_dir()` for contexts where `$env.PWD` is not set
/// (e.g. integration test harnesses).
pub fn resolve_path(raw: &str, engine: &EngineInterface) -> Result<PathBuf, LabeledError> {
    let p = PathBuf::from(raw);
    if p.is_absolute() {
        return Ok(p);
    }
    let cwd = engine
        .get_current_dir()
        .or_else(|_| std::env::current_dir().map(|p| p.to_string_lossy().into_owned()))
        .map_err(|e| LabeledError::new(e.to_string()))?;
    Ok(PathBuf::from(cwd).join(p))
}
