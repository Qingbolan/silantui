use anyhow::Result;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend};
use serde_json::json;
use silantui::{
    app::{Action, StreamEvent, Workspace, builtins},
    *,
};
use std::{fs, io::Cursor};

#[test]
fn sessions_round_trip_python_data_preserving_extra_fields() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = SessionManager::new(dir.path());
    let data = json!({"session_id":"old","created_at":"2025-01-01T19:23:59","updated_at":"2025-01-01T19:24:00","metadata":{"label":"风景"},"plugin":true,"messages":[{"role":"user","content":"早上好","timestamp":"2025-01-01T19:23:59","tokens":3}]});
    fs::write(dir.path().join("old.json"), data.to_string())?;
    let mut session = store.load("old")?.unwrap();
    assert_eq!(serde_json::to_value(&session)?, data);
    assert_eq!(
        session.get_messages()[0],
        json!({"role":"user","content":"早上好"})
    );
    session.add_message("assistant", "**Hello**");
    store.save(&session)?;
    assert_eq!(store.load("old")?, Some(session));
    let md = fs::read_to_string(store.export_markdown("old")?.unwrap())?;
    assert!(md.contains("User [19:23:59]") && md.contains("**Hello**"));
    fs::write(dir.path().join("broken.json"), "bad")?;
    assert_eq!(store.list_sessions(None)?.len(), 1);
    assert!(store.delete("old")?);
    assert!(!store.delete("old")?);
    for id in ["..", "../oops", "/abc", "..\\escape", ""] {
        assert!(store.save(&ChatSession::new(id)).is_err())
    }
    Ok(())
}

#[test]
fn config_batch_is_atomic_and_defaults_are_isolated() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("config.json");
    let mut c = ConfigManager::open(&path, true)?;
    c.set_selected_model("claude-test", None)?;
    assert_eq!(c.get_current_model_config()["provider"], "anthropic");
    let previous = c.data.clone();
    assert!(
        c.update([("x.y", json!(1)), ("models.selected.invalid", json!(1))])
            .is_err()
    );
    assert_eq!(c.data, previous);
    assert_eq!(ConfigManager::open(&path, false)?.data, previous);
    c.set("plugin.button", "✓")?;
    assert_eq!(c.get("plugin.button"), Some(&json!("✓")));
    c.reset_to_defaults()?;
    assert!(c.get("plugin").is_none());
    fs::write(&path, "{")?;
    assert!(ConfigManager::open(&path, true).is_err());
    assert_eq!(fs::read_to_string(path)?, "{");
    Ok(())
}
#[test]
fn registry_resolves_aliases_without_duplicate_entries() -> Result<()> {
    let mut r = CommandRegistry::<String>::default();
    r.register(
        CommandBuilder::new("echo", |v: &mut String, s| {
            v.push_str(s);
            Ok(())
        })
        .aliases(&["e"])
        .requires_args(true),
    )?;
    assert!(r.register(CommandBuilder::new("e", |_, _| Ok(()))).is_err());
    assert_eq!(r.list_commands().count(), 1);
    let mut out = String::new();
    assert!(r.execute("e", &mut out, "").is_err());
    r.execute("e", &mut out, "done")?;
    assert_eq!(out, "done");
    assert!(r.unregister("e"));
    assert!(r.get("echo").is_none());
    Ok(())
}
#[test]
fn translate_and_extend_catalog() -> Result<()> {
    let mut t = Translator::default();
    for lang in ["en", "zh", "ja", "es", "fr"] {
        t.set_language(lang)?;
        assert_ne!(t.get("welcome"), "welcome");
    }
    t.add_translation("local", "hello", "Hi {0}");
    t.set_language("local")?;
    assert_eq!(t.format("hello", &["Ada"]), "Hi Ada");
    assert_eq!(t.get("welcome"), "Welcome");
    assert_eq!(t.get("missing"), "missing");
    Ok(())
}
#[test]
fn input_moves_by_graphemes_and_wraps_in_columns() {
    let mut input = InputField::default();
    let press = |code| KeyEvent::new(code, KeyModifiers::NONE);
    input.insert("你👩‍💻e\u{301}");
    let lines = input.lines(4);
    assert_eq!(lines.rows, ["你👩‍💻", "e\u{301}"]);
    assert_eq!((lines.row, lines.col), (1, 1));
    input.edit(press(KeyCode::Left));
    input.edit(press(KeyCode::Backspace));
    input.edit(press(KeyCode::Delete));
    assert_eq!(input.text(), "你");
    input.insert("\r\n期末");
    input.edit(press(KeyCode::Up));
    input.insert("好");
    assert_eq!(input.text(), "你好\n期末");
    input.insert("\x1b[31m");
    assert!(!input.text().contains('\x1b'));
}
#[test]
fn rendering_adapts_to_resize_history_and_active_stream() -> Result<()> {
    let mut chat = ChatDisplay::default();
    let input = InputField::default();
    let translator = Translator::default();
    let mut view = ChatView::new(&translator, &input);
    for (w, h) in [(1, 1), (15, 6), (32, 10), (56, 19), (80, 24), (145, 42)] {
        let mut terminal = Terminal::new(TestBackend::new(w, h))?;
        for theme in [Theme::Aurora, Theme::Paper, Theme::Ember] {
            view.theme = theme.palette();
            terminal.draw(|frame| view.render(frame, &mut chat))?;
        }
    }
    let mut term = Terminal::new(TestBackend::new(75, 18))?;
    let render = |chat: &mut ChatDisplay, term: &mut Terminal<TestBackend>| -> Result<String> {
        term.draw(|f| view.render(f, chat))?;
        Ok(term
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect())
    };
    chat.add_user_message("first line");
    chat.start_assistant_message();
    chat.append_streaming(&"next\n".repeat(30));
    chat.append_streaming("last line");
    let s = render(&mut chat, &mut term)?;
    assert!(s.contains("last line") && s.contains("Esc stop") && !s.contains("first line"));
    chat.finish_assistant_message();
    chat.scroll = 999;
    assert!(render(&mut chat, &mut term)?.contains("first line"));
    Ok(())
}
#[test]
fn conversation_rolls_back_cancelled_turn_and_saves_completed_pair() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut w = Workspace {
        chat: ChatDisplay::default(),
        sessions: SessionManager::new(dir.path().join("sessions")),
        aliases: CommandManager::open(dir.path())?,
        system: None,
        client: AIClient::new(Provider::Openai, "", "example"),
        theme: Theme::Aurora,
        translator: Translator::default(),
        demo: false,
    };
    let commands = builtins();
    w.aliases.add_alias("sun", "/theme ember")?;
    w.dispatch(&commands, "/sun")?;
    assert_eq!(w.theme, Theme::Ember);
    assert!(matches!(w.dispatch(&commands, "test")?, Action::Send));
    w.receive(StreamEvent::Chunk("partial".into()))?;
    assert!(w.dispatch(&commands, "/new").is_err());
    assert_eq!(w.cancel().as_deref(), Some("test"));
    assert!(w.chat.session.messages.is_empty());
    assert!(w.receive(StreamEvent::End(Ok(()))).is_err());
    w.dispatch(&commands, "retry")?;
    w.receive(StreamEvent::Chunk("answer".into()))?;
    w.receive(StreamEvent::End(Ok(())))?;
    assert_eq!(w.sessions.list_sessions(None)?[0].messages, 2);
    let id = w.chat.session.session_id.clone();
    w.dispatch(&commands, "/new")?;
    w.dispatch(&commands, &format!("/l {id}"))?;
    assert_eq!(w.chat.session.messages[1].content, "answer");
    Ok(())
}
#[test]
fn sse_decodes_both_providers_and_propagates_failures() {
    let parse = |s: &str| {
        client::ResponseStream::new(Cursor::new(s.to_owned())).collect::<Result<String>>()
    };
    assert_eq!(
        parse(
            ": ping\ndata: {\"choices\":[{\"delta\":{\"content\":\"中\"}}]}\r\n\r\ndata: [DONE]\n"
        )
        .unwrap(),
        "中"
    );
    assert_eq!(parse("event: content_block_delta\ndata: {\"delta\":{\"text\":\"ok\"}}\n\ndata: {\"type\":\"message_stop\"}\n").unwrap(),"ok");
    assert!(parse("data: {}\n").is_err());
    assert!(parse("data: {\"error\":{}}\n").is_err());
    assert!(parse("data: invalid\n").is_err());
}
#[test]
fn native_logger_cleans_up_and_honors_log_level() -> Result<()> {
    let mut l = ModernLogger::new(vec![], Level::Warning);
    l.info("hidden")?;
    l.error("visible")?;
    l.banner("GemBench", "Evaluation", "Offline", "slant")?;
    l.stage("检索")?;
    l.progress(2, "Saving").advance(2)?;
    l.tmp_progress(3, "Temporary").advance(1)?;
    let output = String::from_utf8(l.into_inner())?;
    assert!(
        !output.contains("hidden") && !output.contains("Temporary") && !output.contains('\x1b')
    );
    assert!(output.contains("visible") && output.contains("检索") && output.contains("100%"));
    Ok(())
}
#[test]
fn form_reprompts_and_returns_typed_values() -> Result<()> {
    let form = UIBuilder::default()
        .form("Setup")
        .add_field("n", "Count", FieldType::Integer, true)
        .add_field(
            "choice",
            "Choice",
            FieldType::Choice(vec!["A".into()]),
            true,
        );
    let mut out = vec![];
    let values = form.prompt(Cursor::new("invalid\n42\nB\nA\n"), &mut out)?;
    assert_eq!(values, json!({"n":42,"choice":"A"}));
    Ok(())
}

#[test]
fn log_layout_is_compact_and_bounded() -> Result<()> {
    for color in [false, true] {
        for width in [12, 24, 42, 80] {
            let mut log = ModernLogger::new(Vec::new(), Level::Info);
            log.width = width;
            log.color = color;
            log.stage("数据集 · Retrieval")?;
            log.banner(
                "GemBench",
                "Evaluation",
                "A long description with [bold]styled words[/bold] to wrap.",
                "slant",
            )?;
            log.metadata(&[
                ("Model".into(), "gpt-4".into()),
                ("Workers".into(), "4".into()),
            ])?;
            log.info_panel("Model", "gpt-4")?;
            let t = log
                .table("Metrics")
                .add_column("Task")
                .add_column("Value")
                .add_row(["检索", "0.71"]);
            log.print_table(&t)?;
            let out = String::from_utf8(log.into_inner())?;
            let rows = plain(&out);
            let lines: Vec<_> = rows.lines().collect();
            let top = lines.iter().position(|line| line.contains('╭')).unwrap();
            assert_eq!(
                lines.iter().filter(|line| line.trim().is_empty()).count(),
                1 + usize::from(width == 80)
            );
            let metrics = lines
                .iter()
                .position(|line| line.contains("Metrics"))
                .unwrap();
            assert_eq!(lines[metrics + 1], "");
            assert!(lines[metrics + 2].trim_start().starts_with("Task"));
            assert_eq!(lines[top - 1].is_empty(), width == 80);
            let body = lines[top + 1];
            let metadata = lines
                .iter()
                .find(|line| line.trim_start().starts_with("Model"))
                .unwrap();
            assert_eq!(body.find('│'), lines[0].find('数'));
            assert_eq!(cells(body) + body.find('│').unwrap(), width);
            assert_eq!(
                metadata.find("Model"),
                Some(cells(body.split_once('A').unwrap().0))
            );
            for line in out.lines() {
                assert!(
                    cells(line) <= width,
                    "{} > {width}: {:?}",
                    cells(line),
                    plain(line)
                );
            }
            assert!(!out.contains("[bold]"));
            assert_eq!(color, out.contains('\x1b'));
        }
    }
    Ok(())
}
#[test]
fn task_state_stays_stopped_and_handles_zero_total() {
    let s = Surface {
        width: 52,
        color: false,
    };
    let mut task = ProgressState::new(0, "Empty queue", false);
    task.start();
    task.stop();
    assert!(task.render(s).contains("100%"));
    task.start();
    assert!(task.stopped());
    for width in 1..85 {
        let mut task = ProgressState::new(1234, "Evaluation · 评分", false);
        task.start();
        task.update(Some(922), 0);
        assert!(cells(&task.render(Surface { width, color: true })) <= width);
    }
}

#[test]
fn grouped_progress_tracks_real_worker_counts_in_fixed_columns() {
    let groups = ProgressGroups::new(
        "Embedding",
        vec![("甲".into(), 10), ("B".into(), 10)],
        "responses",
        "Sentences",
    )
    .unwrap();
    for _ in 0..5 {
        groups.advance("甲", 250).unwrap()
    }
    let mut state = ProgressState::new(20, "Embedding", false);
    state.groups = Some(groups.clone());
    state.start();
    let full = state.render(Surface {
        width: 94,
        color: false,
    });
    assert!(full.contains("25.0%") && full.contains("1,250") && full.contains("5/10"));
    let track = full.lines().nth(1).unwrap();
    assert!(track.starts_with("  ╺") && track.ends_with('╴'));
    for width in 1..120 {
        for height in [6, 20] {
            let view = state.render_in(Surface { width, color: true }, height);
            assert!(view.lines().count() <= height);
            assert!(
                view.lines().all(|line| cells(line) <= width),
                "{width} {view}"
            );
        }
    }
    assert!(groups.advance("C", 1).is_err());
    for _ in 0..5 {
        groups.advance("甲", 0).unwrap()
    }
    assert!(groups.advance("甲", 1).is_err());
}

#[test]
fn six_digit_worker_counts_stay_separate_from_percentages() {
    let groups =
        ProgressGroups::new("Batch", vec![("A".into(), 100_000)], "items", "Tokens").unwrap();
    let state = ProgressState::grouped(100_000, groups.clone()).unwrap();
    for _ in 0..100_000 {
        groups.advance("A", 2).unwrap();
    }
    assert_eq!(groups.count_at(0), Some(("A".into(), 100_000, 200_000)));
    assert_eq!(groups.count_at(1), None);
    for width in 36..=100 {
        let view = state.render(Surface {
            width,
            color: false,
        });
        let row = view.lines().last().unwrap();
        assert!(!row.contains("%1") && !row.contains('…'), "{width}: {row}");
        if width >= 50 {
            assert!(row.contains("100%  100000/100000"), "{width}: {row}");
        }
        assert!(cells(row) <= width);
    }
}

#[test]
fn activity_tail_survives_refresh_and_overflow() {
    let mut region = LiveRegion::default();
    region.refresh("Heading\n0%\nActivity".into(), 2);
    assert_eq!(region.insert("first\n"), "\nfirst");
    let update = region.refresh("Heading\n20%\nActivity".into(), 2);
    assert!(update.contains("20%") && !update.contains("Heading") && !update.contains("first"));
    region.insert("second\n");
    let overflow = region.insert("third\n");
    assert!(overflow.contains("first\nHeading"));
    let final_output = region.finish("Finished".into());
    assert!(final_output.ends_with("Finished\nsecond\nthird\n"));
    assert_eq!(region.insert("plain\n"), "plain\n");
}

#[test]
fn resume_native_progress_and_step_number() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("run.log");
    let mut log = ModernLogger::new(Vec::new(), Level::Info);
    log.file = Some(std::sync::Arc::new(LogFile::new(&path, 4096, 1)?));
    log.section("Inputs")?;
    log.step("Download")?;
    {
        let mut progress = log.progress(20, "Rows");
        progress.advance(7)?;
        progress.checkpoint()?;
    }
    drop(log);
    let mut log = ModernLogger::new(Vec::new(), Level::Info);
    log.restore(LogFile::resume(&path, 4096, 1)?);
    assert_eq!(log.current_section(), "Inputs");
    {
        let mut progress = log.resume_progress().unwrap();
        assert_eq!(progress.completed(), 7);
        progress.advance(13)?;
    }
    assert!(log.resume_progress().is_none());
    log.step("Check rows")?;
    let saved = fs::read_to_string(&path)?;
    assert!(saved.contains("Step 02") && saved.contains("20/20"));
    Ok(())
}

#[test]
fn section_tab_fits_unicode_and_compacts_without_color() -> Result<()> {
    for width in 1..=112 {
        for color in [true, false] {
            let mut log = ModernLogger::new(Vec::new(), Level::Info);
            log.width = width;
            log.color = color;
            log.section("检索 · Retrieval")?;
            let out = String::from_utf8(log.into_inner())?;
            assert!(out.lines().all(|l| cells(l) <= width), "{width}: {out}");
            assert_eq!(out.lines().count(), 1);
            assert!(!out.contains("\x1b_G"));
            assert!(!out.contains("SECTION"));
            if color && width >= 48 {
                assert!(out.contains("48;2;") && out.contains("检索 · Retrieval"));
            }
        }
    }
    Ok(())
}

#[test]
fn steps_and_experiment_blocks_share_a_left_edge() -> Result<()> {
    for (width, margin) in [(31, 0), (32, 1), (71, 1), (72, 2), (112, 2)] {
        for color in [false, true] {
            let mut log = ModernLogger::new(Vec::new(), Level::Info);
            log.width = width;
            log.color = color;
            log.section("Evidence")?;
            log.step("Inspect\nSQLite")?;
            log.metrics(&[Metric::new("Charts", "10", "")])?;
            log.step("Compare")?;
            let output = String::from_utf8(log.into_inner())?;
            let text = plain(&output);
            let rows: Vec<_> = text.lines().collect();
            assert_eq!(rows[1], "");
            assert_eq!(rows[5], "");
            assert_eq!(
                cells(rows[2].split_once("Inspect").unwrap().0),
                cells(rows[3].split_once("SQLite").unwrap().0)
            );
            for row in [rows[2], rows[4], rows[6]] {
                assert_eq!(row.len() - row.trim_start().len(), margin, "{row:?}");
            }
            let mut view = ExperimentView::new("Evidence", None);
            view.metrics(vec![Metric::new("Charts", "10", "")])?;
            view.round("R0", 1, 2, vec![])?;
            view.details("Cells", vec!["Status".into()], vec![vec!["Miss".into()]], 1)?;
            let s = Surface { width, color };
            let full = view.render(s, 9, true);
            let text = plain(&full);
            let rows: Vec<_> = text.lines().collect();
            assert_eq!(rows.len(), 9);
            assert_eq!((rows[1], rows[5]), ("", ""));
            for line in rows.iter().filter(|row| !row.is_empty()) {
                assert_eq!(line.len() - line.trim_start().len(), margin, "{line:?}");
            }
            let short = view.render(s, 7, true);
            assert_eq!(full.replace("\n\n", "\n"), short);
        }
    }
    Ok(())
}

#[test]
fn experiment_counts_and_detail_bounds() -> Result<()> {
    let mut view = ExperimentView::new("Round [red]", None);
    view.metrics(vec![Metric::new("Stage", "输入", "info")])?;
    view.round("R0", 0, 0, vec![])?;
    view.round("R1", 8, 10, vec![])?;
    view.round("R2", 7, 10, vec![("Loss".into(), "0.3".into())])?;
    view.details(
        "Issues",
        vec!["Status".into(), "Name".into(), "ID".into()],
        (0..20)
            .map(|n| vec!["Miss".into(), format!("结果 {n}"), format!("p{n}")])
            .collect(),
        2,
    )?;
    let s = Surface {
        width: 90,
        color: true,
    };
    let render = view.render(s, 22, true);
    assert!(render.contains("Round [red]") && render.contains("-1") && !render.contains("+8"));
    assert!(render.contains("2/20") && !render.contains("p19") && render.contains("d expand"));
    view.expand(true);
    view.page(1);
    assert!(view.render(s, 22, true).contains("p19"));
    for width in [1, 6, 12, 20, 24, 31, 36, 52, 64, 91] {
        for height in [1, 3, 7, 10, 24] {
            let rendered = view.render(Surface { width, ..s }, height, true);
            assert!(rendered.lines().count() <= height);
            for line in rendered.lines() {
                assert!(cells(line) <= width, "{width} {height} {line:?}");
            }
        }
    }
    Ok(())
}

#[test]
fn experiment_invalid_update_keeps_previous_view() -> Result<()> {
    let mut view = ExperimentView::new("Experiment", None);
    view.round("R0", 2, 3, vec![])?;
    let s = Surface {
        width: 80,
        color: false,
    };
    let original = view.render(s, 16, false);
    assert!(view.round("R0", 4, 3, vec![]).is_err());
    assert!(
        view.details("bad", vec!["Name".into()], vec![vec![]], 1)
            .is_err()
    );
    assert!(view.style("Miss", "invalid").is_err());
    assert_eq!(original, view.render(s, 16, false));
    Ok(())
}

#[test]
fn scoped_step_previews_only_when_space_allows_and_releases_the_region() -> Result<()> {
    let mut log = ModernLogger::new(Vec::new(), Level::Info);
    log.color = true;
    log.width = 42;
    let mut region = LiveRegion::default();
    log.begin_step(&mut region, "Read", Some("Unstarted"), true, 2)?;
    let start = String::from_utf8(log.take_output())?;
    assert_eq!(plain(&start), " ❯ 01  Read");
    assert!(log.section("Other").is_err());
    assert!(log.step("Nested").is_err());
    assert_eq!(log.step_number(), 1);
    let mut task = ProgressState::new(10, "Charts", false);
    task.start();
    let progress = region.progress(&task, log.surface(), 2);
    assert!(progress.contains("0/10") && !progress.contains("Unstarted"));
    assert!(log.end_step(&mut region, true).is_err());
    log.width = 92;
    assert!(region.progress(&task, log.surface(), 9).contains("ETA"));
    task.stop();
    region.progress(&task, log.surface(), 9);
    log.end_step(&mut region, false)?;
    let failed = String::from_utf8(log.take_output())?;
    assert!(plain(&failed).contains(" × 01  Read"));
    assert!(failed.contains("0/10") && !failed.contains("Unstarted") && !failed.contains("ETA"));
    assert!(!region.is_active());
    assert!(log.end_step(&mut region, true).is_err());
    log.section("Next")?;
    assert_eq!(log.step_number(), 0);
    Ok(())
}

#[test]
fn numbered_headings_fit_and_follow_the_step_margin() -> Result<()> {
    for width in 1..=100 {
        for color in [true, false] {
            let mut log = ModernLogger::new(vec![], Level::Info);
            log.width = width;
            log.color = color;
            log.chapter("Learn")?;
            log.section("Charts")?;
            log.subsection("检索 · Retrieval")?;
            log.step("Read")?;
            let output = String::from_utf8(log.into_inner())?;
            assert!(
                output.lines().all(|line| cells(line) <= width),
                "{width}: {output}"
            );
            if width >= 30 {
                let text = plain(&output);
                let rows: Vec<_> = text.lines().collect();
                let margin = rows[5].len() - rows[5].trim_start().len();
                assert_eq!((rows[1], rows[4]), ("", ""));
                assert!(rows[0][margin..].starts_with(if color {
                    " 1  Learn"
                } else {
                    "1  Learn"
                }));
                assert!(rows[2][margin..].starts_with("1.1  Charts"));
                assert_eq!(&rows[3][margin..], "1.1.1  检索 · Retrieval");
            }
        }
    }
    Ok(())
}

#[test]
fn restore_flat_checkpoint_and_reject_missing_numbered_parents() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("old.log");
    let file = LogFile::new(&path, 0, 0)?;
    let mut state = json!({"version":1,"name":"run","section":"Read","step":2,"task":null});
    fs::write(file.state_path(), serde_json::to_vec(&state)?)?;
    let mut log = ModernLogger::new(vec![], Level::Info);
    log.restore(LogFile::resume(&path, 0, 0)?);
    assert_eq!((log.current_section(), log.step_number()), ("Read", 2));
    assert!(log.heading_number().is_empty());
    log.step("Resume")?;
    assert_eq!(log.step_number(), 3);
    log.chapter("Learn")?;
    assert_eq!(log.heading_number(), "1");
    for indices in [[0, 1, 0], [1, 0, 2], [1, usize::MAX, 0]] {
        state["indices"] = json!(indices);
        fs::write(file.state_path(), serde_json::to_vec(&state)?)?;
        assert!(LogFile::resume(&path, 0, 0).is_err());
    }
    Ok(())
}
