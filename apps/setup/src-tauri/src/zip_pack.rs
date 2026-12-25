//! Packing a zip file in memory: the debug bundle and an exported
//! application. Text is compressed with deflate, the method every zip tool
//! reads, and a picture is stored as it is.

use std::fs::{self, File};
use std::io::{self, Cursor, Write as _};
use std::path::Path;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// Whether `name` names a picture, by its `.png` extension.
pub(crate) fn is_picture(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
}

/// A zip file being packed in memory.
#[derive(Debug)]
pub(crate) struct ZipPack {
    zip: ZipWriter<Cursor<Vec<u8>>>,
}

impl ZipPack {
    pub(crate) fn new() -> Self {
        Self {
            zip: ZipWriter::new(Cursor::new(Vec::new())),
        }
    }

    /// Adds `bytes` as `name`.
    pub(crate) fn add(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.start(name)?;
        self.zip.write_all(bytes)
    }

    /// Starts the entry `name`. A picture is already compressed, so it is
    /// stored as it is.
    fn start(&mut self, name: &str) -> io::Result<()> {
        let method = if is_picture(name) {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        };
        let options = SimpleFileOptions::default().compression_method(method);
        self.zip.start_file(name, options).map_err(io::Error::other)
    }

    /// Adds the file at `path` as `name`. It is copied into the zip a piece
    /// at a time, so only its packed bytes are held.
    pub(crate) fn file(&mut self, name: &str, path: &Path) -> io::Result<()> {
        let mut file = File::open(path)?;
        self.start(name)?;
        io::copy(&mut file, &mut self.zip).map(drop)
    }

    /// Adds the file at `path` as `name`, when there is one.
    pub(crate) fn file_if_there(&mut self, name: &str, path: &Path) -> io::Result<()> {
        match self.file(name, path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            added => added,
        }
    }

    /// Adds each file in `folder` whose name `wanted` takes, under `name`.
    /// A folder that is not there adds nothing.
    pub(crate) fn folder(
        &mut self,
        name: &str,
        folder: &Path,
        wanted: impl Fn(&str) -> bool,
    ) -> io::Result<()> {
        let entries = match fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        let mut files = Vec::new();
        for entry in entries {
            let entry = entry?;
            let file = entry.file_name().to_string_lossy().into_owned();
            if entry.file_type()?.is_file() && wanted(&file) {
                files.push((file, entry.path()));
            }
        }
        files.sort();
        for (file, path) in files {
            self.file_if_there(&format!("{name}/{file}"), &path)?;
        }
        Ok(())
    }

    /// The zip file's bytes.
    pub(crate) fn finish(self) -> io::Result<Vec<u8>> {
        self.zip
            .finish()
            .map(Cursor::into_inner)
            .map_err(io::Error::other)
    }
}
