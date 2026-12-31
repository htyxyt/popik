use super::*;
use crate::ui::Draft;

pub(super) fn logo(frame: &mut Frame<'_>, rect: Rect) {
    let (x, y) = (rect.x, rect.y);
    frame.rect_clipped(rect, 5.75, color(0x709fc8), rect);
    frame.stroke(
        &[
            Stroke::Circle(x + 15.8, y + 15.75, 7.1),
            Stroke::Line(x + 8.7, y + 15.75, x + 8.7, y + 26.75),
        ],
        3.2,
        color(WHITE),
        rect,
    );
    let mut spark = cpui::Path::new();
    spark
        .move_to(x + 25., y + 3.5)
        .quad_to(x + 26., y + 6., x + 28.5, y + 7.)
        .quad_to(x + 26., y + 8., x + 25., y + 10.5)
        .quad_to(x + 24., y + 8., x + 21.5, y + 7.)
        .quad_to(x + 24., y + 6., x + 25., y + 3.5)
        .close();
    frame.fill_path(&spark, cpui::FillRule::NonZero, color(0xb6f2de), rect);
}

fn caption(ui: &mut View<'_>, s: &str) {
    ui.text(s).text_size(12.5).muted().truncate().w_fill();
}

fn pair(ui: &mut View<'_>, name: &str, hint: &str) {
    ui.column().w_fill().gap(2).children(|ui| {
        ui.text(name).font_semibold().truncate().w_fill();
        if !hint.is_empty() {
            caption(ui, hint);
        }
    });
}

fn switch(ui: &mut View<'_>, ev: &mut Interaction, mut on: bool, label: &str, i: usize) {
    let r = ui.switch(&mut on, "").aria_label(label).response();
    ev.response(r, Target::Toggle(i));
}

fn tab(
    ui: &mut View<'_>,
    ev: &mut Interaction,
    label: &str,
    width: i32,
    selected: bool,
    target: Target,
) {
    let b = ui.button(label).w(width);
    ev.response(
        if selected { b.primary() } else { b.ghost() }.response(),
        target,
    );
}

pub(super) fn settings(ui: &mut View<'_>, u: &Ui, d: &Draft, ev: &mut Interaction) {
    ui.row()
        .w_fill()
        .h_fill()
        .gap(0)
        .bg(color(WHITE))
        .children(|ui| {
            sidebar(ui, d, ev);
            ui.column().h_fill().w_fill().px(28).gap(0).children(|ui| {
                ui.row().h(60).pt(8).w_fill().items_center().children(|ui| {
                    ui.text(TABS[d.page as usize].1.text())
                        .text_size(21)
                        .font_bold();
                    ui.spacer();
                    ev.response(
                        ui.button(Msg::Cancel.text())
                            .ghost()
                            .icon(Icon::Close)
                            .icon_only()
                            .tooltip(Msg::Cancel.text())
                            .response(),
                        Target::Cancel,
                    );
                });
                if let Some(form) = &d.form {
                    command(ui, form, ev);
                } else {
                    ui.key(d.page as u8, |ui| match d.page {
                        Page::Layout => appearance(ui, d, ev),
                        Page::Behavior => behavior(ui, d, ev),
                        _ => collection(ui, u, d, ev),
                    });
                }
                if let Some(err) = d.error {
                    ui.row().w_fill().h(30).items_center().children(|ui| {
                        ui.text(err)
                            .text_color(color(0xb42d38))
                            .text_size(12.5)
                            .w_fill()
                            .truncate();
                    });
                }
                ui.spacer();
                if d.form.is_none() {
                    footer(ui, d, ev);
                }
            });
        });
    if let Some((top, rows)) = d.language_rows() {
        ui.overlay(cpui::Place::At(LANG_X as f32, (top - 4) as f32))
            .w(LANG_W)
            .gap(0)
            .p(4)
            .rounded(9)
            .bg(color(WHITE))
            .border(1, color(0xcbd9e6))
            .children(|ui| {
                for i in rows {
                    let lang = crate::i18n::Language::ALL[i];
                    let (_, r) = ui
                        .row()
                        .w_fill()
                        .h(LANG_ROW)
                        .px(8)
                        .items_center()
                        .rounded(6)
                        .bg(color(if d.language_focus == Some(i) {
                            SOFT
                        } else {
                            WHITE
                        }))
                        .hover(|s| s.bg(color(TINT)))
                        .children_with_response(|ui| {
                            ui.text(lang.native_name()).text_size(13);
                            ui.spacer();
                            if d.data.language == lang {
                                ui.icon(Icon::Check).text_color(color(BLUE));
                            }
                        });
                    ev.response(r, Target::Language(lang));
                }
            });
    }
}

fn sidebar(ui: &mut View<'_>, d: &Draft, ev: &mut Interaction) {
    ui.column()
        .w(188)
        .px(12)
        .h_fill()
        .gap(0)
        .bg(color(0xf5f7fb))
        .children(|ui| {
            ui.row()
                .h(64)
                .pt(8)
                .pl(10)
                .items_center()
                .gap(10)
                .children(|ui| {
                    ui.custom_area(0, 32, 32).revision(1);
                    ui.text("Popik").text_size(21).font_bold();
                });
            let icons = [
                Icon::WindowRestore,
                Icon::Monitor,
                Icon::Keyboard,
                Icon::Terminal,
                Icon::HardDrive,
                Icon::Star,
                Icon::Folders,
            ];
            for ((page, name), icon) in TABS.into_iter().zip(icons) {
                if matches!(page, Page::Layout | Page::Folders) {
                    let general = page == Page::Layout;
                    ui.row()
                        .h(if general { 27 } else { 32 })
                        .pl(12)
                        .items_center()
                        .children(|ui| {
                            ui.text(if general { Msg::General } else { Msg::Storage }.text())
                                .text_size(12)
                                .muted();
                        });
                }
                let on = d.page == page;
                let ink = color(if on { BLUE } else { 0x43516a });
                let (_, r) = ui
                    .row()
                    .h(41)
                    .w_fill()
                    .rounded(9)
                    .pl(13)
                    .gap(13)
                    .items_center()
                    .bg(color(if on { 0xe0eef8 } else { 0xf5f7fb }))
                    .hover(|s| s.bg(color(if on { 0xe0eef8 } else { 0xeef1f6 })))
                    .disabled(d.form.is_some() || d.language_focus.is_some())
                    .children_with_response(|ui| {
                        ui.icon(icon).size(18).text_color(ink);
                        let label = ui.text(name.text()).text_color(ink).w_fill().truncate();
                        if on {
                            label.font_bold();
                        }
                    });
                ev.response(r, Target::Tab(page));
                gap(ui, 2);
            }
            gap(ui, LANG_Y - Page::Managers.y() - 43);
            ui.row()
                .h(LANG_ROW)
                .items_center()
                .w_fill()
                .px(4)
                .children(|ui| {
                    ev.response(
                        ui.button(d.data.language.native_name())
                            .icon(Icon::Globe)
                            .icon_end(Icon::ChevronDown)
                            .outline()
                            .w_fill()
                            .disabled(d.form.is_some())
                            .response(),
                        Target::LanguageMenu,
                    );
                });
            ui.row().pl(10).h(60).items_center().children(|ui| {
                ui.text(format_args!(
                    "{}{}",
                    Msg::Version.text(),
                    env!("CARGO_PKG_VERSION")
                ))
                .text_size(12)
                .muted();
            });
        });
}

fn appearance(ui: &mut View<'_>, d: &Draft, ev: &mut Interaction) {
    for attached in [false, true] {
        if attached {
            gap(ui, 16);
        }
        let section = if attached {
            Msg::Companion
        } else {
            Msg::MainSearch
        };
        ui.row()
            .w_fill()
            .h(45)
            .gap(16)
            .items_center()
            .children(|ui| {
                ui.text(section.text()).text_size(16).font_semibold();
                caption(
                    ui,
                    if attached {
                        Msg::AttachTip
                    } else {
                        Msg::WakeTip
                    }
                    .text(),
                );
                if attached {
                    switch(ui, ev, d.data.companion.enabled, section.text(), 0);
                }
            });
        ui.row().w_fill().h(145).gap(14).children(|ui| {
            for mode in [Mode::Quick, Mode::Files] {
                let mut choice = if attached {
                    d.data.companion.mode
                } else {
                    d.data.mode
                };
                let selected = choice == mode;
                let (name, desc, icon) = match (attached, mode) {
                    (false, Mode::Quick) => (Msg::Quick, Msg::QuickTip, Icon::Search),
                    (false, Mode::Files) => (Msg::List, Msg::ListTip, Icon::List),
                    (true, Mode::Quick) => (Msg::Bottom, Msg::BottomTip, Icon::PanelBottom),
                    (true, Mode::Files) => (Msg::Side, Msg::SideTip, Icon::PanelRight),
                };
                let target = Target::Choice(attached, mode);
                let (_, r) = ui
                    .column()
                    .w_fill()
                    .h_fill()
                    .p(12)
                    .gap(6)
                    .rounded(11)
                    .bg(color(if selected { 0xf6faff } else { WHITE }))
                    .border(1, color(if selected { BLUE } else { LINE }))
                    .hover(|s| s.border(1, color(BLUE)))
                    .children_with_response(|ui| {
                        ui.row()
                            .w_fill()
                            .h(64)
                            .items_center()
                            .justify_center()
                            .rounded(7)
                            .bg(color(if selected { 0xe4f0f9 } else { TINT }))
                            .children(|ui| {
                                ui.icon(icon).size(36).text_color(color(if selected {
                                    BLUE
                                } else {
                                    SUB
                                }));
                            });
                        ev.response(ui.radio(&mut choice, mode, name.text()).response(), target);
                        caption(ui, desc.text());
                    });
                ev.response(r, target);
            }
        });
    }
}

fn behavior(ui: &mut View<'_>, d: &Draft, ev: &mut Interaction) {
    for (i, (name, hint)) in [
        (Msg::Centered, Msg::CenteredHint),
        (Msg::Remember, Msg::RememberHint),
        (Msg::AutoHide, Msg::AutoHideHint),
        (Msg::KeepOpen, Msg::KeepOpenHint),
        (Msg::Pin, Msg::PinHint),
    ]
    .into_iter()
    .enumerate()
    {
        if i == 0 || i == 2 {
            ui.row()
                .h(if i == 0 { 46 } else { 39 })
                .items_center()
                .children(|ui| {
                    ui.text(
                        if i == 0 {
                            Msg::StartPosition
                        } else {
                            Msg::FileBehavior
                        }
                        .text(),
                    )
                    .text_size(16)
                    .font_semibold();
                });
        }
        let mut active = if i < 2 {
            d.data.remember_position == (i == 1)
        } else {
            d.data.file_window == crate::settings::FileWindow::MODES[i - 2]
        };
        let (_, r) = ui
            .row()
            .w_fill()
            .h(56)
            .items_center()
            .px(14)
            .gap(10)
            .rounded(9)
            .bg(color(if active { SOFT } else { WHITE }))
            .border(1, color(if active || d.focus == i { BLUE } else { LINE }))
            .hover(|s| s.border(1, color(BLUE)))
            .children_with_response(|ui| {
                ev.response(
                    ui.radio(&mut active, true, "")
                        .aria_label(name.text())
                        .response(),
                    Target::Behavior(i),
                );
                pair(ui, name.text(), hint.text());
            });
        ev.response(r, Target::Behavior(i));
        gap(ui, 8);
    }
}

fn command(ui: &mut View<'_>, form: &crate::ui::preferences::Form, ev: &mut Interaction) {
    gap(ui, 16);
    ui.text(
        if form.index.is_none() {
            Msg::NewCommand
        } else {
            Msg::EditCommand
        }
        .text(),
    )
    .text_size(16)
    .font_bold();
    gap(ui, 18);
    ui.text(Msg::CommandName.text()).font_semibold();
    // Leave a slot for the same native IME editor used by rename.
    ui.overlay(cpui::Place::At(LEFT as f32, 148.))
        .w(RIGHT - LEFT)
        .h(48)
        .rounded(8)
        .border(1, color(BLUE))
        .children(|_| {});
    gap(ui, 84);
    ui.text(Msg::Program.text()).font_semibold();
    gap(ui, 14);
    ui.row()
        .w_fill()
        .h(46)
        .gap(10)
        .items_center()
        .children(|ui| {
            ui.row()
                .w_fill()
                .h_fill()
                .items_center()
                .px(12)
                .rounded(8)
                .bg(color(TINT))
                .children(|ui| {
                    ui.text(form.path.to_string_lossy()).truncate().w_fill();
                });
            ev.response(
                ui.button(Msg::Browse.text()).outline().w(108).response(),
                Target::Browse,
            );
        });
    gap(ui, 38);
    ui.row()
        .h(44)
        .w_fill()
        .items_center()
        .gap(10)
        .children(|ui| {
            ui.spacer();
            ev.response(
                ui.button(Msg::Back.text()).outline().w(96).response(),
                Target::Back,
            );
            ev.response(
                ui.button(Msg::Confirm.text()).primary().w(102).response(),
                Target::Confirm,
            );
        });
    gap(ui, 18);
    caption(ui, Msg::ConfirmTip.text());
}

fn collection(ui: &mut View<'_>, u: &Ui, d: &Draft, ev: &mut Interaction) {
    let (top, row, h) = d.viewport();
    if d.page == Page::Folders {
        index_header(ui, u, d, ev);
    } else {
        ui.row()
            .w_fill()
            .h(top - 60)
            .pb(if d.page == Page::Managers { 6 } else { 14 })
            .gap(6)
            .items_center()
            .children(|ui| match d.page {
                Page::Favorites => {
                    for (files, msg) in [(false, Msg::Folders), (true, Msg::Files)] {
                        let count = d
                            .data
                            .favorites
                            .iter()
                            .filter(|f| f.folder != files)
                            .count();
                        tab(
                            ui,
                            ev,
                            &format!("{}  {count}", msg.text()),
                            100,
                            d.favorite_files == files,
                            Target::FavoriteFiles(files),
                        );
                    }
                    ui.spacer();
                    ui.text(Msg::ShowWindows.text()).text_size(13).muted();
                    switch(ui, ev, d.data.show_windows, Msg::ShowWindows.text(), 0);
                }
                Page::Keys => caption(ui, Msg::KeyTip.text()),
                Page::Commands => caption(ui, Msg::CommandTip.text()),
                Page::Managers => caption(
                    ui,
                    if u.paused {
                        Msg::Paused
                    } else {
                        Msg::ManagerTip
                    }
                    .text(),
                ),
                _ => unreachable!(),
            });
    }
    let n = d.count();
    if n == 0 {
        let (title, hint) = match d.page {
            Page::Folders if d.priority => (Msg::EmptyPriority, None),
            Page::Folders if d.excluding => (Msg::EmptyExclude, Some(Msg::ExclusionTip)),
            Page::Folders => (Msg::EmptyIndex, Some(Msg::AddFolderTip)),
            Page::Commands => (Msg::CommandEmpty, None),
            _ => (Msg::StarEmpty, None),
        };
        ui.column()
            .w_fill()
            .h(h)
            .items_center()
            .justify_center()
            .gap(8)
            .children(|ui| {
                ui.text(title.text()).font_semibold();
                if let Some(t) = hint {
                    ui.text(t.text()).muted();
                }
            });
    } else {
        ui.key((d.priority, d.excluding, d.favorite_files), |ui| {
            let list = ui
                .list(n)
                .w(cpui::Sizing::FILL)
                .h(h)
                .row_height(row)
                .scrollbar(cpui::Scrollbar::Auto)
                .show(|ui, i| {
                    ui.row().h(row).w_fill().pr(11).pb(5).children(|ui| {
                        entry(ui, u, d, ev, i);
                    });
                });
            if ev.scroll_drag {
                ev.offset = Some(ui.scroll_offset(&list).round() as usize);
            } else {
                ui.set_scroll_offset(&list, d.scroll_y);
            }
        });
    }
    if d.page == Page::Folders && d.error.is_none() {
        let saved = u.shared.read().unwrap();
        let hint = if d.priority {
            Msg::PriorityHint
        } else if !d.data.same_index(&saved) {
            Msg::ScopeSave
        } else if d.data.search_min_bytes != saved.search_min_bytes || ev.minimum_hover {
            Msg::MinimumHint
        } else if d.excluding {
            Msg::ExcludeTip
        } else {
            Msg::PlanTip
        };
        gap(ui, 5);
        caption(ui, hint.text());
    }
}

fn entry(ui: &mut View<'_>, u: &Ui, d: &Draft, ev: &mut Interaction, i: usize) {
    let row_action = match d.page {
        Page::Managers => Some(Target::Toggle(i)),
        Page::Keys => Some(Target::Record(i)),
        Page::Commands => Some(Target::Edit(i)),
        Page::Folders if i < d.fixed() => Some(Target::Toggle(i)),
        Page::Folders if d.priority => Some(Target::Schedule(i)),
        _ => None,
    };
    let (_, r) = ui
        .row()
        .w_fill()
        .h_fill()
        .px(12)
        .gap(8)
        .items_center()
        .rounded(8)
        .bg(color(if d.recording == Some(i) {
            SOFT
        } else {
            0xf7f9fc
        }))
        .border(1, color(if d.focus == i { 0x9ebcdb } else { 0xf7f9fc }))
        .hover(|s| s.bg(color(SOFT)))
        .children_with_response(|ui| {
            match d.page {
                Page::Managers => {
                    let a = &crate::providers::ADAPTERS[i];
                    let name = if i == 0 { Msg::Explorer.text() } else { a.name };
                    pair(ui, name, a.hint.text());
                    switch(ui, ev, d.data.managers.enabled(i), name, i);
                    return;
                }
                Page::Keys => {
                    pair(
                        ui,
                        keys::LABELS[i].text(),
                        if i == 0 { Msg::Global } else { Msg::InSearch }.text(),
                    );
                    let key = d.data.keys.bindings[i].label();
                    ev.response(
                        ui.button(if d.recording == Some(i) {
                            Msg::Record.text()
                        } else {
                            &key
                        })
                        .outline()
                        .w(213)
                        .response(),
                        Target::Record(i),
                    );
                    return;
                }
                Page::Commands => {
                    let cmd = &d.data.commands.0[i];
                    pair(ui, &cmd.keyword, &cmd.path.to_string_lossy());
                    ev.response(
                        ui.button(Msg::Edit.text()).small().ghost().response(),
                        Target::Edit(i),
                    );
                }
                Page::Favorites => {
                    let path = &d.favorites().nth(i).unwrap().1.path;
                    pair(
                        ui,
                        &path
                            .file_name()
                            .unwrap_or(path.as_os_str())
                            .to_string_lossy(),
                        &path.to_string_lossy(),
                    );
                }
                Page::Folders if d.priority => {
                    use crate::search::priority::Level;
                    let rule = &d.data.priorities.0[i];
                    let name = rule
                        .path
                        .rsplit('\\')
                        .find(|s| !s.is_empty())
                        .unwrap_or(&rule.path);
                    let c = if !rule.enabled {
                        SUB
                    } else {
                        match rule.level {
                            Level::High => 0x118265,
                            Level::Normal => BLUE,
                            Level::Low => SUB,
                            Level::Hide => 0xb55343,
                        }
                    };
                    ui.row().w(8).h(8).rounded(4).bg(color(c)).children(|_| {});
                    pair(ui, name, if name == rule.path { "" } else { &rule.path });
                    let mut level = rule.level;
                    let values = Level::ALL.map(|v| (v, v.label()));
                    let r = ui.select(&mut level, &values).small().w(110).response();
                    ev.select(ui, r, Target::Level(i, level));
                    switch(ui, ev, rule.enabled, name, i);
                }
                Page::Folders => {
                    let path = d.index_path(i);
                    let fixed = i < d.fixed();
                    let active = !fixed || !d.data.disabled_roots.iter().any(|p| p == path);
                    ui.icon(Icon::Folder)
                        .size(20)
                        .text_color(color(if active && !d.excluding {
                            0xe0a023
                        } else {
                            SUB
                        }));
                    let name = path
                        .file_name()
                        .unwrap_or(path.as_os_str())
                        .to_string_lossy();
                    pair(ui, &name, &path.to_string_lossy());
                    if !d.excluding {
                        let plan = d.data.plan(path);
                        let label = if plan == crate::settings::Plan::Auto
                            && u.index.manual.contains(path)
                        {
                            Msg::ManualFallback.text().to_owned()
                        } else {
                            plan.label()
                        };
                        ev.response(
                            ui.button(label)
                                .icon_end(Icon::ChevronDown)
                                .small()
                                .outline()
                                .w(171)
                                .response(),
                            Target::Schedule(i),
                        );
                    }
                    if fixed {
                        switch(ui, ev, active, &name, i);
                        return;
                    }
                }
                _ => unreachable!(),
            }
            ev.response(
                ui.button(Msg::Remove.text()).small().ghost().response(),
                Target::Remove(i),
            );
        });
    if let Some(t) = row_action {
        ev.response(r, t);
    }
}

impl Interaction {
    fn select(&mut self, ui: &View<'_>, r: Response, t: Target) {
        self.hand |= r.hovered();
        if r.pressed() && ui.input().pressed {
            self.select_open = (self.previous_select != Some(r.id())).then_some(r.id());
        }
        if r.changed() {
            self.action = Some(t);
            self.select_open = None;
        }
    }
}

fn index_header(ui: &mut View<'_>, u: &Ui, d: &Draft, ev: &mut Interaction) {
    use crate::search::CacheState;
    let (c, label) = match u.index.state {
        CacheState::Checking => (BLUE, Msg::Checking),
        CacheState::Expanding => (BLUE, Msg::Expanding),
        CacheState::Building => (BLUE, Msg::Building),
        CacheState::Saving => (BLUE, Msg::SavingIndex),
        CacheState::Unavailable => (0xcc7827, Msg::CacheError),
        _ if u.partial => (0xcc7827, Msg::Partial),
        CacheState::Restored => (0x15906c, Msg::Restored),
        CacheState::Saved => (0x15906c, Msg::Ready),
    };
    ui.row()
        .w_fill()
        .h(49)
        .items_center()
        .px(12)
        .gap(10)
        .rounded(9)
        .bg(color(TINT))
        .children(|ui| {
            ui.row().w(8).h(8).rounded(4).bg(color(c)).children(|_| {});
            let count = u.count.to_string();
            let mut grouped = String::new();
            for (i, c) in count.chars().enumerate() {
                if i > 0 && (count.len() - i).is_multiple_of(3) {
                    grouped.push(',');
                }
                grouped.push(c);
            }
            ui.text(msg_format!(Items, grouped)).font_semibold();
            caption(ui, label.text());
            ev.response(
                ui.button(if u.busy { Msg::Working } else { Msg::Rebuild }.text())
                    .w(120)
                    .outline()
                    .disabled(u.busy)
                    .response(),
                Target::Reindex,
            );
        });
    ui.row()
        .w_fill()
        .h(54)
        .items_center()
        .gap(6)
        .children(|ui| {
            for (ex, title, n) in [
                (false, Msg::Included, d.sources.len() + d.data.folders.len()),
                (true, Msg::Excluded, d.data.excluded.len()),
            ] {
                tab(
                    ui,
                    ev,
                    &format!("{}  {n}", title.text()),
                    125,
                    !d.priority && d.excluding == ex,
                    Target::Excluded(ex),
                );
            }
            tab(
                ui,
                ev,
                Msg::Priorities.text(),
                113,
                d.priority,
                Target::Priorities,
            );
            ui.spacer();
            ui.text(Msg::SearchMinimum.text()).muted().text_size(12.5);
            let mut min = d.data.search_min_bytes;
            let mut opts = [
                0, 1, 512, 1024, 2048, 4096, 10240, 32768, 102400, 512000, 1048576,
            ]
            .map(|n| (n, crate::ui::preferences::minimum_label(n)))
            .to_vec();
            if !opts.iter().any(|(n, _)| *n == min) {
                opts.push((min, d.minimum_label()));
            }
            let r = ui.select(&mut min, &opts).w(113).small().response();
            ev.minimum_hover = r.hovered();
            ev.select(ui, r, Target::Minimum(min));
        });
}

fn footer(ui: &mut View<'_>, d: &Draft, ev: &mut Interaction) {
    ui.row().w_fill().h(1).bg(color(LINE)).children(|_| {});
    ui.row()
        .w_fill()
        .h(68)
        .gap(8)
        .items_center()
        .children(|ui| {
            if d.page.collection() {
                let add = match d.page {
                    Page::Commands => Msg::PlusCommand,
                    Page::Folders if d.excluding => Msg::PlusExclude,
                    Page::Folders => Msg::PlusFolder,
                    _ if d.favorite_files => Msg::PlusFile,
                    _ => Msg::PlusStar,
                };
                ev.response(
                    ui.button(add.text()).outline().w(139).response(),
                    Target::Add,
                );
            }
            if d.page == Page::Folders && d.priority {
                ev.response(
                    ui.button(Msg::RuleFile.text()).outline().w(108).response(),
                    Target::RuleFile,
                );
            }
            if d.page == Page::Keys || d.page == Page::Folders && d.priority {
                ev.response(
                    ui.button(Msg::Restore.text())
                        .outline()
                        .w(if d.page == Page::Keys { 142 } else { 94 })
                        .response(),
                    Target::Reset,
                );
            }
            ui.spacer();
            ev.response(
                ui.button(Msg::Cancel.text()).outline().w(90).response(),
                Target::Cancel,
            );
            ev.response(
                ui.button(Msg::Save.text()).primary().w(92).response(),
                Target::Done,
            );
        });
}
