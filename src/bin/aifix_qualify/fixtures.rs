// SPDX-License-Identifier: Apache-2.0

use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn read(path: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

pub fn write(path: &Path, value: &Value) -> Result<()> {
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    Ok(fs::write(path, bytes)?)
}

pub fn sha(path: &Path) -> Result<String> {
    let output = Command::new("sha256sum")
        .arg("--zero")
        .arg("--")
        .arg(path)
        .output()?;
    let digest = output
        .stdout
        .get(..64)
        .filter(|bytes| output.status.success() && bytes.iter().all(u8::is_ascii_hexdigit))
        .ok_or_else(|| io::Error::other(format!("Cannot hash {}", path.display())))?;
    Ok(std::str::from_utf8(digest)?.into())
}

pub fn copy_tree(source: &Path, destination: &Path) -> Result<()> {
    fs::create_dir(destination)?;
    for item in fs::read_dir(source)? {
        let item = item?;
        let output = destination.join(item.file_name());
        if item.file_type()?.is_dir() {
            copy_tree(&item.path(), &output)?;
        } else if item.file_type()?.is_file() {
            fs::copy(item.path(), output)?;
        } else {
            return Err(format!("Unsupported fixture entry {}", item.path().display()).into());
        }
    }
    Ok(())
}

pub fn inventory(root: &Path) -> Result<BTreeMap<String, String>> {
    fn collect(root: &Path, folder: &Path, files: &mut BTreeMap<String, String>) -> Result<()> {
        for item in fs::read_dir(folder)? {
            let item = item?;
            let path = item.path();
            if item.file_type()?.is_dir() {
                collect(root, &path, files)?;
            } else if item.file_type()?.is_file() {
                let key = path
                    .strip_prefix(root)?
                    .to_str()
                    .ok_or("Non-UTF-8 fixture path")?;
                files.insert(key.into(), sha(&path)?);
            } else {
                return Err(format!("Unsupported inventory entry {}", path.display()).into());
            }
        }
        Ok(())
    }
    let mut files = BTreeMap::new();
    collect(root, root, &mut files)?;
    Ok(files)
}

pub fn document(folder: &Path) -> Result<PathBuf> {
    let mut documents = Vec::new();
    for item in fs::read_dir(folder)? {
        let item = item?;
        if item.path().extension().is_some_and(|ext| ext == "md") && item.file_type()?.is_file() {
            documents.push(item.path());
        }
    }
    match documents.as_slice() {
        [path] => Ok(path.clone()),
        _ => Err(format!("Expected one source document in {}", folder.display()).into()),
    }
}

pub fn checkpoint_prefix(source: &Path) -> Result<String> {
    let stem = source
        .file_stem()
        .and_then(|stem| stem.to_str())
        .ok_or("Invalid source name")?;
    Ok(format!("{stem}_messages.v10.checkpoint"))
}

pub fn copy_input(
    source: &Path,
    destination: &Path,
    include_checkpoint: bool,
    include_receipts: bool,
) -> Result<BTreeMap<String, String>> {
    fs::create_dir(destination)?;
    let source_name = source
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Invalid source name")?;
    fs::copy(source, destination.join(source_name))?;
    let mut preserved = BTreeMap::from([(source_name.into(), sha(source)?)]);
    if include_checkpoint {
        let prefix = checkpoint_prefix(source)?;
        let folder = source.parent().ok_or("Missing source directory")?;
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str().filter(|name| name.starts_with(&prefix)) else {
                continue;
            };
            if name.ends_with(".json") && entry.file_type()?.is_file() {
                fs::copy(entry.path(), destination.join(name))?;
                preserved.insert(name.into(), sha(&entry.path())?);
            } else if include_receipts
                && name == format!("{prefix}.diagnostic-receipts")
                && entry.file_type()?.is_dir()
            {
                copy_tree(&entry.path(), &destination.join(name))?;
            }
        }
        if !preserved.contains_key(&format!("{prefix}.json")) {
            return Err("A compatible checkpoint is required".into());
        }
    }
    Ok(preserved)
}

pub fn run(command: &mut Command, log: &Path) -> Result<i32> {
    let file = fs::File::create(log)?;
    let status = command
        .stdout(Stdio::from(file.try_clone()?))
        .stderr(Stdio::from(file))
        .status()?;
    Ok(status.code().unwrap_or(-1))
}

pub fn output_directory(path: &Path) -> Result<PathBuf> {
    fs::create_dir(path)?;
    Ok(path.canonicalize()?)
}
