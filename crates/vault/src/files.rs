use std::collections::BTreeSet;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::str::FromStr;
#[cfg(unix)]
use std::time::Duration;
use std::time::SystemTime;

use sha2::{Digest, Sha256};
use tempfile::{NamedTempFile, TempPath};
use thiserror::Error;

use crate::VaultPath;

/// The SHA-256 of a file's exact bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ContentHash([u8; 32]);

impl ContentHash {
    pub fn of(bytes: &[u8]) -> Self {
        Self(Sha256::digest(bytes).into())
    }
}

impl fmt::Display for ContentHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("not a SHA-256 hash")]
pub struct ParseHashError;

impl FromStr for ContentHash {
    type Err = ParseHashError;

    fn from_str(hex: &str) -> Result<Self, Self::Err> {
        if hex.len() != 64 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(ParseHashError);
        }
        let mut hash = [0; 32];
        for (index, byte) in hash.iter_mut().enumerate() {
            let pair = &hex[index * 2..index * 2 + 2];
            *byte = u8::from_str_radix(pair, 16).map_err(|_| ParseHashError)?;
        }
        Ok(Self(hash))
    }
}

#[derive(Debug, Error)]
pub enum VaultError {
    #[error("{0} changed on disk")]
    Stale(VaultPath),
    /// Two other writes raced this one. The vault holds one and `kept` holds the other.
    #[error("{path} changed on disk while it was being saved; one version is in {kept}")]
    Raced { path: VaultPath, kept: PathBuf },
    #[error("{0} already exists")]
    Exists(VaultPath),
    #[error("{0} is a symbolic link, or is inside one")]
    Symlink(VaultPath),
    #[error("cancelled")]
    Cancelled,
    #[error("could not watch the vault")]
    Watch(#[from] notify::Error),
    #[error(transparent)]
    Io(#[from] io::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Folder,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: VaultPath,
    pub kind: EntryKind,
    pub bytes: u64,
    /// When the file last changed, if known. Unix keeps a time for this that programs cannot set,
    /// unlike the modification time.
    pub changed: Option<SystemTime>,
    /// Whether the content is only in cloud storage, so that reading it downloads it.
    pub online_only: bool,
}

#[derive(Debug, Default)]
pub struct Scan {
    /// In path order.
    pub entries: Vec<Entry>,
    /// Symbolic links, names that are not valid vault paths, and anything unreadable.
    pub skipped: Vec<PathBuf>,
}

/// An open vault folder.
#[derive(Debug, Clone)]
pub struct Vault {
    root: PathBuf,
}

impl Vault {
    pub fn open(root: &Path) -> Result<Self, VaultError> {
        let root = root.canonicalize()?;
        if !root.is_dir() {
            return Err(io::Error::from(io::ErrorKind::NotADirectory).into());
        }
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Lists every file and folder except hidden ones.
    pub fn scan(&self) -> Result<Scan, VaultError> {
        self.scan_with(&mut |_| true)
    }

    /// Like [`Self::scan`], calling `keep_going` with the number of entries found so far. Fails
    /// with [`VaultError::Cancelled`] once it returns false.
    pub fn scan_with(&self, keep_going: &mut dyn FnMut(usize) -> bool) -> Result<Scan, VaultError> {
        let mut scan = Scan::default();
        let mut folders = vec![self.root.clone()];
        while let Some(folder) = folders.pop() {
            let children = match fs::read_dir(&folder) {
                Ok(children) => children,
                Err(error) if folder == self.root => return Err(error.into()),
                Err(_) => {
                    scan.skipped.push(folder);
                    continue;
                }
            };
            for child in children {
                if !keep_going(scan.entries.len()) {
                    return Err(VaultError::Cancelled);
                }
                let Ok(child) = child else {
                    scan.skipped.push(folder.clone());
                    continue;
                };
                if child.file_name().as_encoded_bytes().starts_with(b".") {
                    continue;
                }
                let fs_path = child.path();
                // Does not follow links.
                let (Ok(meta), Some(path)) =
                    (child.metadata(), VaultPath::from_fs(&self.root, &fs_path))
                else {
                    scan.skipped.push(fs_path);
                    continue;
                };
                let kind = if meta.is_dir() {
                    folders.push(fs_path);
                    EntryKind::Folder
                } else if meta.is_file() {
                    EntryKind::File
                } else {
                    scan.skipped.push(fs_path);
                    continue;
                };
                let changed = changed(&meta);
                let online_only = online_only(&meta);
                scan.entries.push(Entry { path, kind, bytes: meta.len(), changed, online_only });
            }
        }
        scan.entries.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(scan)
    }

    /// What [`Self::scan`] would list at `path`, whose spelling must match the disk's exactly.
    pub fn find(&self, path: &VaultPath) -> Option<Entry> {
        let fs_path = self.resolve(path).ok()?;
        let meta = fs::symlink_metadata(&fs_path).ok()?;
        // On a case-insensitive disk, other spellings lead to the same file.
        let real = VaultPath::from_fs(&self.root, &fs_path.canonicalize().ok()?)?;
        let kind = if meta.is_dir() {
            EntryKind::Folder
        } else if meta.is_file() {
            EntryKind::File
        } else {
            return None;
        };
        (real == *path && !path.is_hidden()).then(|| Entry {
            path: real,
            kind,
            bytes: meta.len(),
            changed: changed(&meta),
            online_only: online_only(&meta),
        })
    }

    pub fn read(&self, path: &VaultPath) -> Result<Vec<u8>, VaultError> {
        Ok(fs::read(self.resolve(path)?)?)
    }

    /// Writes a new file, creating its parent folders. Fails if the path is taken.
    pub fn create(&self, path: &VaultPath, bytes: &[u8]) -> Result<(), VaultError> {
        self.write(&FileWrite { path, bytes, expected: None })
    }

    /// Replaces a file's content if it still matches `expected`.
    ///
    /// On macOS and Linux a write that lands between the check and the replacement is detected and
    /// put back. Other systems, and filesystems without an atomic swap, leave a brief race.
    pub fn replace(
        &self,
        path: &VaultPath,
        bytes: &[u8],
        expected: ContentHash,
    ) -> Result<(), VaultError> {
        self.write(&FileWrite { path, bytes, expected: Some(expected) })
    }

    fn write(&self, write: &FileWrite<'_>) -> Result<(), VaultError> {
        let (target, temp) = self.stage(write)?;
        temp.as_file().sync_all()?;
        commit(write, &target, temp.into_temp_path())?;
        sync_parent(&target)?;
        Ok(())
    }

    /// Makes several writes, as `create` and `replace` do but waiting for the disk only twice in
    /// all. Returns the result of each. They are not atomic together.
    pub fn write_all(&self, writes: &[FileWrite<'_>]) -> Vec<Result<(), VaultError>> {
        let staged: Vec<_> = writes
            .iter()
            .map(|write| {
                let (target, temp) = self.stage(write)?;
                hand_to_disk(temp.as_file())?;
                // Programs can only have so many files open.
                Ok((target, temp.into_temp_path()))
            })
            .collect();
        // No file may replace another until its content is safe.
        let safe = self.flush_disk();
        let mut parents = BTreeSet::new();
        let mut results: Vec<_> = writes
            .iter()
            .zip(staged)
            .map(|(write, staged): (_, Result<_, VaultError>)| {
                let (target, temp) = staged?;
                if let Err(error) = &safe {
                    return Err(io::Error::from(error.kind()).into());
                }
                commit(write, &target, temp)?;
                parents.extend(target.parent().map(Path::to_owned));
                Ok(())
            })
            .collect();
        if let Err(error) = self.flush_folders(&parents) {
            for result in results.iter_mut().filter(|result| result.is_ok()) {
                *result = Err(io::Error::from(error.kind()).into());
            }
        }
        results
    }

    /// Prepares the content for a write in a temporary file.
    fn stage(&self, write: &FileWrite<'_>) -> Result<(PathBuf, NamedTempFile), VaultError> {
        let FileWrite { path, bytes, expected } = write;
        let target = self.resolve(path)?;
        let Some(expected) = expected else {
            create_parent(&target)?;
            return Ok((target, self.temp_file(bytes)?));
        };
        check_current(&target, path, *expected)?;
        let permissions = fs::metadata(&target)?.permissions();
        if permissions.readonly() {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied).into());
        }
        let temp = self.temp_file(bytes)?;
        temp.as_file().set_permissions(permissions)?;
        Ok((target, temp))
    }

    fn flush_folders(&self, folders: &BTreeSet<PathBuf>) -> io::Result<()> {
        // Windows cannot open folders for this and does not need it.
        if cfg!(unix) {
            for folder in folders {
                hand_to_disk(&File::open(folder)?)?;
            }
        }
        self.flush_disk()
    }

    /// Waits until everything given to `hand_to_disk` would survive a loss of power.
    fn flush_disk(&self) -> io::Result<()> {
        // Elsewhere, `hand_to_disk` has waited already.
        if cfg!(target_os = "macos") { File::open(&self.root)?.sync_all() } else { Ok(()) }
    }

    /// Moves a file or folder, creating parent folders. Fails if the destination is taken.
    pub fn rename(&self, from: &VaultPath, to: &VaultPath) -> Result<(), VaultError> {
        let (source, target) = (self.resolve(from)?, self.resolve(to)?);
        create_parent(&target)?;
        // On a case-insensitive disk, `a.md` and `A.md` are one file and the move is safe.
        let same_file = matches!(
            (source.canonicalize(), target.canonicalize()),
            (Ok(a), Ok(b)) if a == b
        );
        let moved = if same_file {
            fs::rename(&source, &target)
        } else {
            rename_no_replace(&source, &target)
        };
        moved.map_err(|error| exists_or_io(error, to))?;
        sync_parent(&source)?;
        sync_parent(&target)?;
        Ok(())
    }

    pub fn create_folder(&self, path: &VaultPath) -> Result<(), VaultError> {
        let target = self.resolve(path)?;
        create_parent(&target)?;
        fs::create_dir(&target).map_err(|error| exists_or_io(error, path))
    }

    /// Removes a file or folder with `remove`, normally [`move_to_trash`].
    pub fn trash(
        &self,
        path: &VaultPath,
        remove: fn(&Path) -> io::Result<()>,
    ) -> Result<(), VaultError> {
        let target = self.resolve(path)?;
        fs::symlink_metadata(&target)?;
        Ok(remove(&target)?)
    }

    /// Atomically writes a file in `.nomoji/`.
    pub fn write_state(&self, name: &str, bytes: &[u8]) -> Result<(), VaultError> {
        let target = self.root.join(".nomoji").join(name);
        create_parent(&target)?;
        let temp = self.temp_file(bytes)?;
        temp.as_file().sync_all()?;
        temp.persist(&target).map_err(|error| error.error)?;
        sync_parent(&target)?;
        Ok(())
    }

    /// Reads a file in `.nomoji/`. `None` if it does not exist.
    pub fn read_state(&self, name: &str) -> Result<Option<Vec<u8>>, VaultError> {
        match fs::read(self.root.join(".nomoji").join(name)) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// The files in a folder in `.nomoji/` and the folders inside it, as `read_state` names them.
    pub fn list_state(&self, folder: &str) -> Result<Vec<String>, VaultError> {
        let mut found = Vec::new();
        let mut folders = vec![folder.to_owned()];
        while let Some(folder) = folders.pop() {
            let children = match fs::read_dir(self.root.join(".nomoji").join(&folder)) {
                Ok(children) => children,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error.into()),
            };
            for child in children {
                let child = child?;
                let Ok(name) = child.file_name().into_string() else { continue };
                let name = format!("{folder}/{name}");
                if child.file_type()?.is_dir() {
                    folders.push(name);
                } else if child.file_type()?.is_file() {
                    found.push(name);
                }
            }
        }
        Ok(found)
    }

    /// Removes a folder, and those it is in, for as long as they are empty.
    pub fn remove_empty_folders(&self, path: &str) -> Result<(), VaultError> {
        let mut path = path;
        while let Ok(folder) = VaultPath::new(path) {
            // This refuses to remove a folder that holds anything.
            if fs::remove_dir(self.resolve(&folder)?).is_err() {
                break;
            }
            path = path.rsplit_once('/').map_or("", |(parent, _)| parent);
        }
        Ok(())
    }

    /// As [`Self::write_state`] for several files, waiting for the disk only twice in all.
    pub fn write_state_all(&self, files: &[(String, Vec<u8>)]) -> Result<(), VaultError> {
        if files.is_empty() {
            return Ok(());
        }
        let mut staged = Vec::new();
        for (name, bytes) in files {
            let target = self.root.join(".nomoji").join(name);
            create_parent(&target)?;
            let temp = self.temp_file(bytes)?;
            hand_to_disk(temp.as_file())?;
            staged.push((target, temp.into_temp_path()));
        }
        self.flush_disk()?;
        let mut parents = BTreeSet::new();
        for (target, temp) in staged {
            temp.persist(&target).map_err(|error| error.error)?;
            parents.extend(target.parent().map(Path::to_owned));
        }
        Ok(self.flush_folders(&parents)?)
    }

    /// Like [`Self::write_state`], but a power cut may lose or damage the file.
    pub fn write_cache(&self, name: &str, bytes: &[u8]) -> Result<(), VaultError> {
        let target = self.root.join(".nomoji").join(name);
        create_parent(&target)?;
        fs::write(target, bytes)?;
        Ok(())
    }

    /// Locks the vault against other NOMOJI processes until the file is dropped. `None` if it is
    /// already locked.
    pub fn lock(&self) -> Result<Option<File>, VaultError> {
        let target = self.root.join(".nomoji").join("lock");
        create_parent(&target)?;
        // Windows will not lock a file opened only for appending.
        let file =
            File::options().read(true).write(true).create(true).truncate(false).open(target)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(file)),
            Err(fs::TryLockError::WouldBlock) => Ok(None),
            Err(fs::TryLockError::Error(error)) => Err(error.into()),
        }
    }

    /// Removes a file in `.nomoji/`, if it exists.
    pub fn remove_state(&self, name: &str) -> Result<(), VaultError> {
        match fs::remove_file(self.root.join(".nomoji").join(name)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }

    /// The filesystem path for `path`, refusing to pass through a symbolic link.
    fn resolve(&self, path: &VaultPath) -> Result<PathBuf, VaultError> {
        let mut resolved = self.root.clone();
        for part in path.as_str().split('/') {
            resolved.push(part);
            match fs::symlink_metadata(&resolved) {
                Ok(meta) if meta.is_symlink() => return Err(VaultError::Symlink(path.clone())),
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(resolved)
    }

    /// A temporary file inside the vault, so that moving it into place is atomic.
    fn temp_file(&self, bytes: &[u8]) -> io::Result<NamedTempFile> {
        let dir = self.root.join(".nomoji").join("tmp");
        fs::create_dir_all(&dir)?;
        #[cfg_attr(not(unix), expect(unused_mut))]
        let mut builder = tempfile::Builder::new();
        #[cfg(unix)]
        builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o666));
        let mut temp = builder.tempfile_in(dir)?;
        temp.write_all(bytes)?;
        Ok(temp)
    }
}

/// Moves a file or folder to the system trash.
pub fn move_to_trash(path: &Path) -> io::Result<()> {
    #[allow(unused_mut)]
    let mut context = trash::TrashContext::new();
    // The default asks Finder to do it, which needs the user's permission.
    #[cfg(target_os = "macos")]
    {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        context.set_delete_method(DeleteMethod::NsFileManager);
    }
    context.delete(path).map_err(io::Error::other)
}

#[cfg(unix)]
fn changed(meta: &fs::Metadata) -> Option<SystemTime> {
    use std::os::unix::fs::MetadataExt;
    let seconds = Duration::from_secs(meta.ctime().try_into().ok()?);
    let nanos = Duration::from_nanos(meta.ctime_nsec().try_into().ok()?);
    SystemTime::UNIX_EPOCH.checked_add(seconds + nanos)
}

#[cfg(not(unix))]
fn changed(meta: &fs::Metadata) -> Option<SystemTime> {
    meta.modified().ok()
}

/// iCloud Drive, and other providers on macOS, leave such files without their data.
#[cfg(target_os = "macos")]
fn online_only(meta: &fs::Metadata) -> bool {
    use std::os::macos::fs::MetadataExt;
    const SF_DATALESS: u32 = 0x4000_0000;
    meta.st_flags() & SF_DATALESS != 0
}

/// OneDrive, and other providers on Windows, mark such files as slow to read.
#[cfg(windows)]
fn online_only(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
    meta.file_attributes() & FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS != 0
}

#[cfg(not(any(target_os = "macos", windows)))]
fn online_only(_meta: &fs::Metadata) -> bool {
    false
}

/// A file to write.
#[derive(Debug, Clone, Copy)]
pub struct FileWrite<'a> {
    pub path: &'a VaultPath,
    pub bytes: &'a [u8],
    /// What it must hold. `None` if there must not be one.
    pub expected: Option<ContentHash>,
}

/// Puts a staged file in place.
fn commit(write: &FileWrite<'_>, target: &Path, temp: TempPath) -> Result<(), VaultError> {
    let FileWrite { path, bytes, expected } = write;
    match expected {
        None => {
            temp.persist_noclobber(target).map_err(|error| exists_or_io(error.error, path))?;
            Ok(())
        }
        Some(expected) => swap_in(temp, target, path, *expected, ContentHash::of(bytes)),
    }
}

/// Sends a file to the disk. On macOS this does not wait for the disk to have written it, which is
/// what takes the time.
#[cfg(target_os = "macos")]
fn hand_to_disk(file: &File) -> io::Result<()> {
    Ok(rustix::fs::fsync(file)?)
}

#[cfg(not(target_os = "macos"))]
fn hand_to_disk(file: &File) -> io::Result<()> {
    file.sync_all()
}

fn exists_or_io(error: io::Error, path: &VaultPath) -> VaultError {
    match error.kind() {
        io::ErrorKind::AlreadyExists => VaultError::Exists(path.clone()),
        _ => VaultError::Io(error),
    }
}

fn hash_file(path: &Path) -> io::Result<ContentHash> {
    Ok(ContentHash::of(&fs::read(path)?))
}

fn check_current(target: &Path, path: &VaultPath, expected: ContentHash) -> Result<(), VaultError> {
    match hash_file(target) {
        Ok(found) if found == expected => Ok(()),
        Ok(_) => Err(VaultError::Stale(path.clone())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            Err(VaultError::Stale(path.clone()))
        }
        Err(error) => Err(error.into()),
    }
}

fn create_parent(target: &Path) -> io::Result<()> {
    target.parent().map_or(Ok(()), fs::create_dir_all)
}

/// Makes a rename durable. Windows cannot open folders for this and does not need it.
fn sync_parent(target: &Path) -> io::Result<()> {
    match target.parent() {
        Some(parent) if cfg!(unix) => File::open(parent)?.sync_all(),
        _ => Ok(()),
    }
}

/// Whether the filesystem lacks an atomic rename option.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn unsupported(error: rustix::io::Errno) -> bool {
    use rustix::io::Errno;
    [Errno::INVAL, Errno::NOSYS, Errno::NOTSUP, Errno::OPNOTSUPP].contains(&error)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn swap_in(
    temp: TempPath,
    target: &Path,
    path: &VaultPath,
    expected: ContentHash,
    ours: ContentHash,
) -> Result<(), VaultError> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    use rustix::io::Errno;

    let temp_path = temp.to_path_buf();
    let swap = || renameat_with(CWD, &temp_path, CWD, target, RenameFlags::EXCHANGE);
    match swap() {
        Ok(()) => {}
        Err(Errno::NOENT) => return Err(VaultError::Stale(path.clone())),
        Err(error) if unsupported(error) => {
            return replace_unswapped(temp, target, path, expected);
        }
        Err(error) => return Err(io::Error::from(error).into()),
    }
    // `temp` now holds whatever was in the vault. Dropping it deletes that file, so every path
    // below must first know what it is.
    if hash_file(&temp).is_ok_and(|found| found == expected) {
        return Ok(());
    }
    if swap().is_ok() && hash_file(&temp).is_ok_and(|found| found == ours) {
        return Err(VaultError::Stale(path.clone()));
    }
    match temp.keep() {
        Ok(kept) => Err(VaultError::Raced { path: path.clone(), kept }),
        Err(error) => Err(error.error.into()),
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn swap_in(
    temp: TempPath,
    target: &Path,
    path: &VaultPath,
    expected: ContentHash,
    _ours: ContentHash,
) -> Result<(), VaultError> {
    replace_unswapped(temp, target, path, expected)
}

fn replace_unswapped(
    temp: TempPath,
    target: &Path,
    path: &VaultPath,
    expected: ContentHash,
) -> Result<(), VaultError> {
    check_current(target, path, expected)?;
    temp.persist(target).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn rename_no_replace(source: &Path, target: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};

    match renameat_with(CWD, source, CWD, target, RenameFlags::NOREPLACE) {
        Err(error) if unsupported(error) => rename_if_absent(source, target),
        result => Ok(result?),
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn rename_no_replace(source: &Path, target: &Path) -> io::Result<()> {
    rename_if_absent(source, target)
}

fn rename_if_absent(source: &Path, target: &Path) -> io::Result<()> {
    if fs::symlink_metadata(target).is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    // Moving a folder into itself is `InvalidInput`, which `unsupported` also matches.
    fs::rename(source, target)
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;

    fn vault() -> (tempfile::TempDir, Vault) {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        (dir, vault)
    }

    fn path(raw: &str) -> VaultPath {
        VaultPath::new(raw).unwrap()
    }

    fn temp_count(vault: &Vault) -> usize {
        fs::read_dir(vault.root().join(".nomoji/tmp")).unwrap().count()
    }

    #[test]
    fn create_then_replace_keeps_exact_bytes() {
        let (_dir, vault) = vault();
        let note = path("a/b/note.md");
        let first = b"\xEF\xBB\xBFone\r\ntwo\nthree";
        vault.create(&note, first).unwrap();
        assert_eq!(vault.read(&note).unwrap(), first);
        vault.replace(&note, b"\xff\x00", ContentHash::of(first)).unwrap();
        assert_eq!(vault.read(&note).unwrap(), b"\xff\x00");
        assert_eq!(temp_count(&vault), 0);
    }

    #[test]
    fn create_never_overwrites() {
        let (_dir, vault) = vault();
        vault.create(&path("a.md"), b"first").unwrap();
        let error = vault.create(&path("a.md"), b"second").unwrap_err();
        assert!(matches!(error, VaultError::Exists(_)));
        assert_eq!(vault.read(&path("a.md")).unwrap(), b"first");
        assert_eq!(temp_count(&vault), 0);
    }

    #[test]
    fn writes_made_together_fail_alone() {
        let (_dir, vault) = vault();
        let names = ["a.md", "b.md", "x/c.md", "d.md"].map(path);
        vault.create(&names[0], b"old").unwrap();
        vault.create(&names[1], b"changed").unwrap();
        vault.create(&names[3], b"taken").unwrap();
        let old = Some(ContentHash::of(b"old"));
        let expected = [old, old, None, None];
        let writes: Vec<_> = names
            .iter()
            .zip(expected)
            .map(|(path, expected)| FileWrite { path, bytes: b"new", expected })
            .collect();
        let results = vault.write_all(&writes);
        assert!(results[0].is_ok() && results[2].is_ok());
        assert!(matches!(results[1], Err(VaultError::Stale(_))));
        assert!(matches!(results[3], Err(VaultError::Exists(_))));
        let contents = names.map(|path| vault.read(&path).unwrap());
        assert_eq!(contents, [&b"new"[..], b"changed", b"new", b"taken"]);
        assert_eq!(temp_count(&vault), 0);

        let files = ["h/1", "h/2"].map(|name| (name.to_owned(), b"text".to_vec()));
        vault.write_state_all(&files).unwrap();
        assert_eq!(vault.read_state("h/2").unwrap().as_deref(), Some(&b"text"[..]));
    }

    #[test]
    fn replace_refuses_changed_and_missing_files() {
        let (_dir, vault) = vault();
        vault.create(&path("a.md"), b"theirs").unwrap();
        for note in ["a.md", "missing.md"] {
            let error = vault.replace(&path(note), b"ours", ContentHash::of(b"old")).unwrap_err();
            assert!(matches!(error, VaultError::Stale(_)), "{note}");
        }
        assert_eq!(vault.read(&path("a.md")).unwrap(), b"theirs");
        assert!(vault.read(&path("missing.md")).is_err());
    }

    #[test]
    fn a_write_landing_after_the_check_is_put_back() {
        let (_dir, vault) = vault();
        let note = path("a.md");
        vault.create(&note, b"theirs").unwrap();
        // `replace` has already checked for "old" by the time it calls `swap_in`.
        let temp = vault.temp_file(b"ours").unwrap().into_temp_path();
        let target = vault.resolve(&note).unwrap();
        let (expected, ours) = (ContentHash::of(b"old"), ContentHash::of(b"ours"));
        let error = swap_in(temp, &target, &note, expected, ours).unwrap_err();
        assert!(matches!(error, VaultError::Stale(_)));
        assert_eq!(vault.read(&note).unwrap(), b"theirs");
        assert_eq!(temp_count(&vault), 0);
    }

    #[test]
    fn rename_creates_folders_and_never_overwrites() {
        let (_dir, vault) = vault();
        vault.create(&path("a.md"), b"a").unwrap();
        vault.create(&path("b.md"), b"b").unwrap();
        let error = vault.rename(&path("a.md"), &path("b.md")).unwrap_err();
        assert!(matches!(error, VaultError::Exists(_)));
        assert_eq!(vault.read(&path("b.md")).unwrap(), b"b");
        vault.rename(&path("a.md"), &path("x/y/a.md")).unwrap();
        assert_eq!(vault.read(&path("x/y/a.md")).unwrap(), b"a");
        assert!(vault.rename(&path("x"), &path("x/inside")).is_err());
        assert_eq!(vault.read(&path("x/y/a.md")).unwrap(), b"a");
    }

    #[test]
    fn rename_can_change_only_case() {
        let (_dir, vault) = vault();
        vault.create(&path("note.md"), b"text").unwrap();
        vault.rename(&path("note.md"), &path("Note.md")).unwrap();
        let names: Vec<_> = vault.scan().unwrap().entries.into_iter().map(|e| e.path).collect();
        assert_eq!(names, [path("Note.md")]);
    }

    #[test]
    fn scan_lists_visible_files_and_folders_in_order() {
        let (dir, vault) = vault();
        vault.create(&path("b/note.md"), b"text").unwrap();
        vault.create(&path("a.md"), b"").unwrap();
        fs::create_dir(dir.path().join(".git")).unwrap();
        let entries = vault.scan().unwrap().entries;
        let found: Vec<_> = entries.iter().map(|e| (e.path.as_str(), e.kind, e.bytes)).collect();
        use EntryKind::{File, Folder};
        assert_eq!(found[0], ("a.md", File, 0));
        assert_eq!((found[1].0, found[1].1), ("b", Folder));
        assert_eq!(found[2], ("b/note.md", File, 4));
        assert_eq!(found.len(), 3);
    }

    #[test]
    fn a_scan_stops_when_told_to() {
        let (_dir, vault) = vault();
        for name in ["a.md", "b.md", "c.md"] {
            vault.create(&path(name), b"").unwrap();
        }
        let error = vault.scan_with(&mut |found| found < 2).unwrap_err();
        assert!(matches!(error, VaultError::Cancelled));
        assert_eq!(vault.scan_with(&mut |_| true).unwrap().entries.len(), 3);
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_are_skipped_and_refused() {
        let (dir, vault) = vault();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("secret.md"), "secret").unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("link")).unwrap();
        let scan = vault.scan().unwrap();
        assert!(scan.entries.is_empty());
        assert_eq!(scan.skipped, [vault.root().join("link")]);
        let secret = path("link/secret.md");
        assert!(matches!(vault.read(&secret), Err(VaultError::Symlink(_))));
        assert!(matches!(vault.create(&path("link/new.md"), b""), Err(VaultError::Symlink(_))));
        assert!(!outside.path().join("new.md").exists());
    }

    #[cfg(unix)]
    #[test]
    fn replace_keeps_permissions_and_respects_read_only() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, vault) = vault();
        let file = dir.path().join("a.md");
        vault.create(&path("a.md"), b"old").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
        vault.replace(&path("a.md"), b"new", ContentHash::of(b"old")).unwrap();
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o640);
        fs::set_permissions(&file, fs::Permissions::from_mode(0o440)).unwrap();
        assert!(vault.replace(&path("a.md"), b"x", ContentHash::of(b"new")).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"new");
    }

    #[test]
    fn hashes_are_sha256() {
        let hash = ContentHash::of(b"text");
        assert_eq!(hash.to_string().parse(), Ok(hash));
        for bad in ["", "e3b0", &"\u{e9}".repeat(32)] {
            assert_eq!(bad.parse::<ContentHash>(), Err(ParseHashError));
        }
        assert_eq!(
            ContentHash::of(b"").to_string(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}
