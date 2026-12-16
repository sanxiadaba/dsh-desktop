# 实施日志

> 按 `WINDOWS_CONTROL_SKILL_PLAN.md` 执行 P0–P6；每阶段记录决策、改动、门槛证据。

## P0 身份与架构决策（不写功能代码）

- **正式名/唯一安装名**：`desktop`。`winctl` 仅为项目内部代号，不建第二个安装入口、不作为技能名。
- **frontmatter 名**：`SKILL.md` 的 `name: desktop` 与目录名 `~/.dsh/skills/desktop` 一致；`~/.dsh/skills` 下只有一个 Windows 控制 skill。
- **observe.rs 事实核定**：`src/main.rs` 第 1–14 行无 `mod observe;`，`observe.rs` 是死代码，未编进二进制；`uia.rs::snapshot` 签名为 `Result<Vec<Node>>`，而 `observe.rs:224` 解构 `(nodes, _)`，类型不匹配属实，但因文件未被声明，**不影响编译/二进制**。撤销「源码/二进制不一致」定性。
- **架构决策（写死）**：**wire-in `observe.rs`**（不删除）。理由：changes-only diff 是计划 §5 必做项，模块已有 317 行完整实现，只需修签名并接入。验证架构 = `snap` 落盘快照 → ref → 语义动作 → 回读验证；`observe-diff` 作为动作前后的进程内增强证据，不另起并行存储体系。
- **不变量（P1 起固化，默认/语义/后台模式强制）**：不抢前台、不动光标；非管理员除 `status/help/elevate` 外返回 `NEED_ADMIN`；物理输入仅显式 `--mode physical` 开启的 escape hatch（本期保持 disabled，测试锁定）；不做 turn 仲裁/workflow id（SKILL 是被动 CLI，无法也不应碰 harness 层）。
- **门槛证据**：本阶段未改任何功能代码。`cargo test` 27/27 通过；`cargo build --release` 通过；部署版 `desk.exe selftest` 10/10 通过（2026-12-16 实测）。

## P1 执行决策 + 不变量加固

- **wire-in observe.rs**：`main.rs` 加 `mod observe;`；修正 `observe.rs` 中 `uia.snapshot` 调用签名（`Ok(nodes)`）；补齐 wire-in 暴露的 6 个隐藏编译错误：`store.rs` 增 `SnapshotFile.limit/depth`（serde default 300/16）与 `latest_for_window()`，`act.rs` 写快照时填入 limit/depth，`observe.rs` 用 `enum_all_windows()`（基于 `win::enum_hwnds()` + `describe(..., true)`）替代旧 `enum_windows(true)`，用 `describe().pid` 替代 `win::pid_of`。
- **不变量可验证化**：`selftest` 从 10 项增至 12 项，新增 `invariant_foreground`（前台 HWND 前后一致）与 `invariant_cursor`（物理光标坐标前后一致）；`tests.rs` 新增源码级测试 `no_physical_input_symbols_in_action_layer`，确认 action 层无 `SendInput/SetCursorPos/mouse_event/keybd_event`（注释除外）。
- **命令表唯一真相**：未新增/删除命令；`commands.rs` 仍为唯一清单，`focus` 保持 DISABLED、`--mode physical` 保持 BAD_ARGS（既有测试 `removed_features_stay_removed` 锁定）。
- **门槛证据**：`cargo test --release` 28/28 通过；`cargo build --release` 通过；`target/release/desk.exe selftest` 12/12 通过（前台 `0x20136->0x20136`、光标 `(2520,905)->(2520,905)`）。编译警告 9 条均为 observe 模块尚未接入 dispatch，将在 P2 消除。

## P2 changes-only diff 落地

- **接入方式**：`cli.rs` 加 `--observe` 布尔开关；`run()` 在 dispatch 前 `observe::capture(&args)`、成功后把 `observe::after()` 结果嵌到 `data.observation`（嵌套避免与命令自身 `window/ms` 撞车）。
- **纯 diff 函数**：`observe.rs` 抽出 `pub fn diff_nodes(before, after) -> Value`，`after()` 复用；支持 appeared/disappeared/value_changed/state_changed/moved/count_before/count_after。
- **单测**：`observe_flag_is_accepted`、`observe_diff_nodes_detects_changes`、`observe_diff_nodes_is_stable_when_nothing_changes`；E2E 实测 `desk info <ref> --observe` 返回 `data.observation`（changed=false，前后各 10 节点）。
- **门槛证据**：`cargo test --release` 31/31；`selftest` 12/12；编译无警告。commit `1c7fba1`。

## P3 补缺口：动作/窗口/截图

- **后台注入超时**：`input.rs` 既有 `TIMEOUT_MS = 2000`（SendMessageTimeout + SMTO_ABORTIFHUNG|SMTO_BLOCK）即建议默认值，未改。
- **坐标映射与树回退**：既有 `screen_to_client` / 语义优先→后台注入回退，满足计划。
- **截图按需缩放**：新增 `shot::scale_max_edge`（最近邻保宽高比）；`shot` 加 `--max-edge N`，默认 0=1:1，缩放返回 `scale`+原始/目标宽高可映射回原图。不引入 WebP（可选，遵循不花哨）。
- **单测**：`shot_scale_max_edge_keeps_aspect_and_maps_back`；E2E `desk shot --screen --max-edge 640` → 640×360（source 2560×1440，scale=0.25）。
- **门槛证据**：`cargo test --release` 32/32；`selftest` 12/12。commit `f992d79`。

## P5 高级护栏（仅此阶段；默认关/显式开）

- **已落实**：`state` 进程条目增 `start_time`（FILETIME 原值，`win::process_start_time` 基于 `GetProcessTimes`），用于区分 PID 回收后的同名进程；测试 `state_reports_process_and_window_health` 增字段断言。
- **按"不花哨/不做"取舍（未实现，理由记录）**：本工具无 shell 命令 → 无 shell 白名单对象；无删除/金融类破坏命令 → 无高风险确认对象；物理输入保持 disabled → 不引入依赖物理模式的 5px failsafe/急停；OCR（WinRT）/SoM/WebP/图像修剪/turn 仲裁/0-999 归一化/lease/精简 profile 均为可选或与物理像素模型冲突，按计划 §8"不做"清单不引入（零新依赖、保持单文件）。
- **不变量不受影响**：P1/P2 的"不抢前台/不动光标/管理员门禁"仍是默认强制项；P5 增项只是只读遥测字段。
- **门槛证据**：`cargo test --release` 32/32；`selftest` 12/12（随 P4 已验）；实测 `state --pid` 返回 `start_time`。

## P6 端到端验收（按计划 §7 八条）

1. **名实一致**：`~/.dsh/skills/desktop` junction → `D:\repo\z_code\Git\dsh-desktop`；frontmatter `name: desktop`；无 `winctl` 安装入口；20 个 skill 全为 junction 无副本；无第二个 dsh-desktop 技能。PASS
2. **可编译与一致性**：`cargo test --release` 32/32；`cargo build --release` 通过；observe.rs 已 wire-in 且签名修正；部署 `desk.exe` 与 `target/release/desk.exe` 哈希一致（build.cmd 已重部署）。PASS
3. **不变量**：`selftest` 12/12 含 `invariant_foreground`（0x20136→0x20136）与 `invariant_cursor`（(2520,905)→(2520,905)）；`--mode physical` → BAD_ARGS；`focus` → DISABLED；`status` 显示 high 完整性、needs_admin=false。PASS
4. **真实 GUI 端到端**：启动 notepad（`launch` 后前台未变）→ `windows --title` 找到 `w-280ab0` → `snap --actionable`（22 元素，edit=@e1）→ `set <ref> DSH-E2E-OK`（mode=semantic:set, value_matches=true, observation.changed=true）→ `info <ref>` 回读 value=DSH-E2E-OK → `shot --max-edge 640`（640×281, scale=0.40）→ `clipboard set/get` 往返 DSH-CLIP-OK → `close`，全程前台 id 不变。PASS
5. **观察准确性**：`observe_diff_nodes_detects_changes` / `_is_stable` 单测覆盖 appeared/disappeared/value_changed/state_changed；E2E `set --observe` 回报 changed=true；ref 失效实测（杀掉目标进程后 click 旧 ref）返回 `WINDOW_GONE` 显式错误而非误操作。PASS
6. **动作可靠性**：`set` 回读 value_matches=true（dispatched≠verified）；语义优先→`bg:*` 回退（强制 `click --mode bg` 返回 mode=bg）；`ensure_inside` 越界报 POINT_OUTSIDE。PASS
7. **物理模式默认关闭**：`parse_mode("physical")` 单测锁定 BAD_ARGS；`removed_features_stay_removed` 通过；无物理输入符号（源码级测试）。PASS
8. **护栏与文档**：`every_command_is_in_the_help_text`、`every_command_is_documented_in_the_skill` 通过；P5 高级护栏无实现项故无默认开；`selftest` 12/12。PASS

**结论**：计划 §7 八条验收标准全部满足，P0–P6 完成。`desk.exe` 已重新部署到技能目录；本轮所有改动均已提交。
