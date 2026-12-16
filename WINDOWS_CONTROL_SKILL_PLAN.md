# DSH 桌面控制 SKILL「desktop」最终计划（终稿 v1.0）

> 本文件是经三轮子代理审查（起草 → 对抗审 → 校验定稿）后的最终计划。
> 工作代号 `winctl` 仅为项目内部代号，正式名与唯一安装名为 `desktop`。
> 本轮只交付本计划文档，不实现任何源码/二进制/SKILL 改动（见 §9）。

## 1. 目标与范围
- 交付对象：专为 DSH 打造的 Windows 桌面控制 SKILL，正式名 `desktop`（`winctl` 仅作项目内部代号，不作为第二个安装名/技能名）。
- 目标：功能强大的 Windows 控制能力，覆盖全套 GUI 自动化——窗口枚举、UIA 树读取、鼠标/键盘、截图、剪贴板、后台无感注入。
- 定位：强大的「Windows 控制 SKILL」，明确不做 "computer use" 品牌。
- 基座：不为兼容既有 desktop 而妥协，以效果为唯一标准，可新建或替换。
- 不做：不改 harness、不做元技能、不是只优化个人配置。
- 本轮只交付经审查的计划文档，不实现（见 §9）。

## 2. 设计原则
- 核心：简洁、强大、好用、实用——瑞士军刀，不花哨。
- 语义优先，坐标/后台注入回退；ref 驱动，changes-only。
- 默认不抢前台、不动光标；管理员门禁显式且可预期。
- 取各家精华但分优先级（必做/可选/暂缓/不做），不堆砌。
- 验收给门槛与结果，信任执行 AI，不规定每一步微操作。

## 3. 基线与架构
- 基座：Rust 单二进制 `desk.exe`（自包含），windows crate 走 UIA COM + Win32 消息；浏览器场景与 `edge-browser` skill 的 CDP 协同，不自建 Playwright 主栈。不用 AHK/PyAutoGUI/pywinauto/.NET UIAutomation。
- **已具备 / 尚缺对照**：
  - 已具备：命令表约 40 条（诊断/观察/动作/窗口/其它）；管理员门禁 `needs_admin`；前台还原 `restore_any_foreground`/`with_foreground_guard`；UIA 树遍历（BuildUpdatedCache/FindFirst/FindAll）；语义动作（Invoke/Select/Toggle/SetValue/ExpandCollapse/ScrollItem）；后台注入（SendMessage/PostMessage）；ref 快照+重解析+身份校验；回读验证；错误码枚举；watch/state/snap/find/clipboard/shot；selftest；PerMonitorV2。
  - 尚缺/需加固：observe.rs changes-only diff 未 wire-in（死代码、签名不匹配）；物理 SendInput escape hatch 未实现；截图缩放/WebP 策略未定；OCR（可选）；高阶护栏（高风险确认/shell 白名单/PID+startTime）。
- 架构澄清：验证架构 = snap 落盘快照 → ref → 语义动作 → 回读验证；diff/观察归 observe.rs（wire-in 后），不另起并行体系。签名处理：wire-in 时二选一——把 `uia.rs::snapshot` 改为返回 `(Vec<Node>, meta)`，或把 observe.rs 改为接收 `Vec<Node>`，P1 定死。

## 4. 能力规格
- **观察**：windows/state/snap/find/info/watch/shot；UIA control/raw view 树；changes-only diff；截图默认 1:1 物理像素、按需缩放；WebP 可选（收益：同质量体积更小、利于图像输入；增加编码成本，默认关）。
- **动作**：语义优先（Invoke/Selection/Toggle/Value/ExpandCollapse/ScrollItem），失败回退坐标（后台 SendMessage/PostMessage 到 HWND）；屏幕坐标点击/拖动/滚轮/按键/输入；剪贴板；窗口管理（minimize/maximize/restore/close/move/resize）。
- **平台**：Windows；PerMonitorV2；物理像素坐标；管理员完整性级别 high；UIPI 前置检查；多显示器/高 DPI。
- **错误与验证**：错误码枚举（BAD_REF/NEED_ADMIN/UIA_FAILED/…）；dispatched≠verified 回读；ref 身份校验防界面漂移；SendMessageTimeout 建议默认 2000ms；统一 JSON 信封（ok/command/elapsed_ms/data | error.code/message/retry）。
- **安全/不变量**：默认/语义/后台模式下不抢前台、不动光标；非管理员除 status/help/elevate 外返回 NEED_ADMIN；物理模式仅显式 `--mode physical` 开启、为 escape hatch；不堆砌「仅物理模式生效」的 CUA 护栏；高风险确认与 shell 白名单属 P5 高级护栏。

## 5. 取之精华对照表（来源可追溯，分优先级）
| 来源 | 事项 | 优先级 | 是否已具备 | 取舍说明 |
|---|---|---|---|---|
| Anthropic | 语义优先 + ref 引用 | 必做 | 已具备 | 核心动作模型 |
| Anthropic / sbroenne | changes-only 快照 / diff | 必做 | 部分（observe.rs 死代码） | wire-in，P1 修签名 |
| Anthropic / OpenAI | 截图坐标映射 + 树优先坐标回退 | 必做 | 已具备 | screen_to_client + 语义回退 |
| Anthropic | 图像修剪 | 可选 | 未具备 | 图像输入前裁剪，P5 |
| Anthropic / sbroenne | batch / ui_batch | 暂缓 | 未具备 | 批量读，P3 评估 |
| Anthropic / OpenAI | 安全确认 / 高风险确认 | 必做 | 部分（guard） | 默认护栏 P1，高风险确认 P5 |
| OpenAI | watch mode | 必做 | 已具备 | 保留 |
| Google | 0–999 坐标归一化 | 不做 | 未具备 | 与物理像素模型冲突，删除 |
| Microsoft | 双通道元素定位（UIA pattern 后台/headless + 注入前台） | 必做 | 已具备 | 语义/坐标双路 |
| Microsoft | slug / re-resolve / hit-test | 必做 | 已具备 | 路径重解析 + 身份校验 |
| Microsoft | PID + startTime 窗口标识 | 可选 | 未具备 | 稳定性增强，P5 |
| Microsoft | shell 白名单 | 可选 | 未具备 | P5 |
| Microsoft | 错误码枚举 | 必做 | 已具备 | DeskError |
| Microsoft | wgc 截图 | 暂缓 | 未具备 | 应对 DirectX 黑屏，评估 |
| 国内（QwenWork） | 后台不抢焦点 | 必做 | 已具备 | 不变量 |
| 国内 | Status & Plan 显式思考 | 不做 | 未具备 | harness 级，非本 SKILL |
| 国内 | Dense Captioning | 暂缓 | 未具备 | 图像描述增强，非核心 |
| sbroenne | dispatched ≠ verified 回读 | 必做 | 已具备 | 核心验证 |
| sbroenne | 结构化读取（JSON 信封） | 必做 | 已具备 | 保留 |
| open-computeruse | WebP | 可选 | 未具备 | 收益如上；默认关、按需开 |
| open-computeruse | SoM（Set-of-Mark） | 可选 | 未具备 | 仅限截图标注辅助定位，不作主定位 |
| open-computeruse | lease/15min、急停、精简 profile | 不做 | 未具备 | 生命周期/花哨堆砌，删除 |
| 第三方库 | UIA COM + Win32 SendMessage/PostMessage + PrintWindow/BitBlt + edge CDP | 必做 | 已具备（CDP 另有 skill） | 主栈；不用 AHK/PyAutoGUI/pywinauto/.NET UIAutomation/独立 Playwright |
| 第三方库 | UIA FindFirst/FindAll/BuildUpdatedCache；PerMonitorV2；SendMessageTimeout 建议默认 2000ms；PrintWindow 对 DirectX 常黑 | 必做/建议默认 | 部分 | 2000ms 为建议默认；DirectX 黑屏走备用截图路径 |

## 6. 实施阶段 P0–P6
每阶段统一门槛：**selftest 全绿 + 不回归**。
- **P0 身份与架构决策（不写功能代码）**：写死正式名 desktop（winctl 仅内部代号）、单一 skill、frontmatter name=目录名、不并存第二个 Windows 控制 skill；确认 observe.rs 未被声明(死代码)、cargo check 通过、签名不匹配不影响二进制，删除「源码/二进制不一致」定性；决策 wire-in 或删除 observe.rs（二选一写死）+ 验证架构澄清。门槛：决策落定、无代码改动、selftest 仍全绿。
- **P1 执行决策 + 不变量加固**：落实 P0（wire-in 后修 snapshot 签名使编译通过，或删除 observe.rs）；纳入不变量验收（默认/语义/后台不抢前台、不动光标、管理员门禁）；固化命令表为唯一来源、dispatch 对齐。门槛：cargo check/build --release 全绿、selftest 全绿、不变量用例通过。
- **P2 补缺口：观察与 diff**：changes-only diff 落地；watch/state 增强；错误码补全。门槛：selftest 全绿 + 观察用例通过 + 不回归。
- **P3 补缺口：动作/窗口/截图**：后台注入超时用建议默认 2000ms；坐标映射与树回退；截图 1:1 默认 + 按需缩放；WebP 可选；剪贴板；窗口管理完善。门槛：selftest 全绿 + 不回归。
- **P4 文档与集成**：SKILL.md 命令参考/示例/guard 说明；单一入口 desk.exe。门槛：文档与命令表一致、selftest 全绿。
- **P5 高级护栏（仅此阶段）**：高风险确认、shell 白名单、PID+startTime、错误码细化、图像修剪、SoM（限定用途）、OCR（可选：仅 WinRT OcrEngine + Foundation/Media_Ocr/Graphics_Imaging/Storage_Streams + 系统语言包 + 降级路径，禁 tesseract）。高级护栏默认关/显式开，不影响 P1 不变量。门槛：selftest 全绿 + 不回归。
- **P6 验收**：按 §7 八条验收，含真实 GUI 端到端。门槛：八条全过、selftest 全绿、无回归。

## 7. 验收标准（8 条）
1. 名实一致：frontmatter name=目录名=`desktop`，无第二个 Windows 控制 skill，`winctl` 仅内部代号无安装入口。
2. 可编译与一致性：cargo check/build --release 全绿；observe.rs 决策已落实（wire-in 后可编译或已删除）；无「源码/二进制不一致」残留。
3. 不变量：默认/语义/后台模式下不抢前台、不动光标；非管理员除 status/help/elevate 外返回 NEED_ADMIN。
4. **真实 GUI 端到端（必须）**：对至少一款真实程序（如 Notepad--/Explorer/工业控制面板）完成「枚举窗口 → snap → 读 UIA 树 → 语义点击 → 回读验证 → 截图 → 剪贴板」闭环，全程不抢前台。
5. 观察准确性：changes-only diff 正确报出新增/消失/变更；ref 重解析在界面漂移时返回明确错误而非误操作。
6. 动作可靠性：dispatched≠verified 回读生效；语义失败正确回退后台注入；坐标落客户区内（建议默认检查）。
7. 物理模式默认关闭：仅显式 `--mode physical` 开启 escape hatch；无「仅物理模式生效」的 CUA 护栏堆砌。
8. 护栏与文档：P1/P2 不变量用例全绿、P5 高级护栏默认关；SKILL.md 与命令表一致；selftest 全绿。
数值参数一律按**建议默认**（SendMessageTimeout 2000ms、截图 1:1、按程序调整 limit/depth），非硬编码铁律。

## 8. 风险边界与不做
- 不做：harness 改动、元技能、个人配置优化、"computer use" 品牌、turn 仲裁/workflow id、0-999 归一化、5px failsafe、急停、prompt-cache 修剪、tesseract/OCR 主栈、AHK/PyAutoGUI/pywinauto/.NET UIAutomation/独立 Playwright 主栈、Status&Plan/显式思考等 harness 级能力、Dense Captioning 核心化、lease/精简 profile。
- 风险：UIA 对自绘/游戏/DirectX 界面近乎不可见 → 回退截图/坐标或明确报错；PrintWindow 对 DirectX 常黑 → 备用截图路径；管理员门禁使非提权环境不可用 → 显式 NEED_ADMIN；物理模式会改前台/光标 → 仅 escape hatch。
- 边界：只支持 Windows；不强求兼容旧 desktop 行为；浏览器自动化走 edge-browser CDP 协同而非自建主栈。

## 9. 交付物清单
- **本轮（终稿轮）只交付本计划文档**，不交付源码、二进制、SKILL.md 修改或任何实现（决策 7）。
- 以下均为**目标态/后续实施产物**，本轮不产出：`desk.exe` 源码变更、编译产物、更新后的 SKILL.md/命令参考、selftest 用例、验收报告、junction 安装调整。
- 本计划文档即唯一交付物；经审查后由执行 AI 在后续轮次实施，信任执行 AI、不 micromanage。

---

## 附录：审查与核验记录（三轮子代理）

**第一轮 · 起草**：基于本机基线、竞品（Anthropic/OpenAI/Google/Microsoft/国内）、第三方库三路调研产出初稿（9 节，含 P0–P6）。

**第二轮 · 对抗审（红队）**：判定「需大改」，实读源码验证后列出 12 项必改：命名/安装骑墙、P0 死代码事实错误、基线低估、turn 仲裁越界、花哨项堆砌、OCR 实现路径缺失、物理输入身份冲突、交付边界、端到端验收缺失、护栏排期过晚、P0/P1 倒置、代号措辞不一。

**第三轮 · 校验定稿**：实读源码核验——`src/main.rs` 第 1–14 行无 `mod observe;`（observe.rs 为死代码）；`uia.rs::snapshot` 返回 `Result<Vec<Node>>` 与 `observe.rs:224` 解构元组确不匹配，但因未编译不影响二进制；`cargo check --release` 实测通过；`Cargo.toml` 无 WinRT/Media_Ocr feature；`SKILL.md` frontmatter `name: desktop`；`act.rs` 仅支持 semantic/bg、无 physical 模式；基线约 40 条命令、语义优先+回退、UIPI 检查、JSON 信封均属实。12 项必改全部落实（见上文正文），并吸收 OCR 仅 WinRT、真实 GUI 端到端、数值改建议默认等精简意见。

**最终取舍一句话**：不推倒重来、不堆砌花哨、不越界碰 harness——在已成熟的 `desktop`/`desk.exe` 上「补缺口 + 加固」，以效果为唯一标准，信任执行 AI。
