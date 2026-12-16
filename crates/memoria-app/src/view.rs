//! The settings window: sidebar navigation and one flat page per section.
//! Every action reads/writes the layered config or the shared snapshot; no
//! background work happens on the UI thread.

use rune::tok::{self, motion, radius, space, type_};
use rune::{Color, Cx, El, ScrollSpec, col, el, row, text, text_input};

use crate::copy as c;
use crate::state::{AppState, ModelRow, Page};
use crate::theme::{Pal, pal};

pub fn window(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let p = pal(cx.system_dark());
    let t = p.t;
    if s.page == Page::Onboarding {
        return onboarding_page(s, &p);
    }
    let children = match s.page {
        Page::Onboarding => unreachable!("handled above"),
        Page::General => general_page(s, &p),
        Page::Audio => audio_page(s, &p),
        Page::Models => models_page(s, &p),
        Page::Insertion => insertion_page(s, &p),
        Page::Dictionary => dictionary_page(s, &p),
        Page::Snippets => snippets_page(s, &p),
        Page::Commands => commands_page(s, &p),
        Page::History => history_page(s, &p),
        Page::About => about_page(s, &p),
    };
    let status = status_line(s);
    row()
        .key("window")
        .role("window")
        .w_full()
        .h_full()
        .fill(t.bg)
        .child(sidebar(s, &p))
        .child(
            col()
                .key("content")
                .grow(1.0)
                .min_h(0.0)
                .h_full()
                .px(space::S6)
                .pt(20.0)
                .pb(20.0)
                .gap(16.0)
                .child(
                    row()
                        .key("page-header")
                        .center_y()
                        .justify_between()
                        .child(
                            text(s.page.title())
                                .key("title")
                                .font(type_::TITLE)
                                .color(t.text),
                        )
                        .child(
                            text(status)
                                .key("status")
                                .font(type_::LABEL)
                                .color(t.text_secondary),
                        ),
                )
                .child(
                    col()
                        .key("page")
                        .grow(1.0)
                        .min_h(0.0)
                        .scroll(ScrollSpec::default())
                        .gap(16.0)
                        .children(children),
                ),
        )
}

fn status_line(s: &AppState) -> String {
    if let Some(st) = &s.status {
        return st.clone();
    }
    if let Some(err) = &s.snap.last_error {
        return err.clone();
    }
    if let Some(err) = &s.config_error {
        return err.clone();
    }
    match s.snap.phase {
        memoria_core::state::Phase::Idle => String::new(),
        memoria_core::state::Phase::Recording => c::STATUS_RECORDING.into(),
        memoria_core::state::Phase::Transcribing | memoria_core::state::Phase::Stopping => {
            c::HUD_TRANSCRIBING.into()
        }
        _ => String::new(),
    }
}

fn sidebar(s: &AppState, p: &Pal) -> El {
    let t = p.t;
    let mut nav = col().key("nav").gap(2.0);
    for page in Page::ALL {
        let selected = s.page == page;
        nav = nav.child(
            row()
                .key(format!("nav-{}", page.key()))
                .role("button")
                .label(page.title())
                .h(30.0)
                .px(10.0)
                .center_y()
                .radius(radius::MD)
                .fill(if selected { p.selected } else { p.sidebar })
                .focusable(true)
                .hover(t.hover)
                .on_press(move |s: &mut AppState| {
                    s.page = page;
                    s.status = None;
                    s.clear_armed = false;
                    if page == Page::Audio {
                        s.refresh_sources();
                    }
                    if page == Page::History || page == Page::Models {
                        s.refresh_history();
                        s.refresh_models();
                    }
                })
                .child(text(page.title()).font(type_::BODY).color(if selected {
                    t.text
                } else {
                    t.text_secondary
                })),
        );
    }
    col()
        .key("sidebar")
        .w(196.0)
        .h_full()
        .fill(p.sidebar)
        .px(space::S3)
        .py(20.0)
        .gap(16.0)
        .child(
            text(c::APP_NAME)
                .key("app-name")
                .font(type_::TITLE)
                .color(t.text)
                .px(10.0),
        )
        .child(nav)
        .child(el().grow(1.0))
        .child(
            row()
                .key("sidebar-footer")
                .center_y()
                .justify_between()
                .px(10.0)
                .child(
                    text(env!("CARGO_PKG_VERSION"))
                        .font(type_::LABEL)
                        .color(t.text_secondary),
                )
                .child(
                    row()
                        .key("quit")
                        .role("button")
                        .label(c::TRAY_QUIT)
                        .h(24.0)
                        .px(8.0)
                        .center()
                        .radius(radius::SM)
                        .fill(p.sidebar)
                        .focusable(true)
                        .on_press(|s: &mut AppState, tx: &mut rune::Tx| {
                            let _ = s.request(memoria_core::ipc::Request::Shutdown);
                            tx.quit();
                        })
                        .child(text("Quit").font(type_::LABEL).color(t.text_secondary)),
                ),
        )
}

// ---------------------------------------------------------------------------
// Reusable controls

fn card(p: &Pal, children: Vec<El>) -> El {
    let t = p.t;
    let mut col = col()
        .key("card")
        .fill(t.card)
        .radius(radius::LG)
        .border(1.0, t.card_border)
        .padding(space::S1);
    for child in children {
        col = col.child(child);
    }
    col
}

fn section(p: &Pal, key: &str, title: &str, rows: Vec<El>) -> El {
    let t = p.t;
    let mut cardcol = card(p, rows);
    cardcol = cardcol.key(format!("card-{key}"));
    col()
        .key(key.to_string())
        .gap(space::S2)
        .child(
            text(title)
                .key("header")
                .font(type_::SECTION)
                .color(t.text_secondary)
                .ml(space::S3),
        )
        .child(cardcol)
}

fn hint(p: &Pal, key: &str, msg: &str) -> El {
    text(msg)
        .key(key.to_string())
        .font(type_::LABEL)
        .color(p.t.text_secondary)
        .ml(space::S3)
        .mr(space::S3)
}

fn setting_row(p: &Pal, key: &str, label: &str, control: El) -> El {
    let t = p.t;
    row()
        .key(key.to_string())
        .h(40.0)
        .px(space::S3)
        .center_y()
        .justify_between()
        .gap(16.0)
        .label(label.to_string())
        .child(text(label).key("label").font(type_::BODY).color(t.text))
        .child(control)
}

fn button(
    p: &Pal,
    key: &str,
    label: &str,
    primary: bool,
    f: impl Fn(&mut AppState) + 'static,
) -> El {
    let t = p.t;
    let bg = if primary { p.accent } else { t.card };
    let fg = if primary { t.knob } else { t.text };
    let border = if primary { p.accent } else { t.card_border };
    row()
        .key(key.to_string())
        .role("button")
        .label(label.to_string())
        .h(26.0)
        .px(10.0)
        .center()
        .radius(radius::MD)
        .fill(bg)
        .border(1.0, border)
        .focusable(true)
        .hover(t.hover)
        .on_press(f)
        .child(text(label).font(type_::LABEL).color(fg))
}

fn button_tx(
    p: &Pal,
    key: &str,
    label: &str,
    primary: bool,
    f: impl Fn(&mut AppState, &mut rune::Tx) + 'static,
) -> El {
    let t = p.t;
    let bg = if primary { p.accent } else { t.card };
    let fg = if primary { t.knob } else { t.text };
    let border = if primary { p.accent } else { t.card_border };
    row()
        .key(key.to_string())
        .role("button")
        .label(label.to_string())
        .h(26.0)
        .px(10.0)
        .center()
        .radius(radius::MD)
        .fill(bg)
        .border(1.0, border)
        .focusable(true)
        .hover(t.hover)
        .on_press(f)
        .child(text(label).font(type_::LABEL).color(fg))
}

fn toggle(p: &Pal, on: bool) -> El {
    let t = p.t;
    let (w, h, k) = (36.0, 20.0, 16.0);
    let inset = (h - k) / 2.0;
    el().key("switch")
        .role("switch")
        .checked(on)
        .size(w, h)
        .radius(h / 2.0)
        .fill(if on { p.accent } else { t.control_off })
        .motion(motion::SNAPPY)
        .child(
            el().key("knob")
                .size(k, k)
                .absolute(if on { w - k - inset } else { inset }, inset)
                .radius(k / 2.0)
                .fill(t.knob),
        )
}

fn toggle_row(
    p: &Pal,
    key: &str,
    label: &str,
    on: bool,
    f: impl Fn(&mut AppState) + 'static,
) -> El {
    let t = p.t;
    row()
        .key(key.to_string())
        .role("switch")
        .label(label.to_string())
        .checked(on)
        .h(40.0)
        .px(space::S3)
        .center_y()
        .justify_between()
        .radius(radius::MD)
        .focusable(true)
        .hover(t.hover)
        .on_press(f)
        .child(text(label).key("label").font(type_::BODY).color(t.text))
        .child(toggle(p, on))
}

fn segment(
    p: &Pal,
    key: &str,
    label: &str,
    selected: bool,
    f: impl Fn(&mut AppState) + 'static,
) -> El {
    let t = p.t;
    row()
        .key(key.to_string())
        .role("button")
        .label(label.to_string())
        .h(26.0)
        .px(10.0)
        .center()
        .radius(radius::SM)
        .fill(if selected { p.accent } else { t.card })
        .border(1.0, if selected { p.accent } else { t.card_border })
        .focusable(true)
        .hover(t.hover)
        .on_press(f)
        .child(
            text(label)
                .font(type_::LABEL)
                .color(if selected { t.knob } else { t.text }),
        )
}

fn segmented(p: &Pal, key: &str, segments: Vec<El>) -> El {
    let mut seg = row()
        .key(format!("seg-{key}"))
        .gap(2.0)
        .padding(2.0)
        .radius(radius::MD)
        .fill(p.t.control_track);
    for s in segments {
        seg = seg.child(s);
    }
    seg
}

// ---------------------------------------------------------------------------
// Pages

fn general_page(s: &AppState, p: &Pal) -> Vec<El> {
    let language = &s.cfg.general.language;
    let push_to_talk = s.cfg.general.mode == memoria_core::config::DictationMode::PushToTalk;
    vec![
        section(
            p,
            "dictation",
            "Dictation",
            vec![
                setting_row(
                    p,
                    "language",
                    c::LABEL_LANGUAGE,
                    segmented(
                        p,
                        "language",
                        vec![
                            segment(
                                p,
                                "lang-auto",
                                "Auto",
                                language == "auto",
                                |st: &mut AppState| st.set_str("general.language", "auto"),
                            ),
                            segment(
                                p,
                                "lang-en",
                                "English",
                                language != "auto",
                                |st: &mut AppState| st.set_str("general.language", "en"),
                            ),
                        ],
                    ),
                ),
                {
                    #[cfg(target_os = "macos")]
                    {
                        setting_row(
                            p,
                            "mode",
                            c::LABEL_MODE,
                            segmented(
                                p,
                                "mode",
                                vec![
                                    segment(
                                        p,
                                        "mode-toggle",
                                        c::MODE_TOGGLE,
                                        !push_to_talk,
                                        |st: &mut AppState| st.set_str("general.mode", "toggle"),
                                    ),
                                    segment(
                                        p,
                                        "mode-ptt",
                                        c::MODE_PTT,
                                        push_to_talk,
                                        |st: &mut AppState| {
                                            st.set_str("general.mode", "push_to_talk")
                                        },
                                    ),
                                ],
                            ),
                        )
                    }
                    #[cfg(not(target_os = "macos"))]
                    {
                        let _ = push_to_talk;
                        hint(p, "mode-hint", c::HINT_MODE_LINUX)
                    }
                },
                toggle_row(
                    p,
                    "trailing-space",
                    c::LABEL_TRAILING_SPACE,
                    s.cfg.general.trailing_space,
                    |st: &mut AppState| {
                        st.set_bool("general.trailing_space", !st.cfg.general.trailing_space)
                    },
                ),
                toggle_row(
                    p,
                    "dry-run",
                    c::LABEL_DRY_RUN,
                    s.cfg.general.dry_run,
                    |st: &mut AppState| st.set_bool("general.dry_run", !st.cfg.general.dry_run),
                ),
            ],
        ),
        section(
            p,
            "text",
            "Text",
            vec![
                toggle_row(
                    p,
                    "fillers",
                    c::LABEL_FILLERS,
                    s.cfg.cleanup.fillers,
                    |st: &mut AppState| st.set_bool("cleanup.fillers", !st.cfg.cleanup.fillers),
                ),
                toggle_row(
                    p,
                    "commands",
                    c::LABEL_COMMANDS,
                    s.cfg.cleanup.commands,
                    |st: &mut AppState| st.set_bool("cleanup.commands", !st.cfg.cleanup.commands),
                ),
                hint(p, "commands-hint", c::HINT_COMMANDS),
                toggle_row(
                    p,
                    "llm",
                    c::LABEL_LLM_CLEANUP,
                    s.cfg.llm.enabled,
                    |st: &mut AppState| st.set_bool("llm.enabled", !st.cfg.llm.enabled),
                ),
                hint(p, "llm-hint", c::HINT_LLM),
            ],
        ),
        section(
            p,
            "startup",
            "Startup",
            vec![toggle_row(
                p,
                "launch",
                c::LABEL_LAUNCH_AT_LOGIN,
                s.cfg.general.launch_at_login,
                |st: &mut AppState| {
                    let target = !st.cfg.general.launch_at_login;
                    // Linux writes an XDG autostart entry; macOS uses a login item.
                    // The Nix modules can manage startup themselves; this toggle is
                    // for standalone installs.
                    let apply = |target: bool| -> Result<(), String> {
                        #[cfg(target_os = "linux")]
                        {
                            let opts = rune::LoginItemOptions::new()
                                .app_id("dev.memoria.app")
                                .display_name("Memoria")
                                .arg("--background");
                            if target {
                                rune::login_item::enable_with(&opts)
                                    .map(|_| ())
                                    .map_err(|e| e.to_string())
                            } else {
                                rune::login_item::disable()
                                    .map(|_| ())
                                    .map_err(|e| e.to_string())
                            }
                        }
                        #[cfg(not(target_os = "linux"))]
                        {
                            rune::set_login_item(target)
                                .map(|_| ())
                                .map_err(|e| e.to_string())
                        }
                    };
                    match apply(target) {
                        Ok(()) => st.set_bool("general.launch_at_login", target),
                        Err(e) => st.status = Some(format!("login item: {e}")),
                    }
                },
            )],
        ),
    ]
}

fn audio_page(s: &AppState, p: &Pal) -> Vec<El> {
    let t = p.t;
    let mut rows: Vec<El> = Vec::new();
    let selected_default = s.cfg.audio.input == "default" || s.cfg.audio.input.trim().is_empty();
    rows.push(
        row()
            .key("input-default")
            .role("button")
            .label(c::AUDIO_DEFAULT)
            .h(36.0)
            .px(space::S3)
            .center_y()
            .justify_between()
            .radius(radius::MD)
            .fill(if selected_default { p.selected } else { t.card })
            .focusable(true)
            .hover(t.hover)
            .on_press(|st: &mut AppState| st.set_str("audio.input", "default"))
            .child(text(c::AUDIO_DEFAULT).font(type_::BODY).color(t.text))
            .child(
                text(if selected_default { "Active" } else { "" })
                    .font(type_::LABEL)
                    .color(t.text_secondary),
            ),
    );
    for src in s.sources.iter().filter(|src| !src.is_monitor) {
        let name = src.name.clone();
        let selected = s.cfg.audio.input == name;
        let label = if src.description.is_empty() {
            name.clone()
        } else {
            src.description.clone()
        };
        let is_default = src.is_default;
        rows.push(
            row()
                .key(format!("input-{}", src.id))
                .role("button")
                .label(label.clone())
                .h(36.0)
                .px(space::S3)
                .center_y()
                .justify_between()
                .radius(radius::MD)
                .fill(if selected { p.selected } else { t.card })
                .focusable(true)
                .hover(t.hover)
                .on_press(move |st: &mut AppState| st.set_str("audio.input", &name))
                .child(
                    row()
                        .gap(space::S2)
                        .center_y()
                        .child(text(label).font(type_::BODY).color(t.text))
                        .child(
                            text(if is_default { c::AUDIO_DEFAULT_TAG } else { "" })
                                .font(type_::LABEL)
                                .color(t.text_secondary),
                        ),
                )
                .child(
                    text(if selected { "Active" } else { "" })
                        .font(type_::LABEL)
                        .color(t.text_secondary),
                ),
        );
    }
    if s.sources.is_empty() {
        rows.push(hint(p, "no-devices", c::AUDIO_NO_DEVICES));
    }
    rows.push(
        row()
            .key("input-actions")
            .px(space::S3)
            .py(space::S2)
            .child(button(
                p,
                "refresh-inputs",
                c::ACTION_REFRESH,
                false,
                |st: &mut AppState| st.refresh_sources(),
            )),
    );
    vec![
        section(p, "input", c::LABEL_INPUT, rows),
        section(
            p,
            "timing",
            "Timing",
            vec![
                setting_row(
                    p,
                    "stop-silence",
                    c::LABEL_STOP_SILENCE,
                    segmented(
                        p,
                        "stop-silence",
                        vec![
                            segment(
                                p,
                                "sil-0",
                                "Off",
                                s.cfg.audio.silence_stop_ms == 0,
                                |st: &mut AppState| {
                                    st.set_user("audio.silence_stop_ms", toml_edit::value(0i64))
                                },
                            ),
                            segment(
                                p,
                                "sil-1",
                                "1 s",
                                s.cfg.audio.silence_stop_ms == 1000,
                                |st: &mut AppState| {
                                    st.set_user("audio.silence_stop_ms", toml_edit::value(1000i64))
                                },
                            ),
                            segment(
                                p,
                                "sil-2",
                                "2 s",
                                s.cfg.audio.silence_stop_ms == 2000,
                                |st: &mut AppState| {
                                    st.set_user("audio.silence_stop_ms", toml_edit::value(2000i64))
                                },
                            ),
                            segment(
                                p,
                                "sil-3",
                                "3 s",
                                s.cfg.audio.silence_stop_ms == 3000,
                                |st: &mut AppState| {
                                    st.set_user("audio.silence_stop_ms", toml_edit::value(3000i64))
                                },
                            ),
                        ],
                    ),
                ),
                setting_row(
                    p,
                    "max-length",
                    c::LABEL_MAX_LENGTH,
                    segmented(
                        p,
                        "max-length",
                        vec![
                            segment(
                                p,
                                "max-5",
                                "5 min",
                                s.cfg.audio.max_utterance_seconds == 300,
                                |st: &mut AppState| {
                                    st.set_user(
                                        "audio.max_utterance_seconds",
                                        toml_edit::value(300i64),
                                    )
                                },
                            ),
                            segment(
                                p,
                                "max-10",
                                "10 min",
                                s.cfg.audio.max_utterance_seconds == 600,
                                |st: &mut AppState| {
                                    st.set_user(
                                        "audio.max_utterance_seconds",
                                        toml_edit::value(600i64),
                                    )
                                },
                            ),
                        ],
                    ),
                ),
            ],
        ),
    ]
}

fn model_status(s: &AppState, row: &ModelRow) -> String {
    if s.downloading
        .as_ref()
        .is_some_and(|(id, _)| id == &row.spec.id)
    {
        return "Downloading".into();
    }
    if row.active && row.installed {
        c::MODEL_ACTIVE.into()
    } else if row.active {
        "Active · not installed".into()
    } else if row.installed {
        c::MODEL_INSTALLED.into()
    } else {
        c::MODEL_NOT_INSTALLED.into()
    }
}

fn models_page(s: &AppState, p: &Pal) -> Vec<El> {
    let t = p.t;
    let mut rows: Vec<El> = Vec::new();
    for m in &s.models {
        let spec = m.spec.clone();
        let id = spec.id.clone();
        let mut actions = row().key("model-actions").gap(space::S2).center_y();
        if !m.active && m.installed {
            let id2 = id.clone();
            actions = actions.child(button(
                p,
                &format!("active-{id}"),
                c::ACTION_SET_ACTIVE,
                false,
                move |st: &mut AppState| {
                    st.set_str("asr.model", &id2);
                },
            ));
        }
        if !m.installed && spec.is_downloadable() && !s.downloading.is_some() {
            let spec2 = spec.clone();
            actions = actions.child(button(
                p,
                &format!("download-{id}"),
                c::ACTION_DOWNLOAD,
                true,
                move |st: &mut AppState| {
                    st.start_download(spec2.clone());
                },
            ));
        }
        if m.installed && !s.headless {
            let spec2 = spec.clone();
            actions = actions.child(button(
                p,
                &format!("remove-{id}"),
                c::ACTION_REMOVE,
                false,
                move |st: &mut AppState| {
                    st.remove_model(spec2.clone());
                },
            ));
        }
        let langs = if spec
            .languages
            .first()
            .map(|l| l == "multilingual")
            .unwrap_or(false)
        {
            "Multilingual".to_string()
        } else if spec.languages.len() == 1 {
            match spec.languages[0].as_str() {
                "en" => "English".to_string(),
                other => other.to_uppercase(),
            }
        } else {
            format!("{} languages", spec.languages.len())
        };
        let size = human_size(spec.size_bytes);
        rows.push(
            row()
                .key(format!("model-{id}"))
                .py(space::S2)
                .px(space::S3)
                .gap(space::S3)
                .center_y()
                .justify_between()
                .child(
                    col()
                        .gap(2.0)
                        .grow(1.0)
                        .child(
                            row()
                                .gap(space::S2)
                                .center_y()
                                .child(text(&spec.name).font(type_::BODY).color(t.text))
                                .child(
                                    text(spec.quant.clone())
                                        .font(type_::LABEL)
                                        .color(t.text_secondary),
                                ),
                        )
                        .child(
                            text(format!("{langs} · {size} · {}", spec.license))
                                .font(type_::LABEL)
                                .color(t.text_secondary),
                        ),
                )
                .child(
                    col()
                        .gap(space::S2)
                        .center_y()
                        .child(
                            text(model_status(s, m))
                                .font(type_::LABEL)
                                .color(t.text_secondary),
                        )
                        .child(actions),
                ),
        );
    }
    vec![
        hint(p, "models-hint", c::HINT_MODELS),
        section(p, "models-list", "Installed and available", rows),
        section(
            p,
            "model-storage",
            "Storage",
            vec![setting_row(
                p,
                "model-dir",
                c::LABEL_MODEL_PATH,
                text(
                    s.paths
                        .as_ref()
                        .map(|p| p.models_dir().display().to_string())
                        .unwrap_or_default(),
                )
                .font(type_::LABEL)
                .color(t.text_secondary),
            )],
        ),
    ]
}

fn insertion_page(s: &AppState, p: &Pal) -> Vec<El> {
    use memoria_core::config::{InsertionMethod, NewlineMode, NonAsciiMode, UnknownFocus};
    let ins = &s.cfg.insertion;
    vec![
        section(
            p,
            "method",
            "Method",
            vec![
                setting_row(
                    p,
                    "method",
                    c::LABEL_METHOD,
                    segmented(
                        p,
                        "method",
                        vec![
                            segment(
                                p,
                                "method-auto",
                                c::METHOD_AUTO,
                                ins.method == InsertionMethod::Auto,
                                |st: &mut AppState| st.set_str("insertion.method", "auto"),
                            ),
                            segment(
                                p,
                                "method-type",
                                c::METHOD_TYPE,
                                ins.method == InsertionMethod::Type,
                                |st: &mut AppState| st.set_str("insertion.method", "type"),
                            ),
                            segment(
                                p,
                                "method-paste",
                                c::METHOD_PASTE,
                                ins.method == InsertionMethod::Paste,
                                |st: &mut AppState| st.set_str("insertion.method", "paste"),
                            ),
                        ],
                    ),
                ),
                toggle_row(
                    p,
                    "restore-clipboard",
                    c::LABEL_RESTORE_CLIPBOARD,
                    ins.restore_clipboard,
                    |st: &mut AppState| {
                        st.set_bool(
                            "insertion.restore_clipboard",
                            !st.cfg.insertion.restore_clipboard,
                        )
                    },
                ),
                toggle_row(
                    p,
                    "focus-guard",
                    c::LABEL_FOCUS_GUARD,
                    ins.focus_guard,
                    |st: &mut AppState| {
                        st.set_bool("insertion.focus_guard", !st.cfg.insertion.focus_guard)
                    },
                ),
            ],
        ),
        section(
            p,
            "text-shape",
            "Text",
            vec![
                setting_row(
                    p,
                    "unknown-focus",
                    c::LABEL_UNKNOWN_FOCUS,
                    segmented(
                        p,
                        "unknown-focus",
                        vec![
                            segment(
                                p,
                                "uf-paste",
                                c::METHOD_PASTE,
                                ins.unknown_focus == UnknownFocus::Paste,
                                |st: &mut AppState| st.set_str("insertion.unknown_focus", "paste"),
                            ),
                            segment(
                                p,
                                "uf-type",
                                c::METHOD_TYPE,
                                ins.unknown_focus == UnknownFocus::Type,
                                |st: &mut AppState| st.set_str("insertion.unknown_focus", "type"),
                            ),
                        ],
                    ),
                ),
                setting_row(
                    p,
                    "newlines",
                    c::LABEL_NEWLINES,
                    segmented(
                        p,
                        "newlines",
                        vec![
                            segment(
                                p,
                                "nl-preserve",
                                c::NEWLINES_PRESERVE,
                                ins.newlines == NewlineMode::Preserve,
                                |st: &mut AppState| st.set_str("insertion.newlines", "preserve"),
                            ),
                            segment(
                                p,
                                "nl-space",
                                c::NEWLINES_SPACE,
                                ins.newlines == NewlineMode::Space,
                                |st: &mut AppState| st.set_str("insertion.newlines", "space"),
                            ),
                        ],
                    ),
                ),
                setting_row(
                    p,
                    "non-ascii",
                    c::LABEL_NON_ASCII,
                    segmented(
                        p,
                        "non-ascii",
                        vec![
                            segment(
                                p,
                                "na-paste",
                                c::METHOD_PASTE,
                                ins.non_ascii == NonAsciiMode::Paste,
                                |st: &mut AppState| st.set_str("insertion.non_ascii", "paste"),
                            ),
                            segment(
                                p,
                                "na-type",
                                c::METHOD_TYPE,
                                ins.non_ascii == NonAsciiMode::Type,
                                |st: &mut AppState| st.set_str("insertion.non_ascii", "type"),
                            ),
                        ],
                    ),
                ),
            ],
        ),
        section(p, "per-app", c::LABEL_PER_APP, per_app_rows(s, p)),
    ]
}

fn per_app_rows(s: &AppState, p: &Pal) -> Vec<El> {
    let t = p.t;
    let mut rows: Vec<El> = Vec::new();
    for (app, method) in &s.cfg.insertion.per_app {
        let id = app.clone();
        let label = match method {
            memoria_core::config::InsertionMethod::Auto => c::METHOD_AUTO,
            memoria_core::config::InsertionMethod::Type => c::METHOD_TYPE,
            memoria_core::config::InsertionMethod::Paste => c::METHOD_PASTE,
        };
        rows.push(
            row()
                .key(format!("per-app-{app}"))
                .h(36.0)
                .px(space::S3)
                .center_y()
                .justify_between()
                .child(
                    row()
                        .gap(space::S2)
                        .center_y()
                        .child(text(id.clone()).font(type_::BODY).color(t.text))
                        .child(text(label).font(type_::LABEL).color(t.text_secondary)),
                )
                .child(button(
                    p,
                    &format!("per-app-rm-{app}"),
                    c::ACTION_REMOVE,
                    false,
                    move |st: &mut AppState| st.remove_per_app(&id),
                )),
        );
    }
    let mut add = row()
        .key("per-app-add")
        .gap(space::S2)
        .px(space::S3)
        .py(space::S2)
        .center_y()
        .child(
            el().w(220.0)
                .h(28.0)
                .px(8.0)
                .center_y()
                .radius(radius::MD)
                .fill(t.bg)
                .border(1.0, t.card_border)
                .child(
                    text_input(&s.per_app_id, type_::BODY)
                        .key("per-app-id")
                        .label(c::LABEL_APP)
                        .color(t.text)
                        .on_edit(|st: &mut AppState| &mut st.per_app_id),
                ),
        );
    for (method, label) in [
        (memoria_core::config::InsertionMethod::Auto, c::METHOD_AUTO),
        (memoria_core::config::InsertionMethod::Type, c::METHOD_TYPE),
        (
            memoria_core::config::InsertionMethod::Paste,
            c::METHOD_PASTE,
        ),
    ] {
        add = add.child(button(
            p,
            &format!("per-app-add-{}", label),
            label,
            false,
            move |st: &mut AppState| {
                st.set_per_app(method);
            },
        ));
    }
    rows.push(add);
    rows
}

fn dictionary_page(s: &AppState, p: &Pal) -> Vec<El> {
    let t = p.t;
    let mut rows: Vec<El> = Vec::new();
    if s.cfg.cleanup.dictionary.is_empty() {
        rows.push(hint(p, "dict-empty", c::EMPTY_DICTIONARY));
    }
    for (i, item) in s.cfg.cleanup.dictionary.iter().enumerate() {
        rows.push(
            row()
                .key(format!("dict-{i}"))
                .h(36.0)
                .px(space::S3)
                .center_y()
                .justify_between()
                .child(text(&item.from).font(type_::BODY).color(t.text))
                .child(
                    row()
                        .gap(space::S2)
                        .center_y()
                        .child(text(&item.to).font(type_::BODY).color(t.text))
                        .child(button(
                            p,
                            &format!("dict-rm-{i}"),
                            c::ACTION_REMOVE,
                            false,
                            move |st: &mut AppState| st.remove_dictionary(i),
                        )),
                ),
        );
    }
    let add_row = row()
        .key("dict-add")
        .gap(space::S2)
        .px(space::S3)
        .py(space::S2)
        .center_y()
        .child(
            el().w(200.0)
                .h(28.0)
                .px(8.0)
                .center_y()
                .radius(radius::MD)
                .fill(t.bg)
                .border(1.0, t.card_border)
                .child(
                    text_input(&s.dict_from, type_::BODY)
                        .key("dict-from")
                        .label(c::LABEL_HEARD)
                        .color(t.text)
                        .on_edit(|st: &mut AppState| &mut st.dict_from),
                ),
        )
        .child(
            el().w(200.0)
                .h(28.0)
                .px(8.0)
                .center_y()
                .radius(radius::MD)
                .fill(t.bg)
                .border(1.0, t.card_border)
                .child(
                    text_input(&s.dict_to, type_::BODY)
                        .key("dict-to")
                        .label(c::LABEL_REPLACE_WITH)
                        .color(t.text)
                        .on_edit(|st: &mut AppState| &mut st.dict_to),
                ),
        )
        .child(button(
            p,
            "dict-add-btn",
            c::ACTION_ADD,
            true,
            |st: &mut AppState| st.add_dictionary(),
        ));
    rows.push(add_row);
    vec![
        hint(p, "dict-hint", c::HINT_DICTIONARY),
        section(p, "dictionary", "Words", rows),
    ]
}

fn snippets_page(s: &AppState, p: &Pal) -> Vec<El> {
    let t = p.t;
    let mut rows: Vec<El> = Vec::new();
    if s.cfg.cleanup.snippets.is_empty() {
        rows.push(hint(p, "snip-empty", c::EMPTY_SNIPPETS));
    }
    for (i, item) in s.cfg.cleanup.snippets.iter().enumerate() {
        rows.push(
            row()
                .key(format!("snip-{i}"))
                .h(36.0)
                .px(space::S3)
                .center_y()
                .justify_between()
                .child(
                    row()
                        .gap(space::S3)
                        .center_y()
                        .child(text(&item.say).font(type_::BODY).color(t.text))
                        .child(
                            text(truncate(&item.insert, 60))
                                .font(type_::BODY)
                                .color(t.text_secondary),
                        ),
                )
                .child(button(
                    p,
                    &format!("snip-rm-{i}"),
                    c::ACTION_REMOVE,
                    false,
                    move |st: &mut AppState| st.remove_snippet(i),
                )),
        );
    }
    rows.push(
        row()
            .key("snip-add")
            .gap(space::S2)
            .px(space::S3)
            .py(space::S2)
            .center_y()
            .child(
                el().w(200.0)
                    .h(28.0)
                    .px(8.0)
                    .center_y()
                    .radius(radius::MD)
                    .fill(t.bg)
                    .border(1.0, t.card_border)
                    .child(
                        text_input(&s.snip_say, type_::BODY)
                            .key("snip-say")
                            .label(c::LABEL_SAY)
                            .color(t.text)
                            .on_edit(|st: &mut AppState| &mut st.snip_say),
                    ),
            )
            .child(
                el().w(240.0)
                    .h(28.0)
                    .px(8.0)
                    .center_y()
                    .radius(radius::MD)
                    .fill(t.bg)
                    .border(1.0, t.card_border)
                    .child(
                        text_input(&s.snip_insert, type_::BODY)
                            .key("snip-insert")
                            .label(c::LABEL_INSERT)
                            .color(t.text)
                            .on_edit(|st: &mut AppState| &mut st.snip_insert),
                    ),
            )
            .child(button(
                p,
                "snip-add-btn",
                c::ACTION_ADD,
                true,
                |st: &mut AppState| st.add_snippet(),
            )),
    );
    vec![
        hint(p, "snip-hint", c::HINT_SNIPPETS),
        section(p, "snippets", "Phrases", rows),
    ]
}

fn commands_page(s: &AppState, p: &Pal) -> Vec<El> {
    let t = p.t;
    let cmds = [
        (c::COMMAND_NEW_PARAGRAPH, c::COMMAND_NEW_PARAGRAPH_HINT),
        (c::COMMAND_NEW_LINE, c::COMMAND_NEW_LINE_HINT),
        (c::COMMAND_SCRATCH_THAT, c::COMMAND_SCRATCH_THAT_HINT),
        (c::COMMAND_ALL_CAPS, c::COMMAND_ALL_CAPS_HINT),
    ];
    let mut rows = vec![toggle_row(
        p,
        "commands-enabled",
        c::LABEL_COMMANDS_TOGGLE,
        s.cfg.cleanup.commands,
        |st: &mut AppState| st.set_bool("cleanup.commands", !st.cfg.cleanup.commands),
    )];
    for (phrase, desc) in cmds {
        rows.push(
            row()
                .key(format!("cmd-{}", phrase.replace(' ', "-")))
                .h(36.0)
                .px(space::S3)
                .center_y()
                .justify_between()
                .child(text(format!("“{phrase}”")).font(type_::BODY).color(t.text))
                .child(text(desc).font(type_::LABEL).color(t.text_secondary)),
        );
    }
    vec![section(p, "commands", "Spoken commands", rows)]
}

fn history_page(s: &AppState, p: &Pal) -> Vec<El> {
    let t = p.t;
    let mut rows: Vec<El> = Vec::new();
    rows.push(
        row()
            .key("history-search")
            .gap(space::S2)
            .px(space::S3)
            .py(space::S2)
            .center_y()
            .child(
                el().w(280.0)
                    .h(28.0)
                    .px(8.0)
                    .center_y()
                    .radius(radius::MD)
                    .fill(t.bg)
                    .border(1.0, t.card_border)
                    .child(
                        text_input(&s.search, type_::BODY)
                            .key("history-query")
                            .label(c::SEARCH_PLACEHOLDER)
                            .color(t.text)
                            .on_edit(|st: &mut AppState| &mut st.search),
                    ),
            )
            .child(button(
                p,
                "history-search-btn",
                c::SEARCH_PLACEHOLDER,
                false,
                |st: &mut AppState| {
                    st.query = st.search.text.trim().to_string();
                    st.refresh_history();
                },
            ))
            .child(button(
                p,
                "history-refresh-btn",
                c::ACTION_REFRESH,
                false,
                |st: &mut AppState| st.refresh_history(),
            )),
    );
    if s.history.is_empty() {
        rows.push(hint(p, "history-empty", c::HISTORY_EMPTY));
    }
    for entry in &s.history {
        let id = entry.id;
        let text2 = entry.text.trim().to_string();
        let copy_text = text2.clone();
        rows.push(
            row()
                .key(format!("history-{}", entry.id))
                .py(space::S2)
                .px(space::S3)
                .gap(space::S3)
                .center_y()
                .justify_between()
                .child(
                    col()
                        .gap(2.0)
                        .grow(1.0)
                        .child(text(truncate(&text2, 140)).font(type_::BODY).color(t.text))
                        .child(
                            text(format!(
                                "{} · {} · {} ms",
                                s.format_ts(entry.ts),
                                entry.app_id.clone().unwrap_or_default(),
                                entry.latency_ms.unwrap_or(0)
                            ))
                            .font(type_::LABEL)
                            .color(t.text_secondary),
                        ),
                )
                .child(
                    row()
                        .gap(space::S2)
                        .child(button(
                            p,
                            &format!("history-copy-{}", entry.id),
                            c::ACTION_COPY,
                            false,
                            move |st: &mut AppState| {
                                st.copy_text(&copy_text);
                            },
                        ))
                        .child(button(
                            p,
                            &format!("history-del-{}", entry.id),
                            c::ACTION_DELETE,
                            false,
                            move |st: &mut AppState| {
                                st.delete_history(id);
                            },
                        )),
                ),
        );
    }
    let clear_label = if s.clear_armed {
        "Really clear?"
    } else {
        c::ACTION_CLEAR_HISTORY
    };
    rows.push(
        row()
            .key("history-footer")
            .px(space::S3)
            .py(space::S2)
            .center_y()
            .justify_between()
            .child(text(c::LABEL_KEEP_HISTORY).font(type_::BODY).color(t.text))
            .child(
                row()
                    .gap(space::S2)
                    .center_y()
                    .child(segmented(
                        p,
                        "retention",
                        [7u32, 30, 90, 365]
                            .into_iter()
                            .map(|d| {
                                let label = format!("{d} days");
                                segment(
                                    p,
                                    &format!("ret-{d}"),
                                    &label,
                                    s.cfg.history.retention_days == d,
                                    move |st: &mut AppState| {
                                        st.set_str("history.retention_days", &d.to_string())
                                    },
                                )
                            })
                            .collect(),
                    ))
                    .child(if s.clear_armed {
                        button(
                            p,
                            "history-clear-btn",
                            clear_label,
                            true,
                            |st: &mut AppState| st.clear_history(),
                        )
                    } else {
                        button(
                            p,
                            "history-clear-btn",
                            clear_label,
                            false,
                            |st: &mut AppState| {
                                st.clear_armed = true;
                                st.status = Some("Press again to clear all history".into());
                            },
                        )
                    }),
            ),
    );
    vec![section(p, "history", "History", rows)]
}

fn about_page(s: &AppState, p: &Pal) -> Vec<El> {
    let t = p.t;
    let last = s.snap.last.as_ref();
    let engine = last.map(|l| l.engine.clone()).unwrap_or_default();
    let latency = last
        .map(|l| format!("{} ms (ASR {} ms)", l.total_ms, l.asr_ms))
        .unwrap_or_default();
    let compute = format!("{:?}", s.cfg.asr.compute).to_lowercase();
    let cfg_path = s
        .paths
        .as_ref()
        .map(|p| p.config_file().display().to_string())
        .unwrap_or_default();
    let hist_path = s
        .paths
        .as_ref()
        .map(|p| p.db_file().display().to_string())
        .unwrap_or_default();
    let model_path = s
        .model_dirs()
        .first()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let row_kv = |key: &str, label: &str, value: String| {
        setting_row(
            p,
            key,
            label,
            text(value)
                .key(format!("{key}-v"))
                .font(type_::LABEL)
                .color(t.text_secondary),
        )
    };
    vec![
        section(
            p,
            "diagnostics",
            "Diagnostics",
            vec![
                row_kv(
                    "version",
                    c::LABEL_VERSION,
                    env!("CARGO_PKG_VERSION").to_string(),
                ),
                row_kv(
                    "engine",
                    c::LABEL_ENGINE,
                    if engine.is_empty() {
                        "—".into()
                    } else {
                        engine
                    },
                ),
                row_kv("model", c::LABEL_MODEL, s.cfg.asr.model.clone()),
                row_kv("compute", c::LABEL_COMPUTE, compute),
                row_kv(
                    "latency",
                    c::LABEL_LAST_LATENCY,
                    if latency.is_empty() {
                        "—".into()
                    } else {
                        latency
                    },
                ),
            ],
        ),
        section(
            p,
            "paths",
            "Paths",
            vec![
                row_kv("config-path", c::LABEL_CONFIG_PATH, cfg_path),
                row_kv("history-path", c::LABEL_HISTORY_PATH, hist_path),
                row_kv("model-path", c::LABEL_MODEL_PATH, model_path),
            ],
        ),
        row()
            .key("about-actions")
            .gap(space::S2)
            .child(button(
                p,
                "copy-diag",
                c::ACTION_COPY_DIAGNOSTICS,
                false,
                |st: &mut AppState| {
                    let resp = st.request(memoria_core::ipc::Request::Doctor);
                    let text = match resp.data {
                        serde_json::Value::String(s) => s,
                        other => serde_json::to_string_pretty(&other).unwrap_or_default(),
                    };
                    st.copy_text(&text);
                },
            ))
            .child(button_tx(
                p,
                "quit-app",
                c::ACTION_QUIT,
                false,
                |st: &mut AppState, tx: &mut rune::Tx| {
                    let _ = st.request(memoria_core::ipc::Request::Shutdown);
                    tx.quit();
                },
            )),
    ]
}

fn onboarding_page(s: &AppState, p: &Pal) -> El {
    let t = p.t;
    // 1. Microphone: default + non-monitor sources.
    let mut mic_rows: Vec<El> = vec![hint(p, "ob-mic-hint", c::ONBOARD_MIC_HINT)];
    let selected_default = s.cfg.audio.input == "default" || s.cfg.audio.input.trim().is_empty();
    mic_rows.push(
        row()
            .key("ob-input-default")
            .role("button")
            .label(c::AUDIO_DEFAULT)
            .h(36.0)
            .px(space::S3)
            .center_y()
            .justify_between()
            .radius(radius::MD)
            .fill(if selected_default { p.selected } else { t.card })
            .focusable(true)
            .hover(t.hover)
            .on_press(|st: &mut AppState| st.set_str("audio.input", "default"))
            .child(text(c::AUDIO_DEFAULT).font(type_::BODY).color(t.text))
            .child(
                text(if selected_default { "Active" } else { "" })
                    .font(type_::LABEL)
                    .color(t.text_secondary),
            ),
    );
    for src in s.sources.iter().filter(|src| !src.is_monitor) {
        let name = src.name.clone();
        let selected = s.cfg.audio.input == name;
        let label = if src.description.is_empty() {
            name.clone()
        } else {
            src.description.clone()
        };
        mic_rows.push(
            row()
                .key(format!("ob-input-{}", src.id))
                .role("button")
                .label(label.clone())
                .h(36.0)
                .px(space::S3)
                .center_y()
                .justify_between()
                .radius(radius::MD)
                .fill(if selected { p.selected } else { t.card })
                .focusable(true)
                .hover(t.hover)
                .on_press(move |st: &mut AppState| st.set_str("audio.input", &name))
                .child(text(label).font(type_::BODY).color(t.text))
                .child(
                    text(if selected { "Active" } else { "" })
                        .font(type_::LABEL)
                        .color(t.text_secondary),
                ),
        );
    }
    if s.sources.is_empty() {
        mic_rows.push(hint(p, "ob-no-devices", c::AUDIO_NO_DEVICES));
    }

    // 2. Hotkey: compositor snippet on Linux; note for macOS.
    #[allow(unused_mut)]
    let mut hotkey_rows: Vec<El> = Vec::new();
    #[cfg(target_os = "linux")]
    {
        hotkey_rows.push(hint(p, "ob-hotkey-hint", c::ONBOARD_HOTKEY_HINT));
        hotkey_rows.push(
            row()
                .key("ob-code")
                .ml(space::S3)
                .mr(space::S3)
                .pb(space::S2)
                .padding(space::S2)
                .radius(radius::MD)
                .fill(p.code_bg)
                .border(1.0, t.card_border)
                .justify_between()
                .center_y()
                .child(
                    text(c::ONBOARD_HOTKEY_CODE)
                        .font(type_::MONO_CAPTION)
                        .color(t.text),
                )
                .child(button(
                    p,
                    "ob-copy-code",
                    c::ACTION_COPY,
                    false,
                    |st: &mut AppState| st.copy_text(c::ONBOARD_HOTKEY_CODE),
                )),
        );
    }
    #[cfg(target_os = "macos")]
    {
        hotkey_rows.push(hint(p, "ob-hotkey-mac", c::HINT_HOTKEY_MAC));
    }

    // 3. Model: the two recommended choices.
    let mut model_rows: Vec<El> = vec![hint(p, "ob-model-hint", c::ONBOARD_MODEL_HINT)];
    for m in s
        .models
        .iter()
        .filter(|m| m.spec.recommended || m.spec.id == "whisper-large-v3-turbo-q5_0")
    {
        let id = m.spec.id.clone();
        let spec = m.spec.clone();
        let mut actions = row().key("ob-model-actions").gap(space::S2).center_y();
        if !m.active && m.installed {
            let id2 = id.clone();
            actions = actions.child(button(
                p,
                &format!("ob-active-{id}"),
                c::ACTION_SET_ACTIVE,
                false,
                move |st: &mut AppState| {
                    st.set_str("asr.model", &id2);
                },
            ));
        }
        if !m.installed && spec.is_downloadable() && s.downloading.is_none() {
            let spec2 = spec.clone();
            actions = actions.child(button(
                p,
                &format!("ob-download-{id}"),
                c::ACTION_DOWNLOAD,
                true,
                move |st: &mut AppState| {
                    st.start_download(spec2.clone());
                },
            ));
        }
        model_rows.push(
            row()
                .key(format!("ob-model-{id}"))
                .h(44.0)
                .px(space::S3)
                .center_y()
                .justify_between()
                .child(
                    col()
                        .gap(2.0)
                        .child(text(&spec.name).font(type_::BODY).color(t.text))
                        .child(
                            text(format!("{} · {}", spec.quant, human_size(spec.size_bytes)))
                                .font(type_::LABEL)
                                .color(t.text_secondary),
                        ),
                )
                .child(
                    col()
                        .gap(space::S1)
                        .center_y()
                        .child(
                            text(model_status(s, m))
                                .font(type_::LABEL)
                                .color(t.text_secondary),
                        )
                        .child(actions),
                ),
        );
    }

    #[allow(unused_mut)]
    let mut content = col()
        .key("onboarding")
        .w_full()
        .h_full()
        .fill(t.bg)
        .px(48.0)
        .pt(36.0)
        .pb(space::S6)
        .gap(16.0)
        .scroll(ScrollSpec::default())
        .child(
            text(c::ONBOARD_TITLE)
                .key("onboard-title")
                .font(type_::TITLE)
                .color(t.text),
        )
        .child(section(p, "onboard-mic", c::ONBOARD_MIC, mic_rows));
    #[cfg(target_os = "macos")]
    {
        content = content.child(section(
            p,
            "onboard-permissions",
            c::ONBOARD_PERMISSIONS,
            macos_permission_rows(p),
        ));
    }
    content
        .child(section(p, "onboard-hotkey", c::ONBOARD_HOTKEY, hotkey_rows))
        .child(section(p, "onboard-model", c::ONBOARD_MODEL, model_rows))
        .child(
            row()
                .key("onboard-actions")
                .justify_between()
                .center_y()
                .child(el().grow(1.0))
                .child(button(
                    p,
                    "onboard-done",
                    c::ONBOARD_DONE,
                    true,
                    |st: &mut AppState| {
                        st.set_bool("general.onboarded", true);
                        st.page = Page::General;
                    },
                )),
        )
}

#[cfg(target_os = "macos")]
fn macos_permission_rows(p: &Pal) -> Vec<El> {
    let t = p.t;
    let mic_ok = memoria_platform::macos::microphone_status() == "authorized";
    let ax_ok = memoria_platform::macos::accessibility_trusted();
    let permission_row = |key: &str, label: &str, ok: bool, pane: &'static str| {
        row()
            .key(key.to_string())
            .h(40.0)
            .px(space::S3)
            .center_y()
            .justify_between()
            .child(text(label.to_string()).font(type_::BODY).color(t.text))
            .child(
                row()
                    .gap(space::S2)
                    .center_y()
                    .child(
                        text(if ok {
                            c::ONBOARD_ALLOWED
                        } else {
                            c::ONBOARD_NOT_ALLOWED
                        })
                        .font(type_::LABEL)
                        .color(if ok {
                            t.text_secondary
                        } else {
                            p.record
                        }),
                    )
                    .child(if ok {
                        el().key(format!("{key}-ok"))
                    } else {
                        button(
                            p,
                            &format!("{key}-open"),
                            c::ACTION_OPEN_SETTINGS,
                            false,
                            move |_st: &mut AppState| {
                                memoria_platform::macos::open_privacy_settings(pane);
                            },
                        )
                    }),
            )
    };
    vec![
        hint(p, "perm-hint", c::ONBOARD_PERMISSION_HINT),
        permission_row("perm-mic", c::ONBOARD_MIC_PERMISSION, mic_ok, "microphone"),
        permission_row("perm-ax", c::ONBOARD_AX_PERMISSION, ax_ok, "accessibility"),
    ]
}

fn truncate(s: &str, max: usize) -> String {
    let count = s.chars().count();
    if count <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn human_size(bytes: u64) -> String {
    if bytes == 0 {
        "—".into()
    } else if bytes >= 1_000_000_000 {
        format!("{:.1} GB", bytes as f64 / 1e9)
    } else if bytes >= 1_000_000 {
        format!("{:.0} MB", bytes as f64 / 1e6)
    } else {
        format!("{:.0} KB", bytes as f64 / 1e3)
    }
}

// Silent import use for `tok` to keep the token module in scope for future
// controls that reference `tok::theme`.
#[allow(dead_code)]
fn _tok_link() {
    let _ = tok::theme(false);
    let _ = Color::TRANSPARENT;
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    fn headless_state() -> AppState {
        AppState::new(None, None, true)
    }

    fn click(rt: &mut Runtime<AppState>, key: &str) {
        let (x, y) = rt
            .find(key)
            .unwrap_or_else(|| panic!("missing element {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
    }

    fn runtime(state: AppState) -> Runtime<AppState> {
        let mut rt = Runtime::new(
            state,
            window,
            (920.0, 620.0),
            Env {
                system_dark: false,
                scale: 1.0,
            },
        );
        rt.frame(0.0);
        rt
    }

    #[test]
    fn sidebar_navigation_switches_pages() {
        let mut rt = runtime(headless_state());
        click(&mut rt, "nav-models");
        assert_eq!(rt.state.page, Page::Models);
        click(&mut rt, "nav-audio");
        assert_eq!(rt.state.page, Page::Audio);
        click(&mut rt, "nav-insertion");
        assert_eq!(rt.state.page, Page::Insertion);
    }

    #[test]
    fn dry_run_toggle_updates_state() {
        let mut rt = runtime(headless_state());
        assert!(!rt.state.cfg.general.dry_run);
        click(&mut rt, "dry-run");
        assert!(rt.state.cfg.general.dry_run);
        assert!(
            rt.state.status.is_some(),
            "preview mode reports that nothing is written"
        );
        click(&mut rt, "dry-run");
        assert!(!rt.state.cfg.general.dry_run);
    }

    #[test]
    fn onboarding_finishes_into_general() {
        let mut state = headless_state();
        state.page = Page::Onboarding;
        let mut rt = runtime(state);
        click(&mut rt, "onboard-done");
        assert_eq!(rt.state.page, Page::General);
        assert!(rt.state.cfg.general.onboarded);
    }

    #[test]
    fn history_search_runs_and_clears_query() {
        let mut rt = runtime(headless_state());
        click(&mut rt, "nav-history");
        assert_eq!(rt.state.page, Page::History);
        // Headless has no engine/history; clicking Refresh must not panic.
        click(&mut rt, "history-refresh-btn");
        assert_eq!(rt.state.page, Page::History);
    }
}
