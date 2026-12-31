use super::*;

pub(super) fn command(
    ui: &mut View<'_>,
    frame: SettingsFrame,
    form: &crate::ui::preferences::Form,
    ev: &mut Interaction,
) {
    ui.row()
        .h(EDIT_Y - HEADER)
        .w_fill()
        .items_center()
        .gap(12)
        .children(|ui| {
            section(ui, Msg::CommandName, Msg::NameHint);
        });
    // The shared native EDIT handles the name, selection and IME.
    ui.row()
        .w_fill()
        .h(48)
        .rounded(8)
        .border(1, color(BLUE))
        .children(|_| {});
    gap(ui, frame.fit(12, 24));
    ui.row()
        .h(44)
        .w_fill()
        .gap(12)
        .items_center()
        .children(|ui| {
            section(ui, Msg::Program, Msg::AppHint);
        });
    let full = form.path.to_string_lossy();
    let (_, label) = ui
        .row()
        .w_fill()
        .h(58)
        .items_center()
        .px(14)
        .gap(10)
        .rounded(8)
        .bg(color(TINT))
        .children_with_response(|ui| {
            ui.icon(Icon::Terminal).size(19).text_color(color(BLUE));
            if full.is_empty() {
                caption(ui, Msg::NoApp.text());
            } else {
                let name = form.path.file_name().unwrap_or_default().to_string_lossy();
                pair(ui, &name, &full);
            }
        });
    if !full.is_empty() {
        ui.tooltip(&label, &full);
    }
    gap(ui, 10);
    ui.row()
        .h(42)
        .w_fill()
        .items_center()
        .gap(10)
        .children(|ui| {
            ev.response(
                ui.button(Msg::Browse.text())
                    .icon(Icon::FolderOpen)
                    .outline()
                    .w(139)
                    .response(),
                Target::Browse,
            );
            aim(ui, ev);
        });
    gap(ui, frame.fit(18, 38));
    ui.row()
        .h(46)
        .w_fill()
        .gap(10)
        .items_center()
        .children(|ui| {
            caption(ui, Msg::ConfirmTip.text());
            ev.response(
                ui.button(Msg::Back.text()).outline().w(96).response(),
                Target::Back,
            );
            ev.response(
                ui.button(Msg::Confirm.text()).primary().w(102).response(),
                Target::Confirm,
            );
        });
}

fn tools(ui: &mut View<'_>, ev: &mut Interaction) {
    ui.row()
        .w_fill()
        .h(INDEX_TOP - HEADER)
        .pb(12)
        .gap(10)
        .items_center()
        .children(|ui| {
            ui.text(Msg::ToolTemplates.text())
                .font_semibold()
                .text_size(14)
                .text_color(color(SUB));
            for (i, &(name, word, file)) in crate::launcher::tools().iter().enumerate() {
                ev.response(
                    ui.button(name.text())
                        .outline()
                        .w_fill()
                        .tooltip(format!("{word}   ·   {file}"))
                        .response(),
                    Target::Template(i),
                );
            }
        });
}

pub(super) fn heading(ui: &mut View<'_>, u: &Ui, d: &Draft, ev: &mut Interaction) {
    match d.page {
        Page::Folders => index_status(ui, u, ev),
        Page::Results => minimum(ui, d, ev),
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
        Page::Exceptions => {
            if u.aiming {
                caption(ui, Msg::AimTip.text());
            } else {
                caption(ui, Msg::ExceptionHint.text());
            }
        }
        Page::Keys => caption(ui, Msg::KeyTip.text()),
        Page::Commands => section(
            ui,
            Msg::MyCommands,
            if u.aiming {
                Msg::AimTip
            } else {
                Msg::CommandTip
            },
        ),
        Page::Managers => {
            caption(
                ui,
                if u.paused {
                    Msg::Paused
                } else {
                    Msg::ManagerTip
                }
                .text(),
            );
            let total = d.count();
            let enabled = (0..total).filter(|&i| d.data.managers.enabled(i)).count();
            ui.text(format!("{}  {enabled} / {total}", Msg::Enabled.text()))
                .text_color(color(BLUE))
                .text_size(13)
                .font_semibold();
        }
        _ => unreachable!(),
    }
}

pub(super) fn collection(ui: &mut View<'_>, u: &Ui, d: &Draft, ev: &mut Interaction) {
    let (_, row, h) = d.viewport();
    if d.page == Page::Folders {
        scope_tabs(ui, d, ev);
    } else if d.page == Page::Commands {
        tools(ui, ev);
    }
    let n = d.count();
    if n == 0 {
        let (title, hint) = match d.page {
            Page::Folders if d.excluding => (Msg::EmptyExclude, Some(Msg::ExclusionTip)),
            Page::Folders => (Msg::EmptyIndex, Some(Msg::AddFolderTip)),
            Page::Exceptions => (Msg::NoExceptions, Some(Msg::AimTip)),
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
        ui.key((d.excluding, d.favorite_files), |ui| {
            let list = ui
                .list(n)
                .w(cpui::Sizing::FILL)
                .h(h)
                .row_height(row)
                .scrollbar(cpui::Scrollbar::Auto)
                .show(|ui, i| {
                    ui.row().h(row).w_fill().pr(14).pb(7).children(|ui| {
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
        if let Some(i) = ev.scan_hover.filter(|&i| d.included(i)) {
            let path = d.index_path(i);
            let mut tip = if !d.data.same_index(&saved) {
                Msg::SaveScopeFirst
            } else if d.data.disabled_roots.iter().any(|p| p == path) {
                Msg::EnableFirst
            } else if u.busy {
                Msg::WaitScan
            } else {
                Msg::ScanOne
            }
            .text()
            .to_owned();
            if let Some(last) = u.index.last.get(path) {
                tip.push_str(" · ");
                tip.push_str(&msg_format!(LastScan, last));
            }
            gap(ui, 5);
            caption(ui, &tip);
            return;
        }
        let hint = if !d.data.same_index(&saved) {
            Msg::ScopeSave
        } else if ev.schedule_edit.is_some_and(|i| {
            d.included(i)
                && matches!(
                    d.data.plan(d.index_path(i)),
                    crate::settings::Plan::Every(_)
                )
        }) {
            Msg::IntervalHint
        } else if d.excluding {
            Msg::ExcludeTip
        } else {
            Msg::PlanTip
        };
        gap(ui, 5);
        caption(ui, hint.text());
    }
}

fn interval_unit(minutes: u16) -> u16 {
    if minutes.is_multiple_of(1440) {
        1440
    } else if minutes.is_multiple_of(60) {
        60
    } else {
        1
    }
}

#[test]
fn exact_interval_units() {
    for (minutes, value, unit) in [
        (5, 5, 1),
        (90, 90, 1),
        (120, 2, 60),
        (1440, 1, 1440),
        (10080, 7, 1440),
    ] {
        assert_eq!(interval_unit(minutes), unit);
        assert_eq!(minutes / unit, value);
    }
}

fn schedule(ui: &mut View<'_>, u: &Ui, d: &Draft, ev: &mut Interaction, i: usize) {
    use crate::settings::Plan;
    let path = d.index_path(i);
    let plan = d.data.plan(path);
    let english = crate::i18n::current() == crate::i18n::Language::En;
    let fallback = plan == Plan::Auto && u.index.manual.contains(path);
    // Keep exact values loaded from disk, including non-preset intervals.
    let (every, daily) = ui.local_mut(
        "schedule",
        || (Plan::Every(60), Plan::Daily(540)),
        |values| {
            match plan {
                Plan::Every(_) => values.0 = plan,
                Plan::Daily(_) => values.1 = plan,
                _ => {}
            }
            *values
        },
    );
    let modes = [
        (
            Plan::Auto,
            if fallback {
                Msg::ManualFallback
            } else {
                Msg::Auto
            }
            .text(),
        ),
        (Plan::Manual, Msg::Manual.text()),
        (every, Msg::Interval.text()),
        (daily, Msg::DailyTime.text()),
    ];
    let mut mode = plan;
    let r = ui
        .select(&mut mode, &modes)
        .w(if fallback {
            182
        } else if english {
            124
        } else {
            102
        })
        .aria_label(Msg::UpdateMode.text())
        .response();
    ev.select(ui, r, Target::Plan(i, mode));
    match plan {
        Plan::Every(n) => {
            let units = [
                (1u16, Msg::UnitMinutes.text()),
                (60, Msg::UnitHours.text()),
                (1440, Msg::UnitDays.text()),
            ];
            // Keep the selected unit while editing, even when the value also
            // represents a whole number of larger units.
            let mut unit = ui.local("unit", || interval_unit(n));
            if !n.is_multiple_of(unit) {
                unit = interval_unit(n);
            }
            let mut amount = n / unit;
            let field = ui
                .number_input(&mut amount, 1..=10080 / unit)
                .w(72)
                .aria_label(Msg::Interval.text())
                .response();
            if field.hovered() && ui.input().pressed {
                ev.schedule_edit = Some(i);
            }
            if field.changed() {
                ev.action = Some(Target::Plan(i, Plan::Every(amount * unit)));
            }
            let r = ui
                .select(&mut unit, &units)
                .w(if english { 106 } else { 82 })
                .aria_label(Msg::IntervalUnit.text())
                .response();
            if r.changed() {
                ui.local_mut("unit", || unit, |saved| *saved = unit);
            }
            let minutes = amount.min(10080 / unit) * unit;
            ev.select_value(ui, r, Target::Plan(i, Plan::Every(minutes)), true);
        }
        Plan::Daily(n) => {
            let mut time = cpui::Time::new((n / 60) as u8, (n % 60) as u8);
            let r = ui
                .time_input(&mut time)
                .step(15)
                .w(80)
                .aria_label(Msg::UpdateTime.text())
                .response();
            if ev.focus_control == Some((i, true)) {
                ui.focus(&r);
                ev.schedule_edit = Some(i);
            }
            if r.hovered() && ui.input().pressed {
                ev.schedule_edit = Some(i);
            }
            if r.changed()
                && let Some(time) = time
            {
                let minutes = u16::from(time.hour()) * 60 + u16::from(time.minute());
                ev.action = Some(Target::Plan(i, Plan::Daily(minutes)));
            }
        }
        _ => {}
    }
    let enabled = d.can_scan(i, u.busy, &u.shared.read().unwrap());
    let r = ui
        .button(Msg::ScanOne.text())
        .icon(Icon::Refresh)
        .icon_only()
        .tooltip(Msg::ScanOne.text())
        .ghost()
        .disabled(!enabled)
        .response();
    if ev.pointer.is_some_and(|(x, y)| {
        r.rect().contains(x, y)
            && (INDEX_TOP as f32..(INDEX_TOP + d.viewport().2) as f32).contains(&y)
    }) {
        ev.scan_hover = Some(i);
    }
    ev.response(r, Target::Scan(i));
}

fn entry(ui: &mut View<'_>, u: &Ui, d: &Draft, ev: &mut Interaction, i: usize) {
    let row_action = match d.page {
        Page::Managers => Some(Target::Toggle(i)),
        Page::Keys if i < keys::LABELS.len() => Some(Target::Record(i)),
        Page::Commands => Some(Target::Edit(i)),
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
                    let (name, scope, key) = d.data.keys.row(i);
                    pair(ui, name.text(), scope.text());
                    if i >= keys::LABELS.len() {
                        ui.row().w(213).justify_center().children(|ui| {
                            ui.text(key).muted();
                        });
                        return;
                    }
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
                    let full = cmd.path.to_string_lossy();
                    let name = cmd.path.file_name().unwrap_or_default().to_string_lossy();
                    let (_, label) = ui
                        .row()
                        .w_fill()
                        .gap(14)
                        .items_center()
                        .children_with_response(|ui| {
                            ui.row()
                                .w(130)
                                .h(34)
                                .rounded(7)
                                .px(12)
                                .bg(color(SOFT))
                                .items_center()
                                .children(|ui| {
                                    ui.text(&cmd.keyword)
                                        .text_size(15)
                                        .font_semibold()
                                        .text_color(color(BLUE))
                                        .truncate()
                                        .w_fill();
                                });
                            pair(
                                ui,
                                crate::launcher::tool_name(&cmd.path).unwrap_or(&name),
                                &full,
                            );
                        });
                    ui.tooltip(&label, format!("{}   ·   {full}", cmd.keyword));
                    ev.response(label, Target::Edit(i));
                    ev.response(
                        ui.button(Msg::Edit.text()).small().ghost().response(),
                        Target::Edit(i),
                    );
                }
                Page::Favorites | Page::Exceptions => {
                    let path = if d.page == Page::Exceptions {
                        &d.data.jump_exceptions[i]
                    } else {
                        &d.favorites().nth(i).unwrap().1.path
                    };
                    let full = path.to_string_lossy();
                    let (_, label) =
                        ui.row()
                            .w_fill()
                            .items_center()
                            .children_with_response(|ui| {
                                pair(
                                    ui,
                                    &path
                                        .file_name()
                                        .unwrap_or(path.as_os_str())
                                        .to_string_lossy(),
                                    &full,
                                );
                            });
                    ui.tooltip(&label, &full);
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
                    let full = path.to_string_lossy();
                    let (_, label) = ui.column().w_fill().gap(2).children_with_response(|ui| {
                        ui.text(&name)
                            .text_size(15)
                            .font_semibold()
                            .truncate()
                            .w_fill();
                        if name != full {
                            caption(ui, &full);
                        }
                    });
                    ui.tooltip(&label, &full);
                    if fixed {
                        ev.response(label, Target::Toggle(i));
                    }
                    if !d.excluding {
                        ui.key(path, |ui| schedule(ui, u, d, ev, i));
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
    pub(super) fn select(&mut self, ui: &mut View<'_>, r: Response, t: Target) {
        self.select_value(ui, r, t, false);
    }
    fn select_value(&mut self, ui: &mut View<'_>, r: Response, t: Target, detail: bool) {
        if let Target::Plan(i, _) = t
            && self.focus_control == Some((i, detail))
        {
            ui.focus(&r);
            self.select_open = Some(r.id());
        }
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

fn index_status(ui: &mut View<'_>, u: &Ui, ev: &mut Interaction) {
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
}

fn scope_tabs(ui: &mut View<'_>, d: &Draft, ev: &mut Interaction) {
    ui.row()
        .w_fill()
        .h(INDEX_TOP - HEADER)
        .pb(10)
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
                    d.excluding == ex,
                    Target::Excluded(ex),
                );
            }
        });
}

fn minimum(ui: &mut View<'_>, d: &Draft, ev: &mut Interaction) {
    section(ui, Msg::SearchMinimum, Msg::MinimumHint);
    let mut min = d.data.search_min_bytes;
    let mut opts = [
        0, 1, 512, 1024, 2048, 4096, 10240, 32768, 102400, 512000, 1048576,
    ]
    .map(|n| (n, crate::ui::preferences::minimum_label(n)))
    .to_vec();
    if !opts.iter().any(|(n, _)| *n == min) {
        opts.push((min, d.minimum_label()));
    }
    let r = ui
        .select(&mut min, &opts)
        .aria_label(Msg::SearchMinimum.text())
        .w(148)
        .response();
    ev.select(ui, r, Target::Minimum(min));
}
