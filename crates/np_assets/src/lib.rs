//! # np_assets — 자산 서버와 타입 안전 핸들
//!
//! 이 크레이트의 책임: 파일에서 자산을 로드하고, 타입이 붙은 [`Handle`]로 참조하며,
//! 파일 변경을 감시해 generation 기반 핫 리로드를 제공한다.
//!
//! 절대 규칙: 시뮬레이션 결정론 영역이 아니다. OS 파일 시스템과 notify 이벤트를
//! 사용해도 되지만, 게임플레이 상태는 이 크레이트에 직접 의존하지 않아야 한다.

use core::fmt;
use core::marker::PhantomData;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

/// 자산 슬롯 식별자. generation과 함께 [`Handle`]을 이룬다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AssetId(u32);

impl AssetId {
    /// 내부 정수 값.
    #[must_use]
    pub const fn index(self) -> u32 {
        self.0
    }
}

/// 타입 안전 자산 핸들.
///
/// 같은 id라도 generation이 다르면 다른 자산 버전이다. 파일 reload가 성공하면
/// generation이 증가하므로, 이전 handle은 자동으로 무효가 된다.
pub struct Handle<T> {
    id: AssetId,
    generation: u32,
    _marker: PhantomData<fn() -> T>,
}

impl<T> Handle<T> {
    /// 새 핸들을 만든다.
    #[must_use]
    pub const fn new(id: AssetId, generation: u32) -> Self {
        Self {
            id,
            generation,
            _marker: PhantomData,
        }
    }

    /// 자산 슬롯 id.
    #[must_use]
    pub const fn id(self) -> AssetId {
        self.id
    }

    /// 자산 generation.
    #[must_use]
    pub const fn generation(self) -> u32 {
        self.generation
    }
}

impl<T> Clone for Handle<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Handle<T> {}

impl<T> fmt::Debug for Handle<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Handle")
            .field("id", &self.id)
            .field("generation", &self.generation)
            .finish()
    }
}

impl<T> PartialEq for Handle<T> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.generation == other.generation
    }
}

impl<T> Eq for Handle<T> {}

impl<T> PartialOrd for Handle<T> {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> Ord for Handle<T> {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        (self.id, self.generation).cmp(&(other.id, other.generation))
    }
}

impl<T> core::hash::Hash for Handle<T> {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.id.hash(state);
        self.generation.hash(state);
    }
}

/// 파일 바이트에서 로드 가능한 자산 타입.
pub trait Asset: Sized + 'static {
    /// 파일 바이트를 자산 값으로 변환한다.
    fn load(bytes: &[u8]) -> Result<Self, String>;
}

/// 원본 바이트를 그대로 보관하는 자산 타입.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BytesAsset {
    /// 파일 바이트.
    pub bytes: Vec<u8>,
}

impl Asset for BytesAsset {
    fn load(bytes: &[u8]) -> Result<Self, String> {
        Ok(Self {
            bytes: bytes.to_vec(),
        })
    }
}

/// UTF-8 텍스트 자산.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextAsset {
    /// 텍스트 내용.
    pub text: String,
}

impl Asset for TextAsset {
    fn load(bytes: &[u8]) -> Result<Self, String> {
        String::from_utf8(bytes.to_vec())
            .map(|text| Self { text })
            .map_err(|err| err.to_string())
    }
}

/// 자산 서버 에러.
#[derive(Debug, thiserror::Error)]
pub enum AssetError {
    /// 파일 시스템 에러.
    #[error("asset file error for {path}: {message}")]
    Io {
        /// 대상 경로.
        path: PathBuf,
        /// 에러 메시지.
        message: String,
    },
    /// 자산 디코딩 실패.
    #[error("asset decode error for {path}: {message}")]
    Decode {
        /// 대상 경로.
        path: PathBuf,
        /// 에러 메시지.
        message: String,
    },
    /// 핸들이 현재 generation과 맞지 않는다.
    #[error("invalid asset handle id={id:?} generation={generation}")]
    InvalidHandle {
        /// 자산 id.
        id: AssetId,
        /// 요청 generation.
        generation: u32,
    },
    /// 자산 id가 더 이상 할당될 수 없다.
    #[error("asset id overflow")]
    IdOverflow,
    /// notify 감시 초기화 또는 이벤트 처리 실패.
    #[error("asset hot reload error: {0}")]
    Watch(String),
}

/// 자산 서버 이벤트.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetEvent<T> {
    /// 파일 reload가 성공했다.
    Reloaded {
        /// reload 전 핸들.
        old: Handle<T>,
        /// reload 후 핸들.
        new: Handle<T>,
        /// reload된 파일 경로.
        path: PathBuf,
    },
    /// 파일 변경은 감지했지만 reload가 실패했다. 기존 자산은 유지된다.
    ReloadFailed {
        /// 현재 유효한 핸들.
        handle: Handle<T>,
        /// reload 시도 경로.
        path: PathBuf,
        /// 실패 메시지.
        message: String,
    },
}

struct AssetEntry<T> {
    asset: T,
    generation: u32,
    path: PathBuf,
}

/// 타입별 자산 서버.
///
/// `AssetServer<Texture>`와 `AssetServer<TextAsset>`처럼 자산 타입마다 별도로 사용한다.
/// 모든 순회 가능한 내부 맵은 `BTreeMap` 기반이라 디버깅 출력과 테스트 순서가 안정적이다.
pub struct AssetServer<T: Asset> {
    entries: BTreeMap<AssetId, AssetEntry<T>>,
    path_to_id: BTreeMap<PathBuf, AssetId>,
    next_id: u32,
    watcher: Option<AssetWatcher>,
}

impl<T: Asset> Default for AssetServer<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Asset> AssetServer<T> {
    /// 핫 리로드가 꺼진 빈 서버.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
            path_to_id: BTreeMap::new(),
            next_id: 0,
            watcher: None,
        }
    }

    /// 핫 리로드가 켜진 빈 서버.
    pub fn with_hot_reload() -> Result<Self, AssetError> {
        Ok(Self {
            entries: BTreeMap::new(),
            path_to_id: BTreeMap::new(),
            next_id: 0,
            watcher: Some(AssetWatcher::new()?),
        })
    }

    /// 파일을 로드한다. 이미 로드된 경로면 현재 핸들을 반환한다.
    pub fn load_path(&mut self, path: impl AsRef<Path>) -> Result<Handle<T>, AssetError> {
        let path = canonical_path(path.as_ref())?;
        if let Some(&id) = self.path_to_id.get(&path) {
            return self
                .current_handle(id)
                .ok_or(AssetError::InvalidHandle { id, generation: 0 });
        }

        let asset = load_asset::<T>(&path)?;
        let id = self.allocate_id()?;
        let generation = 0;
        self.entries.insert(
            id,
            AssetEntry {
                asset,
                generation,
                path: path.clone(),
            },
        );
        self.path_to_id.insert(path.clone(), id);
        if let Some(watcher) = &mut self.watcher {
            watcher.watch_asset_path(&path)?;
        }
        Ok(Handle::new(id, generation))
    }

    /// 핸들이 현재 유효한지 확인한다.
    #[must_use]
    pub fn is_valid(&self, handle: Handle<T>) -> bool {
        self.entries
            .get(&handle.id)
            .is_some_and(|entry| entry.generation == handle.generation)
    }

    /// 현재 generation이 맞는 경우 자산을 반환한다.
    #[must_use]
    pub fn get(&self, handle: Handle<T>) -> Option<&T> {
        self.entries
            .get(&handle.id)
            .and_then(|entry| (entry.generation == handle.generation).then_some(&entry.asset))
    }

    /// 현재 generation이 맞는 경우 자산을 가변 반환한다.
    #[must_use]
    pub fn get_mut(&mut self, handle: Handle<T>) -> Option<&mut T> {
        self.entries
            .get_mut(&handle.id)
            .and_then(|entry| (entry.generation == handle.generation).then_some(&mut entry.asset))
    }

    /// 핸들의 최신 generation을 반환한다.
    #[must_use]
    pub fn refresh_handle(&self, handle: Handle<T>) -> Option<Handle<T>> {
        self.current_handle(handle.id)
    }

    /// 핸들이 가리키는 파일을 즉시 다시 로드한다.
    pub fn reload(&mut self, handle: Handle<T>) -> Result<Handle<T>, AssetError> {
        if !self.is_valid(handle) {
            return Err(AssetError::InvalidHandle {
                id: handle.id,
                generation: handle.generation,
            });
        }
        self.reload_id(handle.id)
    }

    /// 핫 리로드 이벤트를 처리한다.
    ///
    /// 변경이 감지된 파일만 reload한다. reload 실패 시 기존 자산은 유지되고
    /// [`AssetEvent::ReloadFailed`]가 반환된다.
    pub fn poll_hot_reload(&mut self) -> Vec<AssetEvent<T>> {
        let changed = match &mut self.watcher {
            Some(watcher) => watcher.take_changed_paths(),
            None => return Vec::new(),
        };
        let mut events = Vec::new();
        for path in changed {
            let Some(&id) = self.path_to_id.get(&path) else {
                continue;
            };
            let Some(old) = self.current_handle(id) else {
                continue;
            };
            match self.reload_id(id) {
                Ok(new) => events.push(AssetEvent::Reloaded {
                    old,
                    new,
                    path: path.clone(),
                }),
                Err(err) => events.push(AssetEvent::ReloadFailed {
                    handle: old,
                    path: path.clone(),
                    message: err.to_string(),
                }),
            }
        }
        events
    }

    /// 현재 로드된 자산 수.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 로드된 자산이 없는가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn allocate_id(&mut self) -> Result<AssetId, AssetError> {
        let id = AssetId(self.next_id);
        self.next_id = self.next_id.checked_add(1).ok_or(AssetError::IdOverflow)?;
        Ok(id)
    }

    fn current_handle(&self, id: AssetId) -> Option<Handle<T>> {
        self.entries
            .get(&id)
            .map(|entry| Handle::new(id, entry.generation))
    }

    fn reload_id(&mut self, id: AssetId) -> Result<Handle<T>, AssetError> {
        let path = self
            .entries
            .get(&id)
            .map(|entry| entry.path.clone())
            .ok_or(AssetError::InvalidHandle { id, generation: 0 })?;
        let asset = load_asset::<T>(&path)?;
        let entry = self
            .entries
            .get_mut(&id)
            .ok_or(AssetError::InvalidHandle { id, generation: 0 })?;
        entry.asset = asset;
        entry.generation = entry.generation.saturating_add(1);
        Ok(Handle::new(id, entry.generation))
    }
}

fn canonical_path(path: &Path) -> Result<PathBuf, AssetError> {
    fs::canonicalize(path).map_err(|err| AssetError::Io {
        path: path.to_path_buf(),
        message: err.to_string(),
    })
}

fn load_asset<T: Asset>(path: &Path) -> Result<T, AssetError> {
    let bytes = fs::read(path).map_err(|err| AssetError::Io {
        path: path.to_path_buf(),
        message: err.to_string(),
    })?;
    T::load(&bytes).map_err(|message| AssetError::Decode {
        path: path.to_path_buf(),
        message,
    })
}

struct AssetWatcher {
    _watcher: RecommendedWatcher,
    rx: Receiver<notify::Result<notify::Event>>,
    watched_dirs: BTreeSet<PathBuf>,
}

impl AssetWatcher {
    fn new() -> Result<Self, AssetError> {
        let (tx, rx) = mpsc::channel();
        let watcher = notify::recommended_watcher(move |event| {
            let _ = tx.send(event);
        })
        .map_err(|err| AssetError::Watch(err.to_string()))?;
        Ok(Self {
            _watcher: watcher,
            rx,
            watched_dirs: BTreeSet::new(),
        })
    }

    fn watch_asset_path(&mut self, path: &Path) -> Result<(), AssetError> {
        let dir = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        if !self.watched_dirs.insert(dir.clone()) {
            return Ok(());
        }
        self._watcher
            .watch(&dir, RecursiveMode::NonRecursive)
            .map_err(|err| AssetError::Watch(err.to_string()))
    }

    fn take_changed_paths(&mut self) -> BTreeSet<PathBuf> {
        let mut changed = BTreeSet::new();
        while let Ok(event) = self.rx.try_recv() {
            match event {
                Ok(event) => {
                    for path in event.paths {
                        if let Ok(path) = fs::canonicalize(&path) {
                            changed.insert(path);
                        }
                    }
                }
                Err(err) => tracing::warn!(error = %err, "asset file watch event failed"),
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::thread;
    use std::time::Duration;

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new() -> Self {
            let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("np_assets_test_{}_{}", std::process::id(), id));
            fs::create_dir_all(&path).expect("temp dir");
            Self { path }
        }

        fn file(&self, name: &str) -> PathBuf {
            self.path.join(name)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn load_text_asset_from_path() {
        let temp = TempDir::new();
        let path = temp.file("hello.txt");
        fs::write(&path, "hello").expect("write asset");

        let mut server = AssetServer::<TextAsset>::new();
        let handle = server.load_path(&path).expect("load text");

        assert_eq!(server.len(), 1);
        assert!(server.is_valid(handle));
        assert_eq!(server.get(handle).expect("text").text, "hello");
    }

    #[test]
    fn reload_invalidates_previous_generation() {
        let temp = TempDir::new();
        let path = temp.file("value.txt");
        fs::write(&path, "one").expect("write one");

        let mut server = AssetServer::<TextAsset>::new();
        let old = server.load_path(&path).expect("load text");
        fs::write(&path, "two").expect("write two");
        let new = server.reload(old).expect("reload");

        assert_eq!(old.id(), new.id());
        assert_eq!(new.generation(), old.generation() + 1);
        assert!(!server.is_valid(old));
        assert!(server.get(old).is_none());
        assert_eq!(server.get(new).expect("new text").text, "two");
    }

    #[test]
    fn failed_reload_keeps_previous_generation_valid() {
        let temp = TempDir::new();
        let path = temp.file("value.txt");
        fs::write(&path, "ok").expect("write ok");

        let mut server = AssetServer::<TextAsset>::new();
        let handle = server.load_path(&path).expect("load text");
        fs::write(&path, [0xff, 0xfe, 0xfd]).expect("write invalid utf8");

        assert!(server.reload(handle).is_err());
        assert!(server.is_valid(handle));
        assert_eq!(server.get(handle).expect("old text").text, "ok");
    }

    #[test]
    fn hot_reload_from_tempdir_updates_generation() {
        let temp = TempDir::new();
        let path = temp.file("watched.txt");
        fs::write(&path, "first").expect("write first");

        let mut server = AssetServer::<TextAsset>::with_hot_reload().expect("server");
        let old = server.load_path(&path).expect("load watched");
        fs::write(&path, "second").expect("write second");

        let mut reloaded = None;
        for _ in 0..100 {
            for event in server.poll_hot_reload() {
                if let AssetEvent::Reloaded { old, new, .. } = event {
                    reloaded = Some((old, new));
                }
            }
            if reloaded.is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }

        let (event_old, new) = reloaded.expect("hot reload event");
        assert_eq!(event_old, old);
        assert_eq!(new.id(), old.id());
        assert_eq!(new.generation(), old.generation() + 1);
        assert!(!server.is_valid(old));
        assert_eq!(server.get(new).expect("new text").text, "second");
    }
}
