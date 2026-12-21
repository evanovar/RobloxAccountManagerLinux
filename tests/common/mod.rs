use anyhow::Result;
use evanovar_ram::storage::Store;
use tempfile::TempDir;

pub fn temporary_store() -> Result<(TempDir, Store)> {
    let tmp = tempfile::tempdir()?;
    let db = Store::open(tmp.path().join("ram"))?;
    Ok((tmp, db))
}
