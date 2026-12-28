//! Memory accounting: what each cache holds, and what the catalog's records take beside them
//! (`library.memory`, and `ui.inspect` → `memory` with the frontend's own caches added).
//!
//! The numbers are the caches' own bookkeeping (pixels held), not the process's resident size: the
//! allocator keeps freed pages for reuse and the GPU driver maps device buffers, so `ps`/`time -l`
//! report more. A binary built with a heap profiler installs [`set_heap_stats`] (e.g.
//! `lightcraft-cli` with `--features dhat-heap`) to add live/peak heap bytes.

pub mod pressure;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};

use serde::Serialize;

use crate::mobile_memory::{orcamento_mobile, teto_cache_disco_sugerido, Orcamento};

/// The memory budget: one number from which every cache's share is derived.
///
/// On the desktop the shares are the historical ones: half for the engine's caches (decoded
/// sources and rendered previews), evicted least recently used *across* them
/// ([`crate::media::MediaCache`]); a quarter for the working memory of decodes in flight
/// ([`work_gate`]); an eighth for the GPU renderer's pool of recycled buffers (trimmed when
/// the app is idle). The UI's own caches take shares on top of those, which may add up to
/// more than the budget: a quarter for the idle per-view stage caches and a quarter for the
/// grid's thumbnail textures (`ui.inspect` -> `memory` reports both). An export batch may,
/// in addition, hold up to twice the budget in photos rendering side by side
/// ([`export_gate`]): transient memory, given back when the batch ends.
///
/// On a phone that arithmetic gets the process killed, so once the Android host registers
/// the device ([`set_mobile_memory_profile`], from `ActivityManager` numbers) the budget
/// and every share come from [`crate::mobile_memory`]: an envelope sized to the device
/// class (weak/medium/strong, at most 384/768/1280 MiB) split into shares that always sum
/// to the envelope, system reserve included, and an export gate capped at the usable part
/// of the envelope instead of twice the budget. Even with no registered device the Android
/// path falls back to the conservative unknown-device envelope, never the desktop cap.
///
/// Default: a quarter of the machine's RAM ([`total_ram`]: a container's or cgroup's memory
/// limit when smaller), at most 1.5 GiB, or the mobile envelope on Android.
/// `LIGHTCRAFT_MEMORY_MB` and [`set_budget`] are manual overrides and always win over the
/// automatic value; on a phone their shares are the mobile shares rescaled to the manual
/// total. The catalog is no cache: the budget doesn't limit it, and
/// [`MemoryReport::catalog`] reports it beside them.
pub fn default_budget() -> usize {
    resolve_default_budget(env_override_mb(), mobile_profile(), total_ram(), cfg!(target_os = "android"))
}

/// The manual override from the environment, in MB (at least 64), when set.
fn env_override_mb() -> Option<usize> {
    std::env::var("LIGHTCRAFT_MEMORY_MB").ok().and_then(|v| v.trim().parse::<usize>().ok()).filter(|m| *m >= 64)
}

/// Which automatic budget applies, in priority order: the manual environment override,
/// then the registered mobile device's envelope, then (Android with no device registered:
/// the JNI read failed or never ran) the conservative unknown-device envelope, and only
/// off Android the desktop rule ([`budget_for`]). Pure, so the priority is unit-tested
/// without touching process state.
fn resolve_default_budget(env_mb: Option<usize>, mobile: Option<Orcamento>, total: Option<usize>, android: bool) -> usize {
    if let Some(mb) = env_mb.filter(|m| *m >= 64) {
        return mb.saturating_mul(1 << 20);
    }
    if let Some(profile) = mobile {
        return usize::try_from(profile.total_bytes).unwrap_or(usize::MAX);
    }
    if android {
        return usize::try_from(orcamento_mobile(None, None, false).total_bytes).unwrap_or(usize::MAX);
    }
    budget_for(total)
}

/// The mobile device profile the host registered ([`set_mobile_memory_profile`]), if any.
static MOBILE_PROFILE: Mutex<Option<Orcamento>> = Mutex::new(None);

/// Whether the current budget was set manually ([`set_budget`]): a device profile
/// registered afterwards rescales the shares but must not replace the manual total.
static MANUAL_BUDGET: AtomicBool = AtomicBool::new(false);

/// The registered mobile profile, when the host has told us about the device.
pub fn mobile_profile() -> Option<Orcamento> {
    *MOBILE_PROFILE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The profile in force: the registered device's, or on Android with none
/// registered the unknown-device one (weak, conservative), or `None` on the
/// desktop. Every mobile cap (preview edge, threads, disk cache) reads this,
/// so a failed JNI read still caps instead of falling back to desktop sizes.
fn profile_or_unknown() -> Option<Orcamento> {
    mobile_profile().or_else(|| {
        #[cfg(target_os = "android")]
        {
            Some(orcamento_mobile(None, None, false))
        }
        #[cfg(not(target_os = "android"))]
        {
            None
        }
    })
}

/// Is a phone profile in force (registered, or Android with none registered)?
/// Desktop: false. The switch for phone-only caps that have no desktop value.
pub fn is_mobile() -> bool {
    profile_or_unknown().is_some()
}

/// Long edge (px) a preview-level source is decoded at: the device class's
/// `preview_max_px` on a phone (weak 1600, medium 2048, strong 2560), the
/// historical 2560 on the desktop. `SourceLevel::Preview::max_edge` is this.
pub fn preview_max_px() -> usize {
    preview_max_px_for(profile_or_unknown())
}

/// [`preview_max_px`] under an explicit profile. Pure, for tests.
pub fn preview_max_px_for(mobile: Option<Orcamento>) -> usize {
    mobile.map_or(2560, |o| o.preview_max_px as usize)
}

/// Thread caps on a phone: `(render, export)` — weak 1/1, medium 2/2, strong
/// 4/3. `None` on the desktop (no cap beyond each pool's own sizing).
pub fn thread_caps() -> Option<(usize, usize)> {
    thread_caps_for(profile_or_unknown())
}

/// [`thread_caps`] under an explicit profile. Pure, for tests.
pub fn thread_caps_for(mobile: Option<Orcamento>) -> Option<(usize, usize)> {
    mobile.map(|o| (o.classe.render_threads(), o.classe.export_threads()))
}

/// `desired` threads held to the phone's render cap (unchanged on desktop).
/// Every render-side pool (UI workers, preview builds, import reads, face
/// scan) sizes through this, so no pool quietly reopens the thread flood the
/// class cap exists to stop. At least one thread always.
pub fn capped_render_threads(desired: usize) -> usize {
    capped_threads(desired, thread_caps().map(|(render, _)| render))
}

/// `desired` export lanes held to the phone's export cap (desktop unchanged).
pub fn capped_export_threads(desired: usize) -> usize {
    capped_threads(desired, thread_caps().map(|(_, export)| export))
}

/// `desired` held to `cap` when there is one, never below one. Pure.
pub fn capped_threads(desired: usize, cap: Option<usize>) -> usize {
    cap.map_or(desired, |c| desired.min(c)).max(1)
}

/// Cap rayon's global pool at `threads` (the pipeline/raster/codecs parallel
/// loops run there). Rayon only accepts a global pool once: the host registers
/// the device before any render, so this normally wins; if something already
/// started the pool (or `RAYON_NUM_THREADS` asked for fewer), the existing
/// size stands and the other pools still cap — logged, never silent. A
/// `RAYON_NUM_THREADS` below the cap is respected, above it is not.
fn cap_rayon_global_pool(threads: usize) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let env = std::env::var("RAYON_NUM_THREADS").ok().and_then(|v| v.trim().parse::<usize>().ok()).filter(|n| *n > 0);
        let threads = capped_threads(threads, env).max(1);
        match rayon::ThreadPoolBuilder::new().num_threads(threads).thread_name(|i| format!("lc-rayon-{i}")).build_global() {
            Ok(()) => log::info!("rayon global pool capped at {threads} thread(s) for this device class"),
            Err(e) => log::warn!(
                "rayon global pool already started ({e}); its size stands, render/export pools still cap at the device class"
            ),
        }
    }
    #[cfg(target_arch = "wasm32")]
    let _ = threads;
}

/// Disk-cache budget cap on a phone for `free` bytes free on the cache's
/// drive: a small share of the free space, with a per-class ceiling (weak
/// 512 MiB, medium 1 GiB, strong 2 GiB), never the desktop's 2 GiB floor.
/// `free: None` (not read yet / unreadable) is the conservative 128 MiB.
/// `None` on the desktop: no cap beyond the library-size formula.
pub fn disk_cache_cap(free: Option<u64>) -> Option<u64> {
    disk_cache_cap_for(free, profile_or_unknown())
}

/// [`disk_cache_cap`] under an explicit profile. Pure, for tests.
pub fn disk_cache_cap_for(free: Option<u64>, mobile: Option<Orcamento>) -> Option<u64> {
    mobile.map(|o| teto_cache_disco_sugerido(free, o.classe))
}

/// Register the phone this process runs on, from the numbers the Android host read out of
/// `ActivityManager` (`MemoryInfo.totalMem`, the effective per-app limit from
/// `getMemoryClass()`/`getLargeMemoryClass()`, `isLowRamDevice()`); the engine itself
/// makes no JNI calls. The budget becomes the device envelope and every share
/// ([`cache_share`], [`work_gate`], the GPU pool, [`stage_share`], [`thumb_share`],
/// [`export_gate`]) follows it at once — unless a manual override
/// (`LIGHTCRAFT_MEMORY_MB` or an earlier [`set_budget`]) is in force, which keeps its
/// total and only rescales the shares. Call it before creating sessions, whose caches
/// take their share when built. Returns the effective envelope (the device one, or
/// rescaled to the manual total).
pub fn set_mobile_memory_profile(ram_total_bytes: Option<u64>, per_app_limit_bytes: Option<u64>, low_ram: bool) -> Orcamento {
    let profile = orcamento_mobile(ram_total_bytes, per_app_limit_bytes, low_ram);
    cap_rayon_global_pool(profile.classe.render_threads());
    *MOBILE_PROFILE.lock().unwrap_or_else(|e| e.into_inner()) = Some(profile);
    if env_override_mb().is_some() || MANUAL_BUDGET.load(Ordering::Relaxed) {
        // Manual total wins; re-apply so the gates and pool pick up the mobile shares.
        apply(budget());
    } else {
        let total = usize::try_from(profile.total_bytes).unwrap_or(usize::MAX);
        BUDGET.store(total, Ordering::Relaxed);
        apply(total);
    }
    profile.com_total(budget() as u64)
}

/// How `budget` is split between the caches and gates that hold memory at the same time.
/// On a phone ([`shares_for`] with a profile) the held shares plus the reserve sum to the
/// budget exactly; on the desktop they are the historical shares, whose stage/thumbnail
/// quarters ride on top of the budget (see [`default_budget`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BudgetShares {
    /// The engine's caches (decoded sources and rendered previews).
    pub cache: usize,
    /// Working memory of decodes in flight ([`work_gate`]).
    pub work: usize,
    /// The GPU renderer's pool of recycled buffers.
    pub gpu_pool: usize,
    /// The UI's idle per-view stage caches.
    pub stage: usize,
    /// The grid's thumbnail textures.
    pub thumb: usize,
    /// Photos of an export batch rendering side by side ([`export_gate`]): transient,
    /// not held beside the caches, so not part of [`BudgetShares::held_sum`].
    pub export: usize,
    /// Headroom nothing may spend: on a phone the system reserve, on the desktop the
    /// eighth left after cache/work/pool (before the UI's quarters ride on top).
    pub reserve: usize,
}

impl BudgetShares {
    /// Everything held at once besides transient export work, reserve included. On a
    /// phone this is the budget itself, never more.
    pub fn held_sum(&self) -> usize {
        self.cache
            .saturating_add(self.work)
            .saturating_add(self.gpu_pool)
            .saturating_add(self.stage)
            .saturating_add(self.thumb)
            .saturating_add(self.reserve)
    }
}

/// The shares of `budget` under `mobile` (a phone: the profile's shares rescaled to
/// `budget`, so a manual total keeps mobile proportions) or without one (the desktop
/// shares). Pure, so both arithmetics are unit-tested side by side.
pub fn shares_for(budget: usize, mobile: Option<Orcamento>) -> BudgetShares {
    match mobile {
        Some(profile) => {
            let o = profile.com_total(budget as u64);
            let bytes = |v: u64| usize::try_from(v).unwrap_or(usize::MAX);
            BudgetShares {
                cache: bytes(o.caches_engine),
                work: bytes(o.decodes),
                gpu_pool: bytes(o.pool_gpu),
                stage: bytes(o.stage_caches),
                thumb: bytes(o.texturas_grade),
                export: bytes(o.utilizavel_bytes()),
                reserve: bytes(o.reserva_sistema),
            }
        }
        None => BudgetShares {
            cache: budget / 2,
            work: budget / 4,
            gpu_pool: budget / 8,
            stage: budget / 4,
            thumb: budget / 4,
            export: budget.saturating_mul(2),
            reserve: budget / 8,
        },
    }
}

/// The shares in force for `budget`: the registered device's, or on Android with no
/// device registered the unknown-device profile's (so the shares respect the envelope
/// even when the JNI read failed), or the desktop shares elsewhere.
fn current_shares(budget: usize) -> BudgetShares {
    shares_for(budget, profile_or_unknown())
}

/// The desktop automatic budget for `total` bytes the process may use: a quarter of it, at most 1.5 GiB
/// (1.5 GiB when unknown; Android never reaches this, see [`resolve_default_budget`]). No floor: under a small cgroup limit (128 MiB) a floor above the quarter
/// would let the caches alone outgrow the limit, and the kernel kills the process.
fn budget_for(total: Option<usize>) -> usize {
    let cap = 3usize << 29; // 1.5 GiB
    match total {
        // at least a byte: 0 means "not computed yet" to [`budget`]
        Some(ram) => (ram / 4).clamp(1, cap),
        None => cap,
    }
}

/// Memory the process may use (bytes), when the platform tells us without native calls: physical
/// RAM, held on Linux to the memory limit of the process's cgroup (a container, a Flatpak, a
/// systemd scope with `MemoryMax`, a CI runner) when that is smaller.
pub(crate) fn total_ram() -> Option<usize> {
    #[cfg(target_os = "linux")]
    {
        lightcraft_sysmem::effective_total().map(|b| usize::try_from(b).unwrap_or(usize::MAX))
    }
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("/usr/sbin/sysctl").args(["-n", "hw.memsize"]).output().ok()?;
        String::from_utf8_lossy(&out.stdout).trim().parse().ok()
    }
    #[cfg(target_os = "freebsd")]
    {
        let out = std::process::Command::new("/sbin/sysctl").args(["-n", "hw.physmem"]).output().ok()?;
        String::from_utf8_lossy(&out.stdout).trim().parse().ok()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "freebsd")))]
    {
        None
    }
}

/// Memory the system can give now without swapping (bytes), when the platform tells us without native calls: free and
/// reclaimable memory on Linux, held to the room left under the process's cgroup limit when that is smaller; the
/// installed memory elsewhere ([`total_ram`]; macOS compresses and purges memory, so "free" says little there). `None`
/// when it is not known: the caller then applies its own fallback bound.
pub(crate) fn available_ram() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        lightcraft_sysmem::available()
    }
    #[cfg(not(target_os = "linux"))]
    {
        total_ram().map(|b| b as u64)
    }
}

/// A demand-driven sample for loupe look-ahead. Procfs and cgroup reads run off the UI thread.
#[derive(Debug, Default)]
pub struct NeighbourMemory {
    #[cfg(target_os = "linux")]
    next: Option<web_time::Instant>,
    #[cfg(target_os = "linux")]
    sample: Option<std::sync::mpsc::Receiver<Option<u64>>>,
    available: Option<u64>,
}

impl NeighbourMemory {
    /// At most one read every two seconds. The caller can wake for a pending sample or while
    /// speculative work is limited by pressure, even if the open photo hasn't changed.
    pub fn poll(&mut self) -> bool {
        #[cfg(target_os = "linux")]
        {
            if let Some(rx) = &self.sample {
                match rx.try_recv() {
                    Ok(available) => self.available = available,
                    Err(std::sync::mpsc::TryRecvError::Empty) => return true,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
                }
                self.sample = None;
            }
            let now = web_time::Instant::now();
            if self.next.is_none_or(|next| now >= next) {
                self.next = Some(now + std::time::Duration::from_secs(2));
                let (tx, rx) = std::sync::mpsc::channel();
                if std::thread::Builder::new()
                    .name("look-ahead-memory".into())
                    .spawn(move || {
                        let _ = tx.send(lightcraft_sysmem::available());
                    })
                    .is_ok()
                {
                    self.sample = Some(rx);
                }
            }
            self.sample.is_some()
        }
        #[cfg(not(target_os = "linux"))]
        {
            false
        }
    }

    pub fn available(&self) -> Option<u64> {
        self.available
    }
}

/// The most the neighbours' preparation can hold when headroom is known to be ample: three
/// eighths of the budget, 576 MiB at the default 1.5 GiB, enough for one decode of a 45 MP raw.
pub fn neighbour_share(budget: u64) -> u64 {
    neighbour_share_for(budget, profile_or_unknown())
}

/// [`neighbour_share`] under an explicit profile: on a phone speculative preparation is
/// capped at the decode share of the envelope, so look-ahead alone cannot spend what the
/// foreground decode and the caches were promised.
fn neighbour_share_for(budget: u64, mobile: Option<Orcamento>) -> u64 {
    let desktop = budget / 8 * 3;
    match mobile {
        Some(profile) => desktop.min(profile.com_total(budget).decodes),
        None => desktop,
    }
}

/// The speculative share leaves the foreground its own decode allowance. When live headroom
/// is known, reserve at least a quarter of the budget (or the foreground's own, if more) first and
/// leave half the remainder to other activity, up to [`neighbour_share`]. Where no live sample
/// exists (every platform but Linux) it is three sixteenths of the budget: below the share that
/// known headroom allows, yet at the default 1.5 GiB budget (288 MiB) enough for one decode of a
/// 24 MP raw.
pub fn neighbour_room(budget: u64, available: Option<u64>, foreground: u64) -> u64 {
    match available {
        Some(bytes) => neighbour_share(budget).min(bytes.saturating_sub((budget / 4).max(foreground)) / 2),
        None => budget / 16 * 3,
    }
}

static BUDGET: AtomicUsize = AtomicUsize::new(0);

/// The current budget (bytes).
pub fn budget() -> usize {
    match BUDGET.load(Ordering::Relaxed) {
        0 => {
            let b = default_budget();
            BUDGET.store(b, Ordering::Relaxed);
            apply(b);
            b
        }
        b => b,
    }
}

/// Back to the automatic budget ([`default_budget`], which may be under the 64 MiB an explicit
/// budget needs: a quarter of a small cgroup limit). Returns it.
pub fn reset_budget() -> usize {
    MANUAL_BUDGET.store(false, Ordering::Relaxed);
    BUDGET.store(0, Ordering::Relaxed);
    budget()
}

/// Change the budget (bytes, at least 64 MiB) for the process: the decode gate and the GPU pool
/// follow at once; sessions apply their cache share with [`crate::Session::set_memory_budget`].
pub fn set_budget(bytes: usize) -> usize {
    let b = bytes.max(64 << 20);
    MANUAL_BUDGET.store(true, Ordering::Relaxed);
    BUDGET.store(b, Ordering::Relaxed);
    apply(b);
    b
}

fn apply(b: usize) {
    let shares = current_shares(b);
    if let Some(g) = GATE.get() {
        g.set_limit(shares.work);
    }
    if let Some(g) = EXPORT_GATE.get() {
        g.set_limit(shares.export);
    }
    lightcraft_gpu::set_pool_limit(shares.gpu_pool as u64);
}

/// Share of the budget for the engine's caches.
pub fn cache_share(budget: usize) -> usize {
    current_shares(budget).cache
}

/// Share of the budget for the UI's idle per-view stage caches.
pub fn stage_share(budget: usize) -> usize {
    current_shares(budget).stage
}

/// Share of the budget for the grid's thumbnail textures.
pub fn thumb_share(budget: usize) -> usize {
    current_shares(budget).thumb
}

/// A weighted semaphore over bytes of working memory: [`WorkGate::acquire`] waits while other
/// holders already use the limit (one holder may always proceed, whatever its size).
pub struct WorkGate {
    /// Bytes held and the limit. Held is a `u128`: callers weigh work with saturating maths, so a
    /// permit may hold `usize::MAX`, and the exact total of several such permits still fits, so
    /// releasing one in any order leaves the others counted (issue #2576).
    state: Mutex<(u128, usize)>,
    cv: Condvar,
}

/// Bytes held from a [`WorkGate`] until dropped.
pub struct Permit<'a> {
    gate: &'a WorkGate,
    bytes: usize,
}

impl WorkGate {
    pub fn new(limit: usize) -> WorkGate {
        WorkGate { state: Mutex::new((0, limit)), cv: Condvar::new() }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, (u128, usize)> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set_limit(&self, limit: usize) {
        self.lock().1 = limit;
        self.cv.notify_all();
    }

    /// Bytes held now (at most `usize::MAX`) and the limit.
    pub fn usage(&self) -> (usize, usize) {
        let g = self.lock();
        (usize::try_from(g.0).unwrap_or(usize::MAX), g.1)
    }

    /// Hold `bytes`, waiting until they fit (or nothing else is held). Even `usize::MAX` bytes on
    /// a gate whose limit is `usize::MAX` make the next holder wait.
    pub fn acquire(&self, bytes: usize) -> Permit<'_> {
        let mut g = self.lock();
        while g.0 > 0 && g.0.saturating_add(bytes as u128) > g.1 as u128 {
            g = self.cv.wait(g).unwrap_or_else(|e| e.into_inner());
        }
        g.0 = g.0.saturating_add(bytes as u128);
        Permit { gate: self, bytes }
    }

    /// [`WorkGate::acquire`] that gives up, returning `None`, once `cancel` is set while waiting.
    pub fn acquire_unless(&self, bytes: usize, cancel: &std::sync::atomic::AtomicBool) -> Option<Permit<'_>> {
        self.acquire_until(bytes, || cancel.load(std::sync::atomic::Ordering::Relaxed))
    }

    /// [`WorkGate::acquire`] that gives up, returning `None`, once `give_up` says so: it is asked
    /// before each wait (at least every 50 ms, so a change of what it looks at is seen while
    /// waiting) and once more before the bytes are taken.
    pub fn acquire_until(&self, bytes: usize, give_up: impl Fn() -> bool) -> Option<Permit<'_>> {
        let mut g = self.lock();
        while g.0 > 0 && g.0.saturating_add(bytes as u128) > g.1 as u128 {
            if give_up() {
                return None;
            }
            g = self.cv.wait_timeout(g, std::time::Duration::from_millis(50)).unwrap_or_else(|e| e.into_inner()).0;
        }
        if give_up() {
            return None;
        }
        g.0 = g.0.saturating_add(bytes as u128);
        Some(Permit { gate: self, bytes })
    }

    /// Hold `bytes` without waiting (interactive work): counted, so background work waits for it.
    pub fn acquire_urgent(&self, bytes: usize) -> Permit<'_> {
        let mut g = self.lock();
        g.0 = g.0.saturating_add(bytes as u128);
        Permit { gate: self, bytes }
    }
}

impl Drop for Permit<'_> {
    fn drop(&mut self) {
        let mut g = self.gate.lock();
        g.0 = g.0.saturating_sub(self.bytes as u128);
        drop(g);
        self.gate.cv.notify_all();
    }
}

thread_local! {
    static BACKGROUND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Run `f` as background work (grid thumbnails, neighbour prefetch): its decodes wait at the
/// [`work_gate`] while interactive work holds the memory.
pub fn in_background<R>(f: impl FnOnce() -> R) -> R {
    let was = BACKGROUND.with(|b| b.replace(true));
    let r = f();
    BACKGROUND.with(|b| b.set(was));
    r
}

/// Is this thread running background work ([`in_background`])?
pub fn is_background() -> bool {
    BACKGROUND.with(|b| b.get())
}

/// The process-wide gate for decodes and import probes (limit: the budget's work share).
pub fn work_gate() -> &'static WorkGate {
    GATE.get_or_init(|| WorkGate::new(current_shares(budget()).work))
}

static GATE: OnceLock<WorkGate> = OnceLock::new();

/// The process-wide gate for the photos of an export batch rendering side by side
/// ([`crate::export::run_batch`]; limit: the budget's export share — twice the budget on
/// the desktop, the usable envelope on a phone). Separate from [`work_gate`], which the
/// decodes inside each export take: one gate held across the other's acquire could deadlock.
pub fn export_gate() -> &'static WorkGate {
    EXPORT_GATE.get_or_init(|| WorkGate::new(export_share(budget())))
}

fn export_share(budget: usize) -> usize {
    current_shares(budget).export
}

static EXPORT_GATE: OnceLock<WorkGate> = OnceLock::new();

/// Entries and bytes held by one cache.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Usage {
    pub count: usize,
    pub bytes: usize,
}

impl Usage {
    pub fn new(count: usize, bytes: usize) -> Usage {
        Usage { count, bytes }
    }
}

/// Heap bytes as counted by an instrumented allocator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeapUsage {
    /// Live heap bytes now.
    pub current: u64,
    /// Highest live heap bytes so far.
    pub peak: u64,
}

/// Device buffers of the GPU renderer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuUsage {
    /// Every device buffer that exists.
    pub allocated: u64,
    /// Of which recycled buffers waiting in the free pool.
    pub pooled: u64,
    /// Of which buffers released since their thread's last submit.
    pub retired: u64,
}

/// What the engine's caches hold, and what the catalog's records take beside them.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryReport {
    /// Decoded thumbnail-level sources (≤ 512 px, linear float).
    pub thumb_sources: Usage,
    /// Decoded preview-level sources (≤ 2560 px, linear float) of the current and prefetched photos.
    pub preview_sources: Usage,
    /// The last full-resolution original (exports, 1:1).
    pub full_source: Usage,
    /// Rendered thumbnails and view renders (8-bit) in memory.
    pub rendered: Usage,
    /// Sum of the above.
    pub engine_bytes: usize,
    pub gpu: GpuUsage,
    /// The memory budget (see [`budget`]) and the engine caches' share of it.
    pub budget: usize,
    pub cache_budget: usize,
    /// Working memory of decodes / probes in flight and its limit ([`work_gate`]).
    pub work_bytes: usize,
    pub work_limit: usize,
    /// The photos the catalog holds, and the least their records take, beside the caches: not in
    /// `engine_bytes`, and no share of the budget limits it. The strings and lists a record owns
    /// come on top of the fixed part counted here ([`catalog_usage`]).
    pub catalog: Usage,
    /// Live/peak heap when the binary counts allocations.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heap: Option<HeapUsage>,
}

static HEAP: OnceLock<fn() -> HeapUsage> = OnceLock::new();
static RELEASE: OnceLock<fn()> = OnceLock::new();

/// Install a hook that hands memory the allocator keeps after frees back to the system (first
/// call wins). The macOS allocator keeps freed large blocks resident (reusable, but counted in
/// the resident size) until the system runs short; the apps install
/// `malloc_zone_pressure_relief` so the resident size follows what is actually held.
pub fn set_release_hook(f: fn()) {
    let _ = RELEASE.set(f);
}

/// Return freed memory to the system now (after large temporaries were dropped: a decode, an
/// import). No-op without a hook.
pub fn release() {
    if let Some(f) = RELEASE.get() {
        f();
    }
}

/// Install the heap counter of an instrumented binary (first call wins).
pub fn set_heap_stats(f: fn() -> HeapUsage) {
    let _ = HEAP.set(f);
}

/// Live/peak heap bytes, when the binary installed a counter.
pub fn heap_stats() -> Option<HeapUsage> {
    HEAP.get().map(|f| f())
}

/// The GPU renderer's device buffers.
pub fn gpu_usage() -> GpuUsage {
    let g = lightcraft_gpu::memory();
    GpuUsage { allocated: g.allocated, pooled: g.pooled, retired: g.retired }
}

/// What the catalog's `photos` records take at least: each one's fixed part, the [`lightcraft_catalog::Photo`]
/// and the counts of the `Arc` it lives in. Counting the strings and lists they own would walk the
/// whole catalog, which takes seconds in a library of a million photos.
pub fn catalog_usage(photos: usize) -> Usage {
    const RECORD: usize = std::mem::size_of::<lightcraft_catalog::Photo>() + 2 * std::mem::size_of::<usize>();
    Usage::new(photos, photos.saturating_mul(RECORD))
}

impl crate::Session {
    /// What the engine's caches hold now.
    pub fn memory_report(&self) -> MemoryReport {
        let (thumb_sources, preview_sources, full_source) = self.media.usage();
        let (n, b) = self.media.rendered.mem_usage();
        let rendered = Usage::new(n, b);
        MemoryReport {
            thumb_sources,
            preview_sources,
            full_source,
            rendered,
            engine_bytes: thumb_sources.bytes + preview_sources.bytes + full_source.bytes + rendered.bytes,
            gpu: gpu_usage(),
            budget: budget(),
            cache_budget: self.media.budget(),
            work_bytes: work_gate().usage().0,
            work_limit: work_gate().usage().1,
            catalog: catalog_usage(self.catalog.len()),
            heap: heap_stats(),
        }
    }

    /// Set the memory budget (bytes; process-wide) and apply this session's cache share.
    pub fn set_memory_budget(&mut self, bytes: usize) -> usize {
        let b = set_budget(bytes);
        self.media.set_budget(cache_share(b));
        b
    }

    /// [`reset_budget`] for the process, and this session's cache share with it.
    pub fn reset_memory_budget(&mut self) -> usize {
        let b = reset_budget();
        self.media.set_budget(cache_share(b));
        b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbour_room_respects_the_budget_and_reserves_foreground_headroom() {
        let budget = 512 << 20;
        let fallback = neighbour_room(budget, None, 0);
        let recovered = neighbour_room(budget, Some(budget * 4), 0);
        assert!(fallback < recovered && recovered < budget);
        assert_eq!(neighbour_room(budget, Some(budget / 8), 0), 0);
        assert!(neighbour_room(budget, Some(budget), budget - fallback) < neighbour_room(budget, Some(budget), 0));
        assert!(neighbour_room(budget / 2, Some(budget * 4), 0) < recovered);
    }

    #[test]
    fn without_a_live_sample_the_room_holds_a_decode_of_a_common_raw() {
        let room = neighbour_room(1536 << 20, None, 0);
        // a 24 MP raw's float plane: 12 bytes a pixel
        assert!(room >= 24_000_000 * 12, "{room} bytes of room");
    }

    #[test]
    fn with_ample_headroom_the_room_holds_a_decode_of_a_45_mp_raw() {
        let budget = 1536 << 20;
        assert!(neighbour_room(budget, Some(budget * 4), 0) >= 45_000_000 * 12);
        assert!(neighbour_room(budget, Some(budget * 4), 0) <= neighbour_share(budget));
        // the foreground's own allowance is still reserved first
        assert_eq!(neighbour_room(budget, Some(budget / 4 + budget / 8), 0), budget / 16);
    }

    /// Inside a container or a systemd scope with `MemoryMax`, the budget is sized from the limit,
    /// not the machine's RAM (#3072).
    #[test]
    #[cfg(target_os = "linux")]
    fn total_ram_honours_the_cgroup_limit() {
        let ram = total_ram().unwrap();
        let info = std::fs::read_to_string("/proc/meminfo").unwrap();
        let physical = lightcraft_sysmem::limits::meminfo_bytes(&info, "MemTotal").unwrap();
        assert!(ram as u64 <= physical);
        let Some(limit) = lightcraft_sysmem::limits::cgroup_memory().limit else {
            lightcraft_testkit::skip!(System, "no cgroup memory limit on this process (run it under `systemd-run --user --scope -p MemoryMax=2G`)");
            return;
        };
        assert!(ram as u64 <= limit, "total_ram {ram} above the cgroup limit {limit}");
    }

    /// The budget stays a quarter of a small limit, not raised to a floor above it (#3072).
    #[test]
    fn the_budget_is_a_quarter_of_the_total_at_most_1_5_gib() {
        const MIB: usize = 1 << 20;
        assert_eq!(budget_for(Some(128 * MIB)), 32 * MIB, "a 128 MiB cgroup limit");
        assert_eq!(budget_for(Some(512 * MIB)), 128 * MIB);
        // 4 GiB and up don't fit a 32-bit usize (wasm32)
        #[cfg(target_pointer_width = "64")]
        {
            assert_eq!(budget_for(Some(4096 * MIB)), 1024 * MIB);
            assert_eq!(budget_for(Some(64 * 1024 * MIB)), 1536 * MIB, "capped");
        }
        assert_eq!(budget_for(None), 1536 * MIB, "unknown");
        assert_eq!(budget_for(Some(0)), 1, "never the 0 that means not computed");
    }

    /// Automatic (`app.memoryBudget {mb: 0}`) goes back to the default budget, which under a cgroup
    /// limit below 256 MiB is less than the 64 MB an explicit budget needs (#3072).
    #[test]
    fn mb_0_goes_back_to_the_automatic_budget() {
        let mut s = crate::Session::new();
        let r = s.execute("app.memoryBudget", &serde_json::json!({"mb": 0}));
        assert!(r.is_ok(), "{r:?}");
        assert_eq!(budget(), default_budget());
        assert!(s.execute("app.memoryBudget", &serde_json::json!({"mb": 32})).is_err(), "an explicit budget is still at least 64 MB");
    }

    /// One profile per device class, from realistic `ActivityManager` numbers.
    fn profiles() -> [(&'static str, Orcamento); 3] {
        use crate::mobile_memory::{ClasseAparelho, GIB, MIB};
        let fraco = orcamento_mobile(Some(4 * GIB), Some(512 * MIB), false);
        let medio = orcamento_mobile(Some(6 * GIB), Some(768 * MIB), false);
        let forte = orcamento_mobile(Some(12 * GIB), Some(2 * GIB), false);
        assert_eq!(fraco.classe, ClasseAparelho::Fraco);
        assert_eq!(medio.classe, ClasseAparelho::Medio);
        assert_eq!(forte.classe, ClasseAparelho::Forte);
        [("fraco", fraco), ("medio", medio), ("forte", forte)]
    }

    #[test]
    fn a_phone_never_gets_the_desktop_1_5_gib_cap() {
        const MIB: usize = 1 << 20;
        for (name, profile) in profiles() {
            // The registered device decides, whatever the RAM total says.
            let budget = resolve_default_budget(None, Some(profile), None, true);
            assert_eq!(budget as u64, profile.total_bytes, "{name}");
            assert!(budget < 1536 * MIB, "{name}: {budget} bytes is the old desktop cap");
            assert!(budget as u64 <= profile.classe.teto_bytes(), "{name} above its class ceiling");
        }
        // Android with no device registered (the JNI read failed): the conservative
        // unknown-device envelope, still never 1.5 GiB.
        let unknown = resolve_default_budget(None, None, None, true);
        assert_eq!(unknown as u64, orcamento_mobile(None, None, false).total_bytes);
        assert!(unknown <= 256 * MIB, "{unknown} bytes");
        // Off Android nothing changes: unknown RAM is the desktop cap.
        assert_eq!(resolve_default_budget(None, None, None, false), 1536 * MIB);
    }

    #[test]
    fn the_manual_override_wins_over_the_device() {
        const MIB: usize = 1 << 20;
        for (name, profile) in profiles() {
            // LIGHTCRAFT_MEMORY_MB beats the envelope, up or down.
            assert_eq!(resolve_default_budget(Some(512), Some(profile), None, true), 512 * MIB, "{name}");
            assert_eq!(resolve_default_budget(Some(2048), Some(profile), None, true), 2048 * MIB, "{name}");
            // Below the 64 MB floor it is not an override at all.
            assert_eq!(
                resolve_default_budget(Some(32), Some(profile), None, true) as u64,
                profile.total_bytes,
                "{name}"
            );
        }
    }

    #[test]
    fn mobile_shares_sum_to_the_envelope_for_every_class() {
        for (name, profile) in profiles() {
            let budget = profile.total_bytes as usize;
            let shares = shares_for(budget, Some(profile));
            assert_eq!(shares.held_sum(), budget, "{name}: shares plus reserve are the envelope");
            assert_eq!(shares.cache as u64, profile.caches_engine, "{name} cache");
            assert_eq!(shares.work as u64, profile.decodes, "{name} work gate");
            assert_eq!(shares.gpu_pool as u64, profile.pool_gpu, "{name} gpu pool");
            assert_eq!(shares.stage as u64, profile.stage_caches, "{name} stage");
            assert_eq!(shares.thumb as u64, profile.texturas_grade, "{name} thumb");
            assert_eq!(shares.reserve as u64, profile.reserva_sistema, "{name} reserve");
            // Export is capped at the usable envelope, not twice the budget.
            assert_eq!(shares.export as u64, profile.utilizavel_bytes(), "{name} export");
            assert!(shares.export < budget, "{name} export leaves the reserve alone");
            // Stage/thumbnail quarters of the desktop would each be 25%; on a phone
            // each is its own smaller share.
            assert!(shares.stage * 4 < budget && shares.thumb * 4 < budget, "{name} stage/thumb");
        }
    }

    #[test]
    fn a_manual_total_on_a_phone_keeps_mobile_proportions() {
        const MIB: usize = 1 << 20;
        let (_, fraco) = profiles()[0];
        for budget in [128 * MIB, 512 * MIB, 1024 * MIB] {
            let shares = shares_for(budget, Some(fraco));
            assert_eq!(shares.held_sum(), budget, "shares sum to the manual total");
            assert!(shares.export < budget, "export still leaves the reserve");
            assert!(shares.cache < budget / 2, "not the desktop half");
        }
    }

    #[test]
    fn desktop_shares_are_the_historical_ones() {
        let budget = 1536usize << 20;
        let shares = shares_for(budget, None);
        assert_eq!(shares.cache, budget / 2);
        assert_eq!(shares.work, budget / 4);
        assert_eq!(shares.gpu_pool, budget / 8);
        assert_eq!(shares.stage, budget / 4);
        assert_eq!(shares.thumb, budget / 4);
        assert_eq!(shares.export, budget * 2);
    }

    #[test]
    fn look_ahead_on_a_phone_is_capped_at_the_decode_share() {
        for (name, profile) in profiles() {
            let budget = profile.total_bytes;
            assert_eq!(neighbour_share_for(budget, Some(profile)), profile.decodes, "{name}");
            assert!(neighbour_room(budget, None, 0) <= profile.decodes, "{name} room without a sample");
        }
        assert_eq!(neighbour_share_for(1536 << 20, None), 576 << 20, "desktop unchanged");
    }
    #[test]
    fn preview_edge_follows_the_device_class() {
        let expected = [1600usize, 2048, 2560];
        for ((name, profile), want) in profiles().into_iter().zip(expected) {
            assert_eq!(preview_max_px_for(Some(profile)), want, "{name}");
            assert_eq!(profile.preview_max_px as usize, want, "{name} profile");
        }
        assert_eq!(preview_max_px_for(None), 2560, "desktop unchanged");
        // Unknown device (JNI failed) is weak: never the desktop edge.
        assert_eq!(preview_max_px_for(Some(orcamento_mobile(None, None, false))), 1600);
    }

    #[test]
    fn thread_caps_follow_the_device_class() {
        let expected = [(1usize, 1usize), (2, 2), (4, 3)];
        for ((name, profile), want) in profiles().into_iter().zip(expected) {
            assert_eq!(thread_caps_for(Some(profile)), Some(want), "{name}");
        }
        assert_eq!(thread_caps_for(None), None, "desktop uncapped");
        assert_eq!(thread_caps_for(Some(orcamento_mobile(None, None, false))), Some((1, 1)), "unknown is weak");
        // Capping never raises a pool, never drops it to zero, desktop passes through.
        assert_eq!(capped_threads(8, Some(1)), 1);
        assert_eq!(capped_threads(2, Some(4)), 2);
        assert_eq!(capped_threads(0, Some(4)), 1);
        assert_eq!(capped_threads(8, None), 8);
    }

    #[test]
    fn disk_cache_cap_follows_free_space_and_class_never_the_desktop_floor() {
        const MIB: u64 = 1 << 20;
        const GIB: u64 = 1 << 30;
        let [(.., fraco), (.., medio), (.., forte)] = profiles();
        // Plenty free: the class ceiling, and weak/medium stay under the old 2 GiB floor.
        assert_eq!(disk_cache_cap_for(Some(512 * GIB), Some(fraco)), Some(512 * MIB));
        assert_eq!(disk_cache_cap_for(Some(512 * GIB), Some(medio)), Some(GIB));
        assert_eq!(disk_cache_cap_for(Some(512 * GIB), Some(forte)), Some(2 * GIB));
        // Nearly full drive: a small share of what is free, never more than free.
        for profile in [fraco, medio, forte] {
            let cap = disk_cache_cap_for(Some(GIB), Some(profile)).unwrap();
            assert!(cap <= GIB / 10, "cap {cap} on 1 GiB free");
            assert_eq!(disk_cache_cap_for(Some(0), Some(profile)), Some(0));
        }
        // Free space not read yet: conservative, not the desktop floor.
        assert_eq!(disk_cache_cap_for(None, Some(forte)), Some(128 * MIB));
        assert_eq!(disk_cache_cap_for(Some(512 * GIB), None), None, "desktop uncapped");
    }
}

