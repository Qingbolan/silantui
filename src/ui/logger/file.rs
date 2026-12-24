use super::{ProgressState, plain};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

#[derive(Default, Serialize, Deserialize)]
struct RunState {
    version: u8,
    name: String,
    section: String,
    step: usize,
    task: Option<ProgressState>,
}

pub struct LogFile {
    path: PathBuf,
    max_bytes: u64,
    backups: usize,
    state: Mutex<RunState>,
}

impl LogFile {
    pub fn default_run(max_bytes: u64, backups: usize) -> Option<Arc<Self>> {
        match Self::automatic(max_bytes, backups) {
            Ok(file) => Some(Arc::new(file)),
            Err(e) => {
                eprintln!("Could not open the run log: {e}");
                None
            }
        }
    }
    /// Allocate one private log per run. Do not use display names as path components.
    pub fn automatic(max_bytes: u64, backups: usize) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!(
            "{}-{}-{id}.log",
            chrono::Local::now().format("%Y%m%d-%H%M%S-%9f"),
            std::process::id()
        );
        let home = crate::try_home().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "Set SILANTUI_HOME to a writable directory",
            )
        })?;
        Self::new(home.join("logs").join(name), max_bytes, backups)
    }
    pub fn new(path: impl AsRef<Path>, max_bytes: u64, backups: usize) -> io::Result<Self> {
        let path = std::path::absolute(path)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?
        }
        Self::open(&path)?;
        Ok(Self {
            path,
            max_bytes,
            backups,
            state: Mutex::default(),
        })
    }
    fn open(path: &Path) -> io::Result<fs::File> {
        let mut opts = OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        opts.append(true).create(true).open(path)
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn state_path(&self) -> PathBuf {
        let mut path = self.path.clone();
        path.as_mut_os_string().push(".state.json");
        path
    }
    pub fn resume(path: &Path, max_bytes: u64, backups: usize) -> io::Result<Self> {
        fs::File::open(path)?;
        let mut log = Self::new(path, max_bytes, backups)?;
        let data = match fs::read(log.state_path()) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(log),
            result => result?,
        };
        let state: RunState = serde_json::from_slice(&data)?;
        if state.version != 1
            || state.step == usize::MAX
            || state.task.as_ref().is_some_and(|t| {
                t.completed >= t.total
                    || t.transient
                    || t.groups.as_ref().is_some_and(|g| !g.validate(t.total))
            })
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Invalid run checkpoint",
            ));
        }
        *log.state.get_mut().unwrap() = state;
        Ok(log)
    }
    pub(super) fn context(&self) -> (String, String, usize) {
        let state = self.state.lock().unwrap();
        (state.name.clone(), state.section.clone(), state.step)
    }
    pub fn pending(&self) -> Option<ProgressState> {
        self.state.lock().unwrap().task.clone()
    }
    fn save(&self, change: impl FnOnce(&mut RunState)) -> io::Result<()> {
        let mut state = self.state.lock().unwrap();
        state.version = 1;
        change(&mut state);
        crate::session::atomic_write(&self.state_path(), &serde_json::to_vec(&*state)?)
            .map_err(io::Error::other)
    }
    pub(super) fn outline(&self, name: &str, section: &str, step: usize) -> io::Result<()> {
        self.save(|state| {
            state.name = name.into();
            state.section = section.into();
            state.step = step;
        })
    }
    pub fn transcript(&self, text: &str) -> io::Result<()> {
        self.append(&plain(text))
    }
    fn generation(&self, n: usize) -> PathBuf {
        let mut path = self.path.clone();
        if n > 0 {
            path.as_mut_os_string().push(format!(".{n}"))
        }
        path
    }
    pub(super) fn append(&self, record: &str) -> io::Result<()> {
        // Multiple loggers may share the same destination in a worker pool.
        static ROTATE: Mutex<()> = Mutex::new(());
        let _guard = ROTATE.lock().unwrap_or_else(|e| e.into_inner());
        if self.max_bytes > 0 && self.backups > 0 {
            let size = fs::metadata(&self.path).map_or(0, |m| m.len());
            if size > 0 && size + record.len() as u64 > self.max_bytes {
                for i in (1..=self.backups).rev() {
                    let old = self.generation(i - 1);
                    if old.exists() {
                        fs::rename(old, self.generation(i))?
                    }
                }
            }
        }
        Self::open(&self.path)?.write_all(record.as_bytes())
    }
}

/// Bound disk writes independently of terminal refresh and worker throughput.
pub struct ProgressJournal {
    file: Option<Arc<LogFile>>,
    name: String,
    last: Option<Instant>,
}
impl ProgressJournal {
    pub fn new(file: Option<Arc<LogFile>>, name: &str) -> Self {
        Self {
            file,
            name: name.into(),
            last: None,
        }
    }
    pub fn update(&mut self, task: &ProgressState, force: bool) -> io::Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        if task.transient
            || (!force
                && self
                    .last
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(1)))
        {
            return Ok(());
        }
        file.save(|state| {
            state.name.clone_from(&self.name);
            state.task = (task.completed < task.total).then(|| task.snapshot());
        })?;
        if task.stopped() {
            file.transcript(&format!(
                "{}\n",
                task.render(super::Surface {
                    width: 100,
                    color: false
                })
            ))?;
        }
        self.last = Some(Instant::now());
        Ok(())
    }
}
