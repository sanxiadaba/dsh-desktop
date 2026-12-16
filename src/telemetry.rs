//! 窗口遥测：`windows` / `watch` / `state` 三个只读命令。
//!
//! 它们回答的是排障/逆向时最先要弄清的问题：现在有哪些顶层窗口（含隐藏的）、
//! 每个窗口归哪个进程和线程、窗口是不是已经挂起、窗口集合在什么时候怎么变、
//! 哪个窗口是 DWM 留下的幽灵窗口。
//!
//! 全部只读：不激活窗口、不改 Z 序、不移动光标、不向前台窗口发任何输入。

use crate::cli::Args;
use crate::error::{DeskError, Result};
use crate::win;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{WS_EX_TOOLWINDOW, WS_EX_TOPMOST};

/// WM_NULL 往返的默认超时。短到不拖慢 `state`，长到能区分"忙"和"死"。
const RESPOND_TIMEOUT_MS: u32 = 200;
/// watch 的时长上限：再久就该用外部循环反复调用了，不该一个进程挂着。
const MAX_WATCH_SECONDS: f64 = 3600.0;

#[derive(Debug, Clone, Serialize)]
pub struct RowRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// 一行窗口遥测。字段名是硬契约：`re` 技能直接按这些键取值。
#[derive(Debug, Clone, Serialize)]
pub struct WindowRow {
    /// 稳定 id（`w-<hwnd 十六进制>`），可以回传给 `--window`。
    pub id: String,
    pub hwnd: u64,
    pub title: String,
    pub class: String,
    pub visible: bool,
    pub minimized: bool,
    /// `IsHungAppWindow`：窗口线程已 5 秒没处理消息。
    pub hung: bool,
    pub pid: u32,
    pub tid: u32,
    pub exe: String,
    /// owner 窗口；没有 owner 时为 0。
    pub owner_hwnd: u64,
    /// `GWL_EXSTYLE` 原始值（用十六进制理解位更方便，但 JSON 里是整数）。
    pub exstyle: u32,
    pub rect: RowRect,
    pub topmost: bool,
    /// 幽灵窗口：class 为 `Ghost`，或进程是 `dwm.exe`。
    pub ghost: bool,
    pub focused: bool,
    pub dpi: u32,
    pub elevated: bool,
    pub integrity: String,
}

#[derive(Debug, Clone, Default)]
struct ProcFacts {
    exe: String,
    elevated: bool,
    integrity: String,
}

/// 扫描器：跨采样缓存进程信息（exe/完整性不会在几秒内变），
/// 所以 `watch` 每 200ms 轮询时不用反复 OpenProcess。
pub struct Scanner {
    include_hidden: bool,
    procs: HashMap<u32, ProcFacts>,
}

impl Scanner {
    pub fn new(include_hidden: bool) -> Self {
        Self {
            include_hidden,
            procs: HashMap::new(),
        }
    }

    fn facts(&mut self, pid: u32) -> ProcFacts {
        if let Some(facts) = self.procs.get(&pid) {
            return facts.clone();
        }
        let facts = ProcFacts {
            exe: win::exe_name(pid),
            elevated: win::is_elevated(pid),
            integrity: win::integrity_label(pid),
        };
        self.procs.insert(pid, facts.clone());
        facts
    }

    fn describe_row(&mut self, hwnd: HWND, foreground: HWND) -> Option<WindowRow> {
        if !win::is_alive(hwnd) {
            return None;
        }
        let (pid, tid) = win::window_pid_tid(hwnd);
        let title = win::window_title(hwnd);
        let class = win::window_class(hwnd);
        let exstyle = win::window_ex_style(hwnd);
        let facts = self.facts(pid);
        let rect = win::window_rect(hwnd);
        Some(WindowRow {
            id: win::window_id(hwnd),
            hwnd: win::hwnd_value(hwnd),
            title,
            class: class.clone(),
            visible: win::is_visible(hwnd),
            minimized: win::is_minimized(hwnd),
            hung: win::is_hung(hwnd),
            pid,
            tid,
            exe: facts.exe.clone(),
            owner_hwnd: win::owner_window(hwnd),
            exstyle,
            rect: RowRect {
                x: rect.x,
                y: rect.y,
                w: rect.width,
                h: rect.height,
            },
            topmost: exstyle & WS_EX_TOPMOST.0 != 0,
            ghost: is_ghost(&class, &facts.exe),
            focused: foreground == hwnd,
            dpi: win::window_dpi(hwnd),
            elevated: facts.elevated,
            integrity: facts.integrity.clone(),
        })
    }

    /// 单个窗口的完整行（`state --window` 用；不要求它是可见的顶层窗口）。
    pub fn row(&mut self, hwnd: HWND) -> Option<WindowRow> {
        let foreground = win::foreground_hwnd();
        self.describe_row(hwnd, foreground)
    }

    /// 扫一遍窗口。
    ///
    /// `include_hidden=false` 时保持旧 `windows` 的语义：只留可见、非工具窗口、
    /// 标题非空、且不是本进程自己的窗口；`--all` 时连隐藏/被 DWM 隐藏的窗口
    /// 一起返回，只按 `--pid` / `--title` 过滤。
    pub fn scan(&mut self, pid: Option<u32>, title: Option<&str>) -> Vec<WindowRow> {
        let foreground = win::foreground_hwnd();
        let own_pid = std::process::id();
        let needle = title.map(|t| t.to_lowercase());
        let mut out = Vec::new();
        for hwnd in win::enum_hwnds() {
            // 先按可见性挡掉大部分隐藏窗口，避免给它们逐个 OpenProcess。
            if !self.include_hidden && !win::is_visible(hwnd) {
                continue;
            }
            let Some(row) = self.describe_row(hwnd, foreground) else {
                continue;
            };
            if !self.include_hidden && !legacy_default_row(&row, own_pid) {
                continue;
            }
            if let Some(want) = pid
                && row.pid != want
            {
                continue;
            }
            if let Some(needle) = &needle
                && !row.title.to_lowercase().contains(needle)
            {
                continue;
            }
            out.push(row);
        }
        out.sort_by(|a, b| {
            a.pid
                .cmp(&b.pid)
                .then(a.title.cmp(&b.title))
                .then(a.hwnd.cmp(&b.hwnd))
        });
        out
    }
}

/// 旧 `windows` 默认视图的过滤条件：可见、非工具窗口、标题非空、不是本进程，
/// 且没有被 DWM 隐藏。`windows` 与 `watch` 共用这一份，避免两个命令的集合漂移。
fn legacy_default_row(row: &WindowRow, own_pid: u32) -> bool {
    row.visible
        && row.exstyle & WS_EX_TOOLWINDOW.0 == 0
        && !row.title.is_empty()
        && row.pid != own_pid
        && !win::is_cloaked(win::hwnd_from_u64(row.hwnd))
}

/// 幽灵窗口判定：类名 `Ghost`，或归属 `dwm.exe`（DWM 替已退出程序留下的壳）。
pub fn is_ghost(class: &str, exe: &str) -> bool {
    class.eq_ignore_ascii_case("Ghost") || exe.eq_ignore_ascii_case("dwm.exe")
}

fn parse_pid(args: &Args) -> Result<Option<u32>> {
    match args.int("--pid")? {
        None => Ok(None),
        Some(v) if (1..=u32::MAX as i64).contains(&v) => Ok(Some(v as u32)),
        Some(v) => Err(
            DeskError::new("BAD_ARGS", format!("--pid 必须是正整数，收到：{v}"))
                .with_suggestion("例：desk windows --all --pid 1234"),
        ),
    }
}

/// `desk windows [--all] [--pid N] [--title SUBSTR]`
pub fn windows_cmd(args: &Args) -> Result<Value> {
    let pid = parse_pid(args)?;
    let title = args.opt("--title");
    let mut scanner = Scanner::new(args.has("--all"));
    let rows = scanner.scan(pid, title.as_deref());
    Ok(json!({ "count": rows.len(), "windows": rows }))
}

/// 事件用的轻量行：只保留会触发事件的字段。
#[derive(Debug, Clone)]
struct LightRow {
    title: String,
    class: String,
    pid: u32,
    visible: bool,
    hung: bool,
}

impl LightRow {
    fn from_row(row: &WindowRow) -> Self {
        Self {
            title: row.title.clone(),
            class: row.class.clone(),
            pid: row.pid,
            visible: row.visible,
            hung: row.hung,
        }
    }
}

fn event(t_ms: u64, kind: &str, hwnd: u64, title: &str, class: &str, pid: u32) -> Value {
    json!({
        "t_ms": t_ms,
        "kind": kind,
        "hwnd": hwnd,
        "title": title,
        "class": class,
        "pid": pid,
    })
}

/// 比较两次采样，把变化追加成事件（同一采样内的顺序：增/改变，再删）。
fn diff(
    previous: &HashMap<u64, LightRow>,
    current: &[WindowRow],
    t_ms: u64,
    events: &mut Vec<Value>,
) {
    for row in current {
        match previous.get(&row.hwnd) {
            None => events.push(event(
                t_ms, "add", row.hwnd, &row.title, &row.class, row.pid,
            )),
            Some(old) => {
                if old.title != row.title {
                    events.push(event(
                        t_ms, "title", row.hwnd, &row.title, &row.class, row.pid,
                    ));
                }
                if old.visible != row.visible {
                    let kind = if row.visible { "shown" } else { "hidden" };
                    events.push(event(t_ms, kind, row.hwnd, &row.title, &row.class, row.pid));
                }
                if old.hung != row.hung {
                    let kind = if row.hung { "hung" } else { "respond" };
                    events.push(event(t_ms, kind, row.hwnd, &row.title, &row.class, row.pid));
                }
            }
        }
    }
    let present: HashSet<u64> = current.iter().map(|r| r.hwnd).collect();
    let mut removed: Vec<u64> = previous
        .keys()
        .copied()
        .filter(|hwnd| !present.contains(hwnd))
        .collect();
    removed.sort_unstable();
    for hwnd in removed {
        if let Some(old) = previous.get(&hwnd) {
            events.push(event(t_ms, "remove", hwnd, &old.title, &old.class, old.pid));
        }
    }
}

/// `desk watch --seconds N [--interval-ms 200] [--pid N] [--title SUBSTR] [--all]`
///
/// 默认集合与 `windows` 默认视图一致；已经在集合里的窗口变成隐藏时报 `hidden`
/// （而不是 `remove`），再出现时报 `shown`。`--all` 则连新出现的隐藏窗口也收进来。
pub fn watch_cmd(args: &Args) -> Result<Value> {
    let Some(seconds) = args.number("--seconds")? else {
        return Err(DeskError::new("BAD_ARGS", "watch 必须给 --seconds N")
            .with_suggestion("例：desk watch --seconds 5 --interval-ms 200 --all"));
    };
    if seconds <= 0.0 || seconds > MAX_WATCH_SECONDS {
        return Err(DeskError::new(
            "BAD_ARGS",
            format!("--seconds 必须在 (0, {MAX_WATCH_SECONDS}] 之间，收到：{seconds}"),
        ));
    }
    let interval_ms = args.int("--interval-ms")?.unwrap_or(200).clamp(20, 60_000) as u64;
    let pid = parse_pid(args)?;
    let title = args.opt("--title");
    let include_hidden = args.has("--all");

    // 内部始终扫全量：否则"可见 → 隐藏"会被误报成 remove，看不到 hidden/shown。
    let mut scanner = Scanner::new(true);
    let started = Instant::now();
    let deadline = started + Duration::from_secs_f64(seconds);
    let mut previous: HashMap<u64, LightRow> = HashMap::new();
    let mut events: Vec<Value> = Vec::new();
    let mut samples: u64 = 0;
    let mut final_rows: Vec<WindowRow> = Vec::new();

    loop {
        let t_ms = started.elapsed().as_millis() as u64;
        let rows = scanner.scan(pid, title.as_deref());
        // 已知窗口即使变隐藏也继续跟踪，才能报出 shown；新出现的隐藏窗口
        // 只有 --all 才进集合。final 只给当前观测集合，不含"跟踪着的隐藏窗口"。
        let own_pid = std::process::id();
        let tracked: Vec<WindowRow> = rows
            .into_iter()
            .filter(|row| {
                include_hidden
                    || previous.contains_key(&row.hwnd)
                    || legacy_default_row(row, own_pid)
            })
            .collect();
        if samples > 0 {
            diff(&previous, &tracked, t_ms, &mut events);
        }
        previous = tracked
            .iter()
            .map(|row| (row.hwnd, LightRow::from_row(row)))
            .collect();
        final_rows.clear();
        final_rows.extend(
            tracked
                .iter()
                .filter(|row| include_hidden || legacy_default_row(row, own_pid))
                .cloned(),
        );
        samples += 1;

        let now = Instant::now();
        if now >= deadline {
            break;
        }
        let left = deadline.duration_since(now);
        std::thread::sleep(left.min(Duration::from_millis(interval_ms)));
    }

    Ok(json!({
        "seconds": seconds,
        "interval_ms": interval_ms,
        "samples": samples,
        "events": events,
        "final": final_rows,
    }))
}

/// `desk state [--pid N | --window <id>]`
///
/// 不给目标时汇总所有"拥有顶层窗口"的进程；给 `--pid` / `--window` 时只留一个进程，
/// 且 `--window` 会额外返回该窗口的 `data.window`。
pub fn state_cmd(args: &Args) -> Result<Value> {
    let pid_arg = parse_pid(args)?;
    let window_id = args.opt("--window");
    if pid_arg.is_some() && window_id.is_some() {
        return Err(DeskError::new("BAD_ARGS", "--pid 与 --window 只能给一个"));
    }
    let target = match &window_id {
        Some(id) => Some(win::parse_window_id(id)?),
        None => None,
    };
    let target_pid = match target {
        Some(hwnd) => Some(win::window_pid_tid(hwnd).0),
        None => pid_arg,
    };

    let mut scanner = Scanner::new(true);
    let rows = scanner.scan(None, None);
    let threads = win::thread_counts();

    let mut groups: BTreeMap<u32, Vec<WindowRow>> = BTreeMap::new();
    for row in rows {
        if let Some(want) = target_pid
            && row.pid != want
        {
            continue;
        }
        groups.entry(row.pid).or_default().push(row);
    }
    // 显式 --pid 但对方没有顶层窗口：线程还在就给一条空记录，进程没了就报错。
    if let Some(want) = target_pid
        && !groups.contains_key(&want)
    {
        if threads.get(&want).copied().unwrap_or(0) == 0 {
            return Err(
                DeskError::new("PROCESS_NOT_FOUND", format!("进程不存在或已退出：{want}"))
                    .with_suggestion("先 `desk windows --all` 确认 pid"),
            );
        }
        groups.insert(want, Vec::new());
    }

    let processes: Vec<Value> = groups
        .iter()
        .map(|(pid, wins)| process_entry(*pid, wins, &threads))
        .collect();

    let window = match target {
        Some(hwnd) => scanner.row(hwnd).map(|row| {
            json!({
                "id": row.id,
                "hwnd": row.hwnd,
                "pid": row.pid,
                "tid": row.tid,
                "exe": row.exe,
                "title": row.title,
                "class": row.class,
                "visible": row.visible,
                "minimized": row.minimized,
                "hung": row.hung,
                "ghost": row.ghost,
                "owner": row.owner_hwnd,
                "foreground": row.focused,
            })
        }),
        None => None,
    };

    Ok(json!({
        "count": processes.len(),
        "processes": processes,
        "window": window,
    }))
}

fn process_entry(pid: u32, windows: &[WindowRow], threads: &HashMap<u32, u32>) -> Value {
    let visible = windows.iter().filter(|w| w.visible).count();
    let hung = windows.iter().filter(|w| w.hung).count();
    // 用一个有代表性的窗口做 WM_NULL 往返：优先前台、其次任一可见、最后任一个。
    let representative = windows
        .iter()
        .find(|w| w.focused && w.visible)
        .or_else(|| windows.iter().find(|w| w.visible))
        .or_else(|| windows.first());
    let responding = representative
        .is_some_and(|w| win::window_responds(win::hwnd_from_u64(w.hwnd), RESPOND_TIMEOUT_MS));
    let exe = windows
        .first()
        .map(|w| w.exe.clone())
        .unwrap_or_else(|| win::exe_name(pid));
    let list: Vec<Value> = windows
        .iter()
        .map(|w| {
            json!({
                "id": w.id,
                "hwnd": w.hwnd,
                "title": w.title,
                "class": w.class,
                "visible": w.visible,
                "minimized": w.minimized,
                "hung": w.hung,
                "ghost": w.ghost,
                "owner": w.owner_hwnd,
                "foreground": w.focused,
            })
        })
        .collect();
    json!({
        "pid": pid,
        "start_time": win::process_start_time(pid),
        "exe": exe,
        "responding": responding,
        "responding_hwnd": representative.map(|w| w.hwnd).unwrap_or(0),
        "threads": threads.get(&pid).copied().unwrap_or(0),
        "windows_total": windows.len(),
        "visible": visible,
        "hidden": windows.len() - visible,
        "hung": hung,
        "windows": list,
    })
}
