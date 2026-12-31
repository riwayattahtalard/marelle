//! Dev-OS fork: copies an installed game from one of the player's PCs to
//! another, over the home network.
//!
//! The PC that has the game opens a door ([`lend`]) for one game and one
//! secret, and says where it is ([`Door::text`]) through the player's own
//! server. The other one ([`fetch`]) asks for the list of files, then for each
//! by its number in that list: it never names a path. It checks every name it
//! is given, and the sum of what it receives. What was copied stays in
//! `<game>.marelle-copie` beside the place of the game until all is there, so
//! a copy that was stopped goes on from where it was.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::transfer::{Failure, Progress, check_space, progress_at};

/// The first of the ports tried, always the same ones: a firewall that was
/// told yes once goes on letting them through.
const PORTS: std::ops::Range<u16> = 47660..47670;
const SECRET: usize = 32;
const LIST: u32 = u32::MAX;
const MOST_FILES: usize = 400_000;
const MOST_LIST: u64 = 128 * 1024 * 1024;
const PIECE: usize = 256 * 1024;
/// Files copied at once: small ones wait for the network, not for the disk.
const WORKERS: usize = 6;
const MOST_VISITORS: usize = 12;
/// The door closes when nobody came for this long.
const IDLE: Duration = Duration::from_secs(3 * 60);
const QUIET: Duration = Duration::from_secs(30);
const REACH: Duration = Duration::from_secs(4);
/// A Wi-Fi that drops gets this long to come back.
const PATIENCE: Duration = Duration::from_secs(90);
/// Older file systems keep the time of a file to two seconds.
const SAME_TIME_MS: u64 = 2000;

const FOLDER_END: &str = ".marelle-copie";
const PART_END: &str = ".marelle-part";

const OK: u8 = 0;
const CHANGED: u8 = 1;
const STOPPED: u8 = 2;

/// Why the other PC gave up, as [`Failure::Other`] says it.
pub const LOST: &str = "copy-lost";
pub const FILES_CHANGED: &str = "copy-changed";
pub const IN_USE: &str = "copy-in-use";
pub const BAD_LIST: &str = "copy-bad-list";

/// Where a game waits, and the secret that opens it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Door {
    port: u16,
    secret: String,
    addresses: Vec<Ipv4Addr>,
}

impl Door {
    pub fn text(&self) -> String {
        let mut text = format!("{} {}", self.port, self.secret);
        for address in &self.addresses {
            text.push_str(&format!(" {address}"));
        }
        text
    }

    /// Only addresses of a home network are ever called.
    pub fn parse(text: &str) -> Option<Self> {
        let mut words = text.split(' ');
        let port = words.next()?.parse().ok().filter(|p| PORTS.contains(p))?;
        let secret = words.next()?;
        if secret.len() != SECRET || !secret.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let addresses = words
            .map(|word| word.parse().ok().filter(at_home))
            .collect::<Option<Vec<_>>>()?;
        (!addresses.is_empty()).then(|| Self {
            port,
            secret: secret.into(),
            addresses,
        })
    }
}

fn at_home(address: &Ipv4Addr) -> bool {
    address.is_private() || address.is_loopback()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    /// `bin/game.exe`; an empty folder ends with `/`
    path: String,
    size: u64,
    /// When it was changed, in milliseconds
    time: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct List {
    folder: String,
    /// The game's program, as an [`Entry`] names it
    program: String,
    files: Vec<Entry>,
}

// ---- the PC that has the game

fn time_of(data: &fs::Metadata) -> u64 {
    data.modified()
        .ok()
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_millis() as u64)
}

fn walk(folder: &Path, before: &str, files: &mut Vec<Entry>) -> io::Result<()> {
    let mut empty = true;
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        empty = false;
        let kind = entry.file_type()?;
        // a link leads out of the game's folder
        if kind.is_symlink() {
            continue;
        }
        let name = entry.file_name();
        let name = name
            .to_str()
            .ok_or_else(|| io::Error::other("a file name that can't be written"))?;
        let path = format!("{before}{name}");
        if kind.is_dir() {
            walk(&entry.path(), &format!("{path}/"), files)?;
        } else if kind.is_file() {
            let data = entry.metadata()?;
            files.push(Entry {
                path,
                size: data.len(),
                time: time_of(&data),
            });
        }
        if files.len() > MOST_FILES {
            return Err(io::Error::other("too many files"));
        }
    }
    if empty && !before.is_empty() {
        files.push(Entry {
            path: before.into(),
            size: 0,
            time: 0,
        });
    }
    Ok(())
}

fn list(root: &Path, program: &Path) -> io::Result<List> {
    let folder = root
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| io::Error::other("the game has no folder of its own"))?;
    let program = program
        .strip_prefix(root)
        .ok()
        .and_then(Path::to_str)
        .ok_or_else(|| io::Error::other("the program isn't in the game's folder"))?;
    let mut files = Vec::new();
    walk(root, "", &mut files)?;
    let list = List {
        folder: folder.into(),
        program: program.replace('\\', "/"),
        files,
    };
    check(&list).ok_or_else(|| io::Error::other("a file name another PC couldn't take"))?;
    Ok(list)
}

/// Opens a listener for a moment: Windows asks its question about the
/// network while the player is in front of this PC.
pub fn knock() {
    if let Ok(listener) = open(Ipv4Addr::UNSPECIFIED) {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(5));
            drop(listener);
        });
    }
}

fn open(on: Ipv4Addr) -> io::Result<TcpListener> {
    let mut last = io::Error::other("no port");
    for port in PORTS {
        match TcpListener::bind((on, port)) {
            Ok(listener) => return Ok(listener),
            Err(error) => last = error,
        }
    }
    Err(last)
}

/// The addresses of this PC on its home networks.
fn addresses(all: Vec<IpAddr>) -> Vec<Ipv4Addr> {
    all.into_iter()
        .filter_map(|address| match address {
            IpAddr::V4(address) if address.is_private() => Some(address),
            _ => None,
        })
        .take(6)
        .collect()
}

/// Reads the game's folder, then waits for the other PC on a thread of its
/// own. `busy` says that the game is being played: the copy stops there.
/// `told` hears `true` once somebody came, and `false` when the door closes.
pub fn lend(
    root: &Path,
    program: &Path,
    here: Vec<IpAddr>,
    busy: impl Fn() -> bool + Send + Sync + 'static,
    told: impl Fn(bool) + Send + 'static,
) -> io::Result<Door> {
    let list = list(root, program)?;
    let here = addresses(here);
    if here.is_empty() {
        return Err(io::Error::other("this PC is on no home network"));
    }
    open_door(root, list, here, Ipv4Addr::UNSPECIFIED, busy, told)
}

/// The same to this PC alone, to try the copy.
pub fn lend_here(root: &Path, program: &Path) -> io::Result<Door> {
    let home = Ipv4Addr::LOCALHOST;
    let list = list(root, program)?;
    open_door(root, list, vec![home], home, || false, |_| {})
}

fn open_door(
    root: &Path,
    list: List,
    addresses: Vec<Ipv4Addr>,
    on: Ipv4Addr,
    busy: impl Fn() -> bool + Send + Sync + 'static,
    told: impl Fn(bool) + Send + 'static,
) -> io::Result<Door> {
    let listener = open(on)?;
    listener.set_nonblocking(true)?;
    let door = Door {
        port: listener.local_addr()?.port(),
        secret: uuid::Uuid::new_v4().simple().to_string(),
        addresses,
    };
    let shared = Arc::new(Shared {
        root: root.to_path_buf(),
        body: serde_json::to_vec(&list)?,
        list,
        secret: door.secret.clone(),
        busy: Box::new(busy),
        visitors: AtomicUsize::new(0),
        welcomed: AtomicUsize::new(0),
    });
    std::thread::Builder::new()
        .name("home-copy".into())
        .spawn(move || {
            let mut last = Instant::now();
            let mut came = false;
            while last.elapsed() < IDLE {
                if shared.visitors.load(Ordering::Relaxed) > 0 {
                    last = Instant::now();
                }
                if !came && shared.welcomed.load(Ordering::Relaxed) > 0 {
                    came = true;
                    told(true);
                }
                let Ok((stream, from)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(100));
                    continue;
                };
                let known = matches!(from.ip(), IpAddr::V4(ip) if at_home(&ip));
                if !known || shared.visitors.load(Ordering::Relaxed) >= MOST_VISITORS {
                    continue;
                }
                shared.visitors.fetch_add(1, Ordering::Relaxed);
                let shared = shared.clone();
                std::thread::spawn(move || {
                    if let Err(error) = shared.serve(stream) {
                        log::debug!("[home-copy] a visitor left: {error}");
                    }
                    shared.visitors.fetch_sub(1, Ordering::Relaxed);
                });
            }
            told(false);
        })?;
    Ok(door)
}

struct Shared {
    root: PathBuf,
    list: List,
    body: Vec<u8>,
    secret: String,
    busy: Box<dyn Fn() -> bool + Send + Sync>,
    visitors: AtomicUsize,
    /// How many had the secret
    welcomed: AtomicUsize,
}

impl Shared {
    fn serve(&self, mut stream: TcpStream) -> io::Result<()> {
        stream.set_nonblocking(false)?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(QUIET))?;
        stream.set_write_timeout(Some(QUIET))?;
        let mut secret = [0u8; SECRET];
        stream.read_exact(&mut secret)?;
        let wrong = secret
            .iter()
            .zip(self.secret.as_bytes())
            .fold(0, |all, (a, b)| all | (a ^ b));
        if wrong != 0 {
            return Err(io::Error::other("wrong secret"));
        }
        self.welcomed.fetch_add(1, Ordering::Relaxed);
        loop {
            let mut ask = [0u8; 12];
            stream.read_exact(&mut ask)?;
            let number = u32::from_le_bytes(ask[..4].try_into().unwrap_or_default());
            let from = u64::from_le_bytes(ask[4..].try_into().unwrap_or_default());
            if (self.busy)() {
                stream.write_all(&[STOPPED])?;
            } else if number == LIST {
                stream.write_all(&[OK])?;
                send(
                    &mut stream,
                    &mut self.body.as_slice(),
                    self.body.len() as u64,
                )?;
            } else {
                match self.file(number as usize, from) {
                    Some((mut file, left)) => {
                        stream.write_all(&[OK])?;
                        send(&mut stream, &mut file, left)?;
                    }
                    None => stream.write_all(&[CHANGED])?,
                }
            }
        }
    }

    /// The file and what is left of it, while it is still the one of the list.
    fn file(&self, number: usize, from: u64) -> Option<(File, u64)> {
        let entry = self.list.files.get(number)?;
        let path = self.root.join(&entry.path);
        let mut file = File::open(path).ok()?;
        let data = file.metadata().ok()?;
        if !data.is_file() || data.len() != entry.size || time_of(&data) != entry.time {
            return None;
        }
        file.seek(SeekFrom::Start(from)).ok()?;
        Some((file, entry.size.checked_sub(from)?))
    }
}

/// The length, the bytes, then their sum.
fn send(to: &mut impl Write, from: &mut impl Read, length: u64) -> io::Result<()> {
    to.write_all(&length.to_le_bytes())?;
    let mut sum = Sha256::new();
    let mut piece = vec![0u8; PIECE];
    let mut left = length;
    while left > 0 {
        let size = left.min(PIECE as u64) as usize;
        from.read_exact(&mut piece[..size])?;
        sum.update(&piece[..size]);
        to.write_all(&piece[..size])?;
        left -= size as u64;
    }
    to.write_all(&sum.finalize())
}

// ---- the PC that wants it

/// A name every PC can hold, and that leads nowhere else.
fn good_name(name: &str) -> bool {
    let base = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let device = matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (base.len() == 4
            && (base.starts_with("COM") || base.starts_with("LPT"))
            && base.as_bytes()[3].is_ascii_digit());
    !name.is_empty()
        && name.len() <= 255
        && !name.ends_with(['.', ' '])
        && !name
            .chars()
            .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
        && !name.to_ascii_lowercase().ends_with(PART_END)
        && !device
}

fn check(list: &List) -> Option<()> {
    if !good_name(&list.folder) || list.files.len() > MOST_FILES {
        return None;
    }
    let mut seen = HashSet::new();
    for entry in &list.files {
        let path = match entry.path.strip_suffix('/') {
            Some(folder) if entry.size == 0 => folder,
            Some(_) => return None,
            None => &entry.path,
        };
        if path.len() > 4096 || !path.split('/').all(good_name) || !seen.insert(path.to_lowercase())
        {
            return None;
        }
    }
    list.files
        .iter()
        .any(|entry| entry.path == list.program)
        .then_some(())
}

struct Line(TcpStream);

/// How asking for something ended.
enum Bad {
    /// The connection: another one may do
    Line(io::Error),
    Final(Failure),
}

impl From<io::Error> for Bad {
    fn from(error: io::Error) -> Self {
        Bad::Line(error)
    }
}

impl Line {
    fn open(door: &Door) -> io::Result<Self> {
        let mut last = io::Error::other("no address");
        for address in &door.addresses {
            match TcpStream::connect_timeout(&SocketAddr::from((*address, door.port)), REACH) {
                Ok(mut stream) => {
                    stream.set_nodelay(true)?;
                    stream.set_read_timeout(Some(QUIET))?;
                    stream.set_write_timeout(Some(QUIET))?;
                    stream.write_all(door.secret.as_bytes())?;
                    return Ok(Self(stream));
                }
                Err(error) => last = error,
            }
        }
        Err(last)
    }

    /// Writes what is asked to `to`, `on` hearing each piece. False from it
    /// stops there.
    fn ask(
        &mut self,
        number: u32,
        from: u64,
        expected: Option<u64>,
        to: &mut impl Write,
        on: &dyn Fn(u64) -> bool,
    ) -> Result<(), Bad> {
        let mut ask = number.to_le_bytes().to_vec();
        ask.extend(from.to_le_bytes());
        self.0.write_all(&ask)?;
        let mut state = [0u8];
        self.0.read_exact(&mut state)?;
        match state[0] {
            OK => {}
            CHANGED => return Err(Bad::Final(Failure::Other(FILES_CHANGED.into()))),
            STOPPED => return Err(Bad::Final(Failure::Other(IN_USE.into()))),
            _ => return Err(Bad::Final(Failure::Other(BAD_LIST.into()))),
        }
        let mut length = [0u8; 8];
        self.0.read_exact(&mut length)?;
        let length = u64::from_le_bytes(length);
        if expected.map_or(length > MOST_LIST, |expected| length != expected) {
            return Err(Bad::Final(Failure::Other(BAD_LIST.into())));
        }
        let mut sum = Sha256::new();
        let mut piece = vec![0u8; PIECE];
        let mut left = length;
        while left > 0 {
            let size = left.min(PIECE as u64) as usize;
            let got = self.0.read(&mut piece[..size])?;
            if got == 0 {
                return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
            }
            sum.update(&piece[..got]);
            to.write_all(&piece[..got])
                .map_err(|e| Bad::Final(Failure::Other(e.to_string())))?;
            left -= got as u64;
            if !on(got as u64) {
                return Err(Bad::Final(Failure::Cancelled));
            }
        }
        let mut told = [0u8; 32];
        self.0.read_exact(&mut told)?;
        if told != <[u8; 32]>::from(sum.finalize()) {
            return Err(io::Error::other("wrong sum").into());
        }
        Ok(())
    }
}

/// A game that arrived.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copied {
    pub folder: PathBuf,
    pub program: PathBuf,
    pub size: u64,
}

fn beside(parent: &Path, folder: &str) -> PathBuf {
    parent.join(format!("{folder}{FOLDER_END}"))
}

fn with_end(path: &Path, end: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(end);
    name.into()
}

/// The part of a file, named by the version of the file it is of.
fn part_of(path: &Path, entry: &Entry) -> PathBuf {
    with_end(
        path,
        &format!(".{:x}-{:x}{PART_END}", entry.time, entry.size),
    )
}

fn is_there(path: &Path, entry: &Entry) -> bool {
    fs::metadata(path).is_ok_and(|data| {
        data.is_file()
            && data.len() == entry.size
            && time_of(&data).abs_diff(entry.time) <= SAME_TIME_MS
    })
}

struct Fetch<'a> {
    door: &'a Door,
    list: List,
    staging: PathBuf,
    next: AtomicUsize,
    copied: AtomicU64,
    /// What an earlier try had already copied
    before: u64,
    total: u64,
    started: Instant,
    last: Mutex<Option<Instant>>,
    cancel: &'a AtomicBool,
    failure: Mutex<Option<Failure>>,
    report: &'a (dyn Fn(Progress) + Sync),
}

/// Copies the game under `parent`. Stopped or lost, what came stays there for
/// the next time. `starting` hears the folder it goes to, before the first
/// file.
pub fn fetch(
    door: &Door,
    parent: &Path,
    cancel: &AtomicBool,
    starting: impl FnOnce(&Path),
    report: &(dyn Fn(Progress) + Sync),
) -> Result<Copied, Failure> {
    let other = |e: io::Error| Failure::Other(e.to_string());
    let mut body = Vec::new();
    let since = Instant::now();
    while let Err(bad) = Line::open(door).map_err(Bad::Line).and_then(|mut line| {
        body.clear();
        line.ask(LIST, 0, None, &mut body, &|_| {
            !cancel.load(Ordering::Relaxed)
        })
    }) {
        match bad {
            Bad::Final(failure) => return Err(failure),
            Bad::Line(error) if since.elapsed() > QUIET => {
                log::warn!("[home-copy] the other PC can't be reached: {error}");
                return Err(Failure::Other(LOST.into()));
            }
            Bad::Line(_) if cancel.load(Ordering::Relaxed) => return Err(Failure::Cancelled),
            Bad::Line(_) => std::thread::sleep(Duration::from_secs(1)),
        }
    }
    let bad_list = || Failure::Other(BAD_LIST.into());
    let list: List = serde_json::from_slice(&body).map_err(|_| bad_list())?;
    check(&list).ok_or_else(bad_list)?;
    let total = list
        .files
        .iter()
        .try_fold(0u64, |all, entry| all.checked_add(entry.size))
        .ok_or_else(bad_list)?;
    let target = parent.join(&list.folder);
    if target.exists() {
        return Err(Failure::DestinationExists);
    }
    let staging = beside(parent, &list.folder);
    let before: u64 = list
        .files
        .iter()
        .filter(|entry| !entry.path.ends_with('/'))
        .map(|entry| {
            let path = staging.join(&entry.path);
            if is_there(&path, entry) {
                entry.size
            } else {
                fs::metadata(part_of(&path, entry)).map_or(0, |data| data.len().min(entry.size))
            }
        })
        .sum();
    fs::create_dir_all(parent).map_err(other)?;
    check_space(parent, (total - before).saturating_add(64 * 1024 * 1024))?;
    fs::create_dir_all(&staging).map_err(other)?;
    starting(&staging);
    let work = Fetch {
        door,
        list,
        staging,
        next: AtomicUsize::new(0),
        copied: AtomicU64::new(before),
        before,
        total,
        started: Instant::now(),
        last: Mutex::new(None),
        cancel,
        failure: Mutex::new(None),
        report,
    };
    std::thread::scope(|scope| {
        for _ in 0..WORKERS {
            scope.spawn(|| {
                if let Err(failure) = work.run() {
                    let mut first = work.failure.lock().unwrap_or_else(|e| e.into_inner());
                    first.get_or_insert(failure);
                }
            });
        }
    });
    if let Some(failure) = work.failure.into_inner().unwrap_or_else(|e| e.into_inner()) {
        return Err(failure);
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(Failure::Cancelled);
    }
    // an earlier try may have left files the game no longer has
    let known: HashSet<String> = work
        .list
        .files
        .iter()
        .map(|entry| entry.path.trim_end_matches('/').to_lowercase())
        .collect();
    sweep(&work.staging, "", &known).map_err(other)?;
    settle(&work.staging, &target).map_err(other)?;
    Ok(Copied {
        program: target.join(work.list.program.split('/').collect::<PathBuf>()),
        folder: target,
        size: total,
    })
}

/// An antivirus can hold a file it has just seen arrive.
fn settle(from: &Path, to: &Path) -> io::Result<()> {
    let mut tries = 0;
    loop {
        match fs::rename(from, to) {
            Err(_) if tries < 20 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(500));
            }
            ended => return ended,
        }
    }
}

fn sweep(folder: &Path, before: &str, known: &HashSet<String>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let path = format!("{before}{}", entry.file_name().to_string_lossy()).to_lowercase();
        if entry.file_type()?.is_dir() {
            sweep(&entry.path(), &format!("{path}/"), known)?;
            if !known.contains(&path) {
                // only when it is empty
                let _ = fs::remove_dir(entry.path());
            }
        } else if !known.contains(&path) {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

impl Fetch<'_> {
    fn stopped(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
            || self
                .failure
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_some()
    }

    fn run(&self) -> Result<(), Failure> {
        let mut line = None;
        loop {
            let number = self.next.fetch_add(1, Ordering::Relaxed);
            let Some(entry) = self.list.files.get(number) else {
                return Ok(());
            };
            let mut quiet = Instant::now();
            loop {
                if self.stopped() {
                    return Err(Failure::Cancelled);
                }
                let had = self.copied.load(Ordering::Relaxed);
                match self.one(&mut line, number as u32, entry) {
                    Ok(()) => break,
                    Err(Bad::Final(failure)) => return Err(failure),
                    Err(Bad::Line(error)) => {
                        line = None;
                        if self.copied.load(Ordering::Relaxed) != had {
                            quiet = Instant::now();
                        }
                        if quiet.elapsed() > PATIENCE {
                            log::warn!("[home-copy] {}: {error}", entry.path);
                            return Err(Failure::Other(LOST.into()));
                        }
                        std::thread::sleep(Duration::from_secs(1));
                    }
                }
            }
        }
    }

    fn one(&self, line: &mut Option<Line>, number: u32, entry: &Entry) -> Result<(), Bad> {
        let disk = |e: io::Error| Bad::Final(Failure::Other(e.to_string()));
        if let Some(folder) = entry.path.strip_suffix('/') {
            return fs::create_dir_all(self.staging.join(folder)).map_err(disk);
        }
        let path = self.staging.join(&entry.path);
        if is_there(&path, entry) {
            return Ok(());
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(disk)?;
        }
        let part = part_of(&path, entry);
        let mut file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&part)
            .map_err(disk)?;
        let mut from = file.metadata().map_err(disk)?.len();
        if from > entry.size {
            file.set_len(0).map_err(disk)?;
            from = 0;
        }
        file.seek(SeekFrom::Start(from)).map_err(disk)?;
        if from < entry.size || entry.size == 0 {
            let line = match line {
                Some(line) => line,
                None => line.insert(Line::open(self.door)?),
            };
            let got = AtomicU64::new(0);
            let left = entry.size - from;
            let asked = line.ask(number, from, Some(left), &mut file, &|bytes| {
                got.fetch_add(bytes, Ordering::Relaxed);
                self.add(bytes);
                !self.stopped()
            });
            if let Err(bad) = asked {
                // all came but the sum is wrong: which part of it isn't known
                if matches!(bad, Bad::Line(_)) && got.load(Ordering::Relaxed) == left {
                    file.set_len(from).map_err(disk)?;
                    self.copied.fetch_sub(left, Ordering::Relaxed);
                }
                return Err(bad);
            }
        }
        let time = UNIX_EPOCH + Duration::from_millis(entry.time);
        file.set_modified(time).map_err(disk)?;
        drop(file);
        fs::rename(&part, &path).map_err(disk)
    }

    fn add(&self, bytes: u64) {
        let copied = self.copied.fetch_add(bytes, Ordering::Relaxed) + bytes;
        let now = Instant::now();
        {
            let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
            if last.is_some_and(|at| now.duration_since(at) < Duration::from_millis(250)) {
                return;
            }
            *last = Some(now);
        }
        // the speed is this try's, the share of the whole game
        let speed = progress_at(
            copied.saturating_sub(self.before),
            self.total - self.before,
            now.duration_since(self.started),
        );
        (self.report)(Progress {
            progress: copied as f64 / self.total.max(1) as f64,
            transferred: copied,
            total: self.total,
            ..speed
        });
    }
}

/// Deletes what a copy that was stopped left; nothing but such a folder.
pub fn forget(staging: &Path) -> io::Result<()> {
    let ours = staging
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.len() > FOLDER_END.len() && name.ends_with(FOLDER_END));
    if !ours {
        return Err(io::Error::other("not a copy that was stopped"));
    }
    match fs::remove_dir_all(staging) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        ended => ended,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("home-copy-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn game(dir: &Path) -> (PathBuf, PathBuf) {
        let root = dir.join("a/Portal 2");
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::create_dir_all(root.join("saves/empty")).unwrap();
        fs::write(root.join("bin/portal2.exe"), b"program").unwrap();
        fs::write(root.join("vide.txt"), b"").unwrap();
        let big: Vec<u8> = (0..3_000_000u32).map(|n| (n % 251) as u8).collect();
        fs::write(root.join("été.pak"), big).unwrap();
        for n in 0..200 {
            fs::write(root.join(format!("bin/{n}.dat")), vec![n as u8; n]).unwrap();
        }
        let program = root.join("bin").join("portal2.exe");
        (root, program)
    }

    fn door(root: &Path, program: &Path, busy: impl Fn() -> bool + Send + Sync + 'static) -> Door {
        let list = list(root, program).unwrap();
        let home = Ipv4Addr::LOCALHOST;
        open_door(root, list, vec![home], home, busy, |_| {}).unwrap()
    }

    fn go(door: &Door, to: &Path) -> Result<Copied, Failure> {
        fetch(door, to, &AtomicBool::new(false), |_| {}, &|_| {})
    }

    #[test]
    fn a_game_arrives_whole() {
        let dir = place("whole");
        let (root, program) = game(&dir);
        let door = door(&root, &program, || false);
        let door = Door::parse(&door.text()).unwrap();
        let to = dir.join("b");
        let copied = go(&door, &to).unwrap();
        assert_eq!(copied.folder, to.join("Portal 2"));
        assert_eq!(fs::read(&copied.program).unwrap(), b"program");
        assert!(copied.folder.join("saves/empty").is_dir());
        for name in ["été.pak", "vide.txt", "bin/0.dat", "bin/199.dat"] {
            let (a, b) = (root.join(name), copied.folder.join(name));
            assert_eq!(fs::read(&a).unwrap(), fs::read(&b).unwrap(), "{name}");
            let time = |p: &Path| time_of(&fs::metadata(p).unwrap());
            assert_eq!(time(&a), time(&b), "{name}");
        }
        assert!(!beside(&to, "Portal 2").exists());
        // never over a game that is there
        assert_eq!(go(&door, &to), Err(Failure::DestinationExists));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_stopped_copy_goes_on() {
        let dir = place("again");
        let (root, program) = game(&dir);
        let shut = door(&root, &program, || false);
        let to = dir.join("b");
        let stop = AtomicBool::new(false);
        let ended = fetch(&shut, &to, &stop, |_| {}, &|_| {
            stop.store(true, Ordering::Relaxed)
        });
        assert_eq!(ended, Err(Failure::Cancelled));
        let staging = beside(&to, "Portal 2");
        assert!(staging.is_dir() && !to.join("Portal 2").exists());
        // half of the big file, and one the game no longer has
        let entry = list(&root, &program)
            .unwrap()
            .files
            .into_iter()
            .find(|entry| entry.path == "été.pak")
            .unwrap();
        let big = staging.join("été.pak");
        let _ = fs::remove_file(&big);
        let whole = fs::read(root.join("été.pak")).unwrap();
        fs::write(part_of(&big, &entry), &whole[..1_000_000]).unwrap();
        fs::write(staging.join("old.dat"), b"old").unwrap();
        let least = Mutex::new(1f64);
        let copied = fetch(&shut, &to, &AtomicBool::new(false), |_| {}, &|p| {
            let mut least = least.lock().unwrap();
            *least = least.min(p.progress);
        })
        .unwrap();
        assert!(*least.lock().unwrap() > 0.3, "it began again");
        assert_eq!(fs::read(copied.folder.join("été.pak")).unwrap(), whole);
        assert!(!copied.folder.join("old.dat").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn nobody_without_the_secret_nor_during_a_game() {
        let dir = place("shut");
        let (root, program) = game(&dir);
        let to = dir.join("b");
        let played = door(&root, &program, || true);
        assert_eq!(go(&played, &to), Err(Failure::Other(IN_USE.into())));
        let open = door(&root, &program, || false);
        let mut line = Line::open(&Door {
            secret: "0".repeat(SECRET),
            ..open.clone()
        })
        .unwrap();
        let mut body = Vec::new();
        assert!(line.ask(LIST, 0, None, &mut body, &|_| true).is_err());
        assert!(body.is_empty());
        // a file that changed since the list isn't sent
        fs::write(root.join("vide.txt"), b"now").unwrap();
        assert_eq!(go(&open, &to), Err(Failure::Other(FILES_CHANGED.into())));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_list_leads_nowhere_else() {
        let with = |path: &str| {
            check(&List {
                folder: "Jeu".into(),
                program: "a.exe".into(),
                files: ["a.exe", path]
                    .map(|path| Entry {
                        path: path.into(),
                        size: 0,
                        time: 0,
                    })
                    .into(),
            })
            .is_some()
        };
        for good in ["b.exe", "data/b.pak", "vide/", ".config", "été/COMMON.txt"] {
            assert!(with(good), "{good}");
        }
        for bad in [
            "../b.exe",
            "/b.exe",
            "C:/b.exe",
            "a\\b",
            "data//b",
            "",
            "/",
            "A.EXE",
            "nul",
            "NUL.txt",
            "com1",
            "b.",
            "b ",
            "x/../../b",
            "b:stream",
            "b\u{0}",
            "data/..",
            "b.marelle-part",
        ] {
            assert!(!with(bad), "{bad:?}");
        }
        let secret = "0".repeat(SECRET);
        assert!(Door::parse(&format!("47660 {secret} 192.168.1.20 10.0.0.4")).is_some());
        for bad in [
            format!("47660 {secret} 8.8.8.8"),
            format!("47660 {secret} example.org"),
            format!("22 {secret} 192.168.1.20"),
            format!("47660 {secret}"),
            "47660 x 192.168.1.20".into(),
        ] {
            assert_eq!(Door::parse(&bad), None, "{bad}");
        }
    }

    #[test]
    fn only_a_stopped_copy_is_forgotten() {
        let dir = place("forget");
        let staging = beside(&dir, "Jeu");
        fs::create_dir_all(staging.join("bin")).unwrap();
        fs::create_dir_all(dir.join("Jeu")).unwrap();
        assert!(forget(&dir.join("Jeu")).is_err() && dir.join("Jeu").is_dir());
        forget(&staging).unwrap();
        assert!(!staging.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
