//! A single resolver for local SFZ imports, portable copies and native sampler preparation.
//! Imported banks may use sibling folders. Collected banks must resolve entirely inside their root.
mod lexer;

use lexer::Token;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Component, Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SfzError {
    #[error("Cannot read {}: {source}", path.display())]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("Unsafe SFZ reference: {}", .0.display())]
    Unsafe(PathBuf),
    #[error("Invalid SFZ {}: {reason}", path.display())]
    Invalid { path: PathBuf, reason: String },
}

impl SfzError {
    pub fn is_unsafe_path(&self) -> bool {
        matches!(self, Self::Unsafe(_))
    }
    fn invalid(path: &Path, reason: impl Into<String>) -> Self {
        Self::Invalid {
            path: path.into(),
            reason: reason.into(),
        }
    }
    fn read(path: &Path) -> impl FnOnce(std::io::Error) -> Self + '_ {
        |source| Self::Read {
            path: path.into(),
            source,
        }
    }
}

#[derive(Debug)]
pub struct BankFile {
    pub source: PathBuf,
    pub relative: PathBuf,
    /// Portable text. Copy audio files byte for byte from 'source' when this is None.
    pub definition: Option<String>,
}

#[derive(Debug, Default)]
pub struct Bank {
    /// Root patch first, followed by every required include and distinct audio file.
    pub files: Vec<BankFile>,
    /// Flattened SFZ for sfizz, with validated source sample paths. Do not persist this text.
    pub playback: String,
    pub regions: usize,
}

pub fn collect(path: &Path) -> Result<Bank, SfzError> {
    Resolver::default().read(path)
}

pub fn open(root: &Path, path: &Path) -> Result<Bank, SfzError> {
    let root = root.canonicalize().map_err(SfzError::read(root))?;
    Resolver {
        root: Some(root),
        ..Default::default()
    }
    .read(path)
}

#[derive(Default)]
struct Resolver {
    root: Option<PathBuf>,
    bank: Bank,
    stack: Vec<PathBuf>,
    macros: BTreeMap<String, String>,
    sample_dir: Option<PathBuf>,
    samples: HashMap<PathBuf, String>,
    includes: usize,
}

// Bound expansion of recursive definitions separately from project or recording length.
const MAX_TEXT: usize = 64 * 1024 * 1024;
const MAX_DEPTH: usize = 64;

impl Resolver {
    fn read(mut self, path: &Path) -> Result<Bank, SfzError> {
        let main = self.canonical(path)?;
        self.definition(main, "patch.sfz".into())?;
        if self.bank.regions == 0 || self.samples.is_empty() {
            return Err(SfzError::invalid(
                path,
                "expected regions with WAV or FLAC samples",
            ));
        }
        Ok(self.bank)
    }

    fn canonical(&self, path: &Path) -> Result<PathBuf, SfzError> {
        let resolved = path.canonicalize().map_err(SfzError::read(path))?;
        if self
            .root
            .as_ref()
            .is_some_and(|root| !resolved.starts_with(root))
        {
            return Err(SfzError::Unsafe(path.into()));
        }
        Ok(resolved)
    }

    fn reference(&self, dir: &Path, name: &str) -> Result<PathBuf, SfzError> {
        let normalized = name.replace('\\', "/");
        let path = Path::new(&normalized);
        if path.as_os_str().is_empty()
            || path.is_absolute()
            || normalized.as_bytes().get(1) == Some(&b':')
            || self.root.is_some() && path.components().any(|c| c == Component::ParentDir)
        {
            return Err(SfzError::Unsafe(path.into()));
        }
        self.canonical(&dir.join(path))
    }

    fn expand(&self, text: &str, path: &Path) -> Result<String, SfzError> {
        let mut result = String::new();
        let mut rest = text;
        while let Some(index) = rest.find('$') {
            result.push_str(&rest[..index]);
            rest = &rest[index..];
            let (name, value) = self
                .macros
                .iter()
                .filter(|(k, _)| rest.starts_with(k.as_str()))
                .max_by_key(|(k, _)| k.len())
                .ok_or_else(|| SfzError::invalid(path, format!("undefined macro {rest}")))?;
            result.push_str(value);
            if result.len() > MAX_TEXT {
                return Err(SfzError::invalid(path, "macro expansion too large"));
            }
            rest = &rest[name.len()..];
        }
        result.push_str(rest);
        if result.contains(['\0', '\n', '\r', '<', '>', '='])
            || result.contains("#include")
            || result.contains("#define")
        {
            return Err(SfzError::invalid(path, "invalid characters in opcode"));
        }
        Ok(result)
    }

    fn definition(&mut self, path: PathBuf, relative: PathBuf) -> Result<(), SfzError> {
        if self.stack.contains(&path) || self.stack.len() >= MAX_DEPTH {
            return Err(SfzError::invalid(
                &path,
                "recursive #include or too many nested includes",
            ));
        }
        let source = fs::read_to_string(&path).map_err(SfzError::read(&path))?;
        let source =
            lexer::without_comments(&source).map_err(|why| SfzError::invalid(&path, why))?;
        self.stack.push(path.clone());
        let index = self.bank.files.len();
        self.bank.files.push(BankFile {
            source: path.clone(),
            relative,
            definition: None,
        });
        let mut output = String::new();
        let dir = path.parent().expect("a canonical file has a parent");
        for (number, line) in source.lines().enumerate() {
            let mut input = line.trim();
            while !input.is_empty() {
                let token = lexer::next(&mut input).map_err(|reason| {
                    SfzError::invalid(&path, format!("line {}: {reason}", number + 1))
                })?;
                match token {
                    Token::Define(key, value) => {
                        self.macros.insert(key.into(), self.expand(value, &path)?);
                    }
                    Token::Include(name) => {
                        let name = self.expand(name, &path)?;
                        let source = self.reference(dir, &name)?;
                        self.includes += 1;
                        let file = format!("{:04}.sfz", self.includes);
                        let relative = Path::new("Includes").join(&file);
                        let portable = if index == 0 {
                            relative.as_path()
                        } else {
                            Path::new(&file)
                        };
                        output.push_str(&format!("#include \"{}\"\n", portable.display()));
                        self.definition(source, relative)?;
                    }
                    Token::Header(name) => {
                        let name = name.to_ascii_lowercase();
                        match name.as_str() {
                            "control" => self.sample_dir = None,
                            "region" => self.bank.regions += 1,
                            "global" | "master" | "group" | "curve" | "effect" => (),
                            _ => {
                                return Err(SfzError::invalid(
                                    &path,
                                    format!("unsupported header <{name}>"),
                                ));
                            }
                        }
                        let line = format!("<{name}>\n");
                        output.push_str(&line);
                        self.bank.playback.push_str(&line);
                    }
                    Token::Opcode(key, value) => {
                        let key = self.expand(key, &path)?.to_ascii_lowercase();
                        let value = self.expand(value, &path)?;
                        match key.as_str() {
                            "default_path" => {
                                self.sample_dir = if value.is_empty() {
                                    None
                                } else {
                                    Some(self.reference(dir, &value)?)
                                };
                            }
                            "sample" => self.sample(dir, &value, &mut output)?,
                            _ => {
                                let line = format!("{key}={value}\n");
                                output.push_str(&line);
                                self.bank.playback.push_str(&line);
                            }
                        }
                    }
                }
                if self.bank.playback.len() > MAX_TEXT {
                    return Err(SfzError::invalid(&path, "expanded definition too large"));
                }
            }
        }
        self.stack.pop();
        self.bank.files[index].definition = Some(output);
        Ok(())
    }

    fn sample(&mut self, dir: &Path, value: &str, output: &mut String) -> Result<(), SfzError> {
        let extension = Path::new(value)
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        if !matches!(extension.as_str(), "wav" | "flac") {
            return Err(SfzError::invalid(
                dir,
                format!("expected WAV or FLAC sample, found {value:?}"),
            ));
        }
        // Collected includes use paths from the main patch, matching sfizz. Imported
        // definitions can also locate a sample next to the file which declares it.
        let main = self.bank.files[0].source.parent().unwrap();
        let base = self.sample_dir.as_deref().unwrap_or(dir);
        let source = match self.reference(base, value) {
            Err(SfzError::Read { source, .. })
                if source.kind() == std::io::ErrorKind::NotFound
                    && self.sample_dir.is_none()
                    && base != main =>
            {
                self.reference(main, value)?
            }
            result => result?,
        };
        if !source.is_file() {
            return Err(SfzError::invalid(&source, "sample is not a regular file"));
        }
        let playable = source
            .strip_prefix(main)
            .unwrap_or(&source)
            .to_str()
            .ok_or_else(|| SfzError::invalid(&source, "sample path is not UTF-8"))?;
        self.bank.playback.push_str(&format!("sample={playable}\n"));
        let next = self.samples.len() + 1;
        let relative = self.samples.entry(source.clone()).or_insert_with(|| {
            let name = format!("Samples/{next:04}.{extension}");
            self.bank.files.push(BankFile {
                source,
                relative: name.clone().into(),
                definition: None,
            });
            name
        });
        output.push_str(&format!("sample={relative}\n"));
        Ok(())
    }
}
