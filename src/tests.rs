//! 不需要桌面的单元测试：解析、映射、纯计算。

use crate::cli::Args;
use crate::input;
use crate::uia;

fn argv(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn args_parses_flags_and_values() {
    let a = Args::new(&argv(&["--window", "w-1a", "--depth=7", "--raw", "target"]));
    assert_eq!(a.opt("--window").as_deref(), Some("w-1a"));
    assert_eq!(a.opt("--depth").as_deref(), Some("7"));
    assert!(a.has("--raw"));
    assert_eq!(a.positionals(), vec!["target".to_string()]);
}

#[test]
fn args_positionals_skip_option_values() {
    let a = Args::new(&argv(&["--window", "w-1a", "@s1:e2"]));
    assert_eq!(a.positionals(), vec!["@s1:e2".to_string()]);
}

#[test]
fn key_combo_parses_modifiers_and_key() {
    let (mods, vk) = input::parse_combo("ctrl+shift+s").unwrap();
    assert_eq!(vk, 'S' as u16);
    assert_eq!(mods.len(), 2);
}

#[test]
fn key_combo_rejects_two_main_keys() {
    let err = input::parse_combo("ctrl+a+b").unwrap_err();
    assert_eq!(err.code, "BAD_ARGS");
}

#[test]
fn key_names_map_to_virtual_keys() {
    assert_eq!(input::parse_key("enter").unwrap(), 0x0D);
    assert_eq!(input::parse_key("f5").unwrap(), 0x74);
    assert!(input::parse_key("no-such-key").is_err());
}

#[test]
fn roles_map_to_stable_tokens() {
    assert_eq!(uia::role_name(50000), "button");
    assert_eq!(uia::role_name(50013), "radio");
    assert_eq!(uia::role_name(50019), "tabitem");
    assert_eq!(uia::role_name(12345), "unknown");
}

#[test]
fn admin_gate_comes_from_the_command_table() {
    for ok in ["help", "status", "elevate"] {
        assert!(!crate::commands::needs_admin(ok), "{ok} 应该允许非管理员");
    }
    for deny in ["click", "type", "snap", "windows", "shot", "run"] {
        assert!(crate::commands::needs_admin(deny), "{deny} 应该要求管理员");
    }
    // 表里没有的命令按"需要管理员"处理，并会被 dispatch 拒绝
    assert!(crate::commands::needs_admin("no-such-command"));
}

#[test]
fn every_command_is_in_the_help_text() {
    let help = crate::cli::HELP_MAIN;
    for spec in crate::commands::COMMANDS {
        if spec.name == "focus" {
            continue; // 已禁用，帮助里不再列
        }
        assert!(
            help.contains(spec.name),
            "命令 {} 没写进 help（会让人不知道它存在）",
            spec.name
        );
    }
}

#[test]
fn unknown_command_is_rejected_by_name() {
    let err = crate::run(&["frobnicate".to_string()]).unwrap_err();
    assert_eq!(err.code, "BAD_ARGS");
    assert!(err.message.contains("未知子命令"), "{}", err.message);
}

#[test]
fn admin_gate_passes_on_this_machine() {
    // 本机是管理员会话；如果这条失败，说明测试环境本身不是管理员，属于环境问题。
    match crate::win::integrity_rid(std::process::id()) {
        Some(rid) if rid < 0x3000 => {
            assert!(crate::ensure_admin().is_err(), "低完整性时应该拒绝");
        }
        _ => assert!(crate::ensure_admin().is_ok()),
    }
}

#[test]
fn integrity_levels_map_to_names() {
    assert_eq!(crate::win::integrity_name(0x0000), "untrusted");
    assert_eq!(crate::win::integrity_name(0x1000), "low");
    assert_eq!(crate::win::integrity_name(0x2000), "medium");
    assert_eq!(crate::win::integrity_name(0x2100), "medium");
    assert_eq!(crate::win::integrity_name(0x3000), "high");
    assert_eq!(crate::win::integrity_name(0x4000), "system");
    assert_eq!(crate::win::integrity_name(0x5000), "protected");
}

#[test]
fn our_own_integrity_is_readable() {
    let label = crate::win::integrity_label(std::process::id());
    assert!(
        label.starts_with("medium") || label.starts_with("high") || label.starts_with("system"),
        "got {label}"
    );
}

#[test]
fn snapshot_ids_are_unique_and_prefixed() {
    let a = crate::store::new_id();
    std::thread::sleep(std::time::Duration::from_millis(3));
    let b = crate::store::new_id();
    assert!(a.starts_with('s'));
    assert_ne!(a, b);
}

#[test]
fn rect_center_and_empty() {
    let r = crate::win::Rect {
        x: 100,
        y: 50,
        width: 40,
        height: 20,
    };
    assert_eq!(r.center(), (120, 60));
    assert!(!r.is_empty());
    assert!(
        crate::win::Rect {
            x: 0,
            y: 0,
            width: 0,
            height: 0
        }
        .is_empty()
    );
}

#[test]
fn window_id_roundtrip_is_stable_format() {
    // 只验证格式，不碰真实窗口
    assert_eq!(format!("w-{:x}", 0x1a2bu64), "w-1a2b");
}

#[test]
fn validate_accepts_double_dash_and_rejects_unknown() {
    use crate::cli::Args;
    let ok = Args::new(&argv(&["--", "click", "@s1:e3"]));
    assert!(ok.validate().is_ok(), "-- 应该被当作分隔符");
    let missing = Args::new(&["--window".to_string()]);
    assert_eq!(missing.validate().unwrap_err().code, "BAD_ARGS");
    let unknown = Args::new(&["--windw".to_string(), "w-1".to_string()]);
    assert_eq!(unknown.validate().unwrap_err().code, "BAD_ARGS");
    let eq = Args::new(&["--depth=7".to_string()]);
    assert!(eq.validate().is_ok());
}

#[test]
fn new_id_is_unique_without_sleep() {
    use std::collections::HashSet;
    let ids: HashSet<String> = (0..10_000).map(|_| crate::store::new_id()).collect();
    assert_eq!(ids.len(), 10_000);
}

#[test]
fn every_role_token_is_a_selector() {
    for t in 50000..=50040 {
        let token = crate::uia::role_name(t);
        assert!(
            crate::is_role(token),
            "role_name({t}) = {token} 不能用于选择器"
        );
    }
}

#[test]
fn removed_features_stay_removed() {
    assert_eq!(
        crate::act::parse_mode("physical").err().unwrap().code,
        "BAD_ARGS"
    );
    let err = crate::run(&["focus".to_string(), "w-1".to_string()]).unwrap_err();
    assert_eq!(err.code, "DISABLED");
}

#[test]
fn snapshot_ids_must_be_safe() {
    assert!(crate::store::is_valid_sid("s1a2b3c4d5"));
    assert!(!crate::store::is_valid_sid("s1a2b3c4d5e6f7g8h9i0j1k2l3"));
    assert!(!crate::store::is_valid_sid("../x"));
    assert!(!crate::store::is_valid_sid("s..\\x"));
    assert!(!crate::store::is_valid_sid("x123"));
}
#[test]
fn every_command_is_documented_in_the_skill() {
    let skill = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/SKILL.md"))
        .expect("读不到 SKILL.md");
    for spec in crate::commands::COMMANDS {
        if matches!(spec.name, "focus" | "scrollinto") {
            continue; // 已禁用 / 是 scrollitem 的别名
        }
        assert!(
            skill.contains(spec.name),
            "命令 {} 没写进 SKILL.md（agent 会不知道它存在）",
            spec.name
        );
    }
}
#[test]
fn watchdog_budget_follows_declared_timeout() {
    let with_timeout = crate::cli::Args::new(&argv(&["--timeout-ms", "5000"]));
    assert_eq!(
        crate::watchdog_budget(&with_timeout).as_millis(),
        5_000 + 30_000
    );
    let with_seconds = crate::cli::Args::new(&argv(&["--seconds", "10"]));
    assert_eq!(
        crate::watchdog_budget(&with_seconds).as_millis(),
        10_000 + 30_000
    );
    let plain = crate::cli::Args::new(&argv(&[]));
    assert!(crate::watchdog_budget(&plain).as_millis() >= 5_000);
    // watch 的秒数可以是小数，看门狗预算也要跟着算，不能回落到默认值。
    // 预算下限是 1 秒，所以 0.6s 按 1s 算。
    let fractional = crate::cli::Args::new(&argv(&["--seconds", "0.6"]));
    assert_eq!(
        crate::watchdog_budget(&fractional).as_millis(),
        1_000 + 30_000
    );
}

#[test]
fn number_option_accepts_decimals_and_rejects_garbage() {
    let a = Args::new(&argv(&["--seconds", "0.6"]));
    assert_eq!(a.number("--seconds").unwrap(), Some(0.6));
    assert!(
        Args::new(&argv(&["--seconds", "abc"]))
            .number("--seconds")
            .is_err()
    );
}

#[test]
fn windows_json_schema_is_stable() {
    // 直接调命令函数，绕过管理员门槛：这里只验证枚举与字段。
    let data = crate::telemetry::windows_cmd(&Args::new(&argv(&["--all"])))
        .expect("desk windows --all 应该成功");
    let windows = data
        .get("windows")
        .and_then(|v| v.as_array())
        .expect("data.windows 必须是数组");
    assert_eq!(
        data.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as usize,
        windows.len(),
        "data.count 必须等于 data.windows 的长度"
    );
    assert!(!windows.is_empty(), "至少应该枚举到一个顶层窗口");
    for w in windows {
        for key in [
            "id",
            "hwnd",
            "title",
            "class",
            "visible",
            "minimized",
            "hung",
            "pid",
            "tid",
            "exe",
            "owner_hwnd",
            "exstyle",
            "rect",
            "topmost",
            "ghost",
            "focused",
            "dpi",
            "elevated",
            "integrity",
        ] {
            assert!(w.get(key).is_some(), "窗口缺少字段 {key}：{w}");
        }
        for key in ["x", "y", "w", "h"] {
            assert!(w["rect"].get(key).is_some(), "rect 缺少字段 {key}");
        }
        assert_ne!(w["hwnd"].as_u64().unwrap_or(0), 0, "hwnd 不能是 0");
        assert!(w["visible"].is_boolean());
        assert!(w["hung"].is_boolean());
        assert!(w["ghost"].is_boolean());
        assert!(w["topmost"].is_boolean());
        assert!(w["exstyle"].is_number());
    }

    // 默认视图必须保持旧行为：只要可见窗口。
    let visible =
        crate::telemetry::windows_cmd(&Args::new(&argv(&[]))).expect("desk windows 应该成功");
    for w in visible["windows"].as_array().unwrap() {
        assert_eq!(w["visible"], true, "默认视图不该出现隐藏窗口：{w}");
    }
}

#[test]
fn watch_returns_well_formed_events_even_when_nothing_changes() {
    // 0.6 秒、200ms 间隔：至少一次采样，events 必须是数组（允许为空）。
    let data = crate::telemetry::watch_cmd(&Args::new(&argv(&[
        "--seconds",
        "0.6",
        "--interval-ms",
        "200",
        "--all",
    ])))
    .expect("desk watch 应该成功");
    assert!(data["samples"].as_u64().unwrap_or(0) >= 1, "至少要采样一次");
    assert!(data["interval_ms"].as_u64() == Some(200));
    let events = data["events"].as_array().expect("data.events 必须是数组");
    let final_rows = data["final"].as_array().expect("data.final 必须是数组");
    assert!(!final_rows.is_empty(), "final 应该是空桌面的快照");
    let kinds = [
        "add", "remove", "title", "shown", "hidden", "hung", "respond",
    ];
    for ev in events {
        for key in ["t_ms", "kind", "hwnd", "title", "class", "pid"] {
            assert!(ev.get(key).is_some(), "事件缺少字段 {key}：{ev}");
        }
        let kind = ev["kind"].as_str().unwrap();
        assert!(kinds.contains(&kind), "未知事件类型：{kind}");
        assert!(ev["t_ms"].as_u64().is_some(), "t_ms 必须是数字");
        assert_ne!(ev["hwnd"].as_u64().unwrap_or(0), 0);
    }
}

#[test]
fn state_reports_process_and_window_health() {
    let all = crate::telemetry::windows_cmd(&Args::new(&argv(&["--all"])))
        .expect("desk windows --all 应该成功");
    let first = all["windows"]
        .as_array()
        .and_then(|w| w.first())
        .cloned()
        .expect("至少应该有一个窗口");
    let id = first["id"].as_str().unwrap().to_string();
    let data = crate::telemetry::state_cmd(&Args::new(&argv(&["--window", &id])))
        .expect("desk state --window 应该成功");
    assert_eq!(data["count"].as_u64(), Some(1));
    let process = &data["processes"][0];
    for key in [
        "pid",
        "start_time",
        "exe",
        "responding",
        "responding_hwnd",
        "threads",
        "windows_total",
        "visible",
        "hidden",
        "hung",
        "windows",
    ] {
        assert!(process.get(key).is_some(), "进程缺少字段 {key}");
    }
    assert!(process["responding"].is_boolean());
    assert_eq!(
        process["visible"].as_u64().unwrap() + process["hidden"].as_u64().unwrap(),
        process["windows_total"].as_u64().unwrap(),
        "visible + hidden 必须等于 windows_total"
    );
    for key in [
        "id",
        "hwnd",
        "pid",
        "tid",
        "title",
        "class",
        "visible",
        "minimized",
        "hung",
        "ghost",
        "owner",
        "foreground",
    ] {
        assert!(data["window"].get(key).is_some(), "窗口缺少字段 {key}");
    }
    assert_eq!(data["window"]["id"], id.as_str());
}

#[test]
fn ghost_detection_covers_class_and_dwm() {
    assert!(crate::telemetry::is_ghost("Ghost", "whatever.exe"));
    assert!(crate::telemetry::is_ghost("SomeClass", "dwm.exe"));
    assert!(!crate::telemetry::is_ghost("Notepad", "notepad.exe"));
}

/// 不变量（源码级）：动作层不得出现物理输入/移动光标的 Win32 调用。
/// 这些都是"抢前台/动光标"的实现，一旦引入就违背本技能身份。
#[test]
fn no_physical_input_symbols_in_action_layer() {
    for src in [
        include_str!("input.rs"),
        include_str!("act.rs"),
        include_str!("main.rs"),
    ] {
        // 注释里提到 "不发 SendInput" 是文档，不算实现；只看代码部分。
        let code: String = src
            .lines()
            .map(|line| line.split("//").next().unwrap_or(""))
            .collect::<Vec<_>>()
            .join("\n");
        for sym in ["SendInput", "SetCursorPos", "mouse_event", "keybd_event"] {
            assert!(
                !code.contains(sym),
                "动作层出现物理输入符号 {sym}（会抢前台/动光标）"
            );
        }
    }
}

#[test]
fn observe_flag_is_accepted() {
    let a = Args::new(&argv(&["click", "@s1:e3", "--observe"]));
    assert!(a.validate().is_ok(), "--observe should be accepted");
    assert!(a.has("--observe"));
}

fn synth_node(
    ref_id: &str,
    role: &str,
    name: &str,
    value: Option<&str>,
    checked: Option<bool>,
    x: i32,
) -> crate::uia::Node {
    crate::uia::Node {
        ref_id: ref_id.into(),
        role: role.into(),
        name: name.into(),
        automation_id: String::new(),
        class_name: String::new(),
        rect: crate::win::Rect {
            x,
            y: 10,
            width: 80,
            height: 20,
        },
        actions: vec![],
        value: value.map(str::to_string),
        checked,
        selected: None,
        enabled: true,
        offscreen: false,
        focused: false,
        depth: 1,
        path: vec![0],
        children: 0,
    }
}

#[test]
fn observe_diff_nodes_detects_changes() {
    let before = vec![
        synth_node("@s1:e1", "button", "save", None, None, 10),
        synth_node("@s1:e2", "checkbox", "enable", Some("off"), Some(false), 10),
    ];
    let mut after = before.clone();
    after[1].value = Some("on".into());
    after[1].checked = Some(true);
    after.push(synth_node("@s1:e3", "edit", "path", None, None, 10));

    let d = crate::observe::diff_nodes(&before, &after);
    assert_eq!(d["changed"], true);
    assert_eq!(d["count_before"], 2);
    assert_eq!(d["count_after"], 3);
    assert!(d["appeared"].as_array().is_some_and(|a| !a.is_empty()));
    assert!(d["value_changed"].as_array().is_some_and(|a| !a.is_empty()));
    assert!(d["state_changed"].as_array().is_some_and(|a| !a.is_empty()));
}

#[test]
fn observe_diff_nodes_is_stable_when_nothing_changes() {
    let nodes = vec![synth_node("@s1:e1", "button", "save", None, None, 10)];
    let d = crate::observe::diff_nodes(&nodes, &nodes);
    assert_eq!(d["changed"], false);
    assert_eq!(d["appeared"].as_array().unwrap().len(), 0);
    assert_eq!(d["disappeared"].as_array().unwrap().len(), 0);
}

#[test]
fn shot_scale_max_edge_keeps_aspect_and_maps_back() {
    let img = crate::shot::Image {
        width: 1920,
        height: 1080,
        bgra: vec![7u8; 1920 * 1080 * 4],
    };
    let (small, scale) = crate::shot::scale_max_edge(&img, 960);
    assert_eq!(small.width, 960);
    assert_eq!(small.height, 540);
    assert!((scale - 0.5).abs() < 0.001);
    // 默认不缩放
    let (same, one) = crate::shot::scale_max_edge(&img, 0);
    assert_eq!((same.width, same.height), (1920, 1080));
    assert_eq!(one, 1.0);
    // 长边已小于上限时不放大
    let (same2, one2) = crate::shot::scale_max_edge(&img, 3840);
    assert_eq!((same2.width, same2.height), (1920, 1080));
    assert_eq!(one2, 1.0);
}
