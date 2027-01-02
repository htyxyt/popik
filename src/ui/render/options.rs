mod about;
mod filters;
mod lists;
mod priorities;
pub(super) mod window;
use super::settings_style as style;
use super::*;
use crate::ui::Draft;
use lists::{collection, command};
use window::{appearance, behavior};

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
    ui.text(s).muted().truncate().w_fill();
}

fn section(ui: &mut View<'_>, title: Msg, hint: Msg) {
    style::heading(ui, title.text());
    caption(ui, hint.text());
}

fn pair(ui: &mut View<'_>, name: &str, hint: &str) {
    ui.column().w_fill().gap(2).children(|ui| {
        style::label(ui, name).truncate().w_fill();
        if !hint.is_empty() {
            caption(ui, hint);
        }
    });
}

fn switch(ui: &mut View<'_>, ev: &mut Interaction, mut on: bool, label: &str, row: Option<usize>) {
    let r = ui.switch(&mut on, "").aria_label(label).response();
    if ev.navigating && r.focused() {
        ev.focused_row = row;
    }
    ev.response(r, Target::Toggle(row.unwrap_or(0)));
}

fn tab(
    ui: &mut View<'_>,
    ev: &mut Interaction,
    label: &str,
    width: i32,
    selected: bool,
    target: Target,
) {
    let (_, r) = ui
        .row()
        .w(width)
        .h(34)
        .rounded(style::RADIUS)
        .items_center()
        .justify_center()
        .bg(style::fill(selected, WHITE))
        .hover(|s| s.bg(style::hover(selected)))
        .children_with_response(|ui| {
            ui.text(label)
                .font_semibold()
                .text_size(style::LABEL)
                .text_color(color(if selected { BLUE } else { style::MUTED }));
        });
    ev.response(r, target);
}

pub(super) fn settings(ui: &mut View<'_>, u: &Ui, d: &Draft, ev: &mut Interaction) {
    let mut locale = match crate::i18n::current() {
        crate::i18n::Language::En => cpui::Locale::en(),
        _ => cpui::Locale::zh_cn(),
    };
    locale.twelve_hour_clock = false;
    ui.set_locale(locale);
    ui.row()
        .w_fill()
        .h_fill()
        .gap(0)
        .bg(color(WHITE))
        .children(|ui| {
            let state = d.status(&u.shared);
            let changed = state.changed;
            let status = if !state.same_index {
                Some((Msg::WillRebuild, style::WARNING))
            } else if changed.contains(&true) || state.language_changed {
                Some((Msg::Unsaved, BLUE))
            } else {
                None
            };
            sidebar(ui, d, ev, changed, status);
            ui.column()
                .h_fill()
                .w_fill()
                .px(d.frame.padding())
                .gap(0)
                .children(|ui| {
                    header(ui, u, d, ev);
                    if let Some(finder) = &d.finder {
                        ui.key("find", |ui| find(ui, d.frame, finder, ev));
                    } else if let Some((field, _)) = d.filter_editor {
                        filters::editor(ui, field);
                    } else if let Some(form) = &d.form {
                        command(ui, d.frame, form, ev);
                    } else {
                        ui.key(d.page as u8, |ui| match d.page {
                            Page::About => about::show(ui, u, d, ev),
                            Page::Menu => super::menu_editor::show(ui, d, ev),
                            Page::Results if d.filter_tab => {
                                ui.key("filters", |ui| filters::show(ui, d, ev));
                            }
                            Page::Results => priorities::show(ui, d, ev),
                            Page::Layout => appearance(ui, d, ev),
                            Page::Behavior => behavior(ui, d, ev),
                            _ => collection(ui, u, d, ev),
                        });
                    }
                    if d.finder.is_none()
                        && let Some(err) = d.error
                    {
                        ui.row().w_fill().h(30).items_center().children(|ui| {
                            ui.text(err)
                                .text_color(color(style::ERROR))
                                .w_fill()
                                .truncate();
                        });
                    }
                    ui.spacer();
                    footer(ui, d, ev);
                });
        });
}

fn header(ui: &mut View<'_>, u: &Ui, d: &Draft, ev: &mut Interaction) {
    let about = d.page == Page::About && d.finder.is_none() && d.form.is_none();
    ui.row()
        .h(if about { ABOUT_HEADER } else { HEADER })
        .drag_window()
        .w_fill()
        .gap(CLOSE_SPACE - 32)
        .items_center()
        .children(|ui| {
            ui.row()
                .w_fill()
                .h_fill()
                .gap(style::GUTTER)
                .items_center()
                .children(|ui| {
                    if d.finder.is_some() {
                        ui.text(Msg::FindSettings.text())
                            .text_size(style::TITLE)
                            .font_bold();
                    } else if let Some((_, index)) = d.filter_editor {
                        ui.text(
                            if index.is_some() {
                                Msg::Edit
                            } else {
                                Msg::NewFilter
                            }
                            .text(),
                        )
                        .text_size(style::TITLE)
                        .font_bold();
                    } else if let Some(form) = &d.form {
                        ui.text(
                            if form.index.is_none() {
                                Msg::NewCommand
                            } else {
                                Msg::EditCommand
                            }
                            .text(),
                        )
                        .text_size(style::TITLE)
                        .font_bold();
                    } else {
                        ui.key(("heading", d.page as u8), |ui| match d.page {
                            Page::Layout => section(ui, Msg::MainSearch, Msg::WakeTip),
                            Page::Behavior => {
                                style::heading(ui, Msg::StartPosition.text());
                            }
                            Page::About => {}
                            Page::Menu => caption(ui, Msg::MenuHint.text()),
                            _ => lists::heading(ui, u, d, ev),
                        });
                    }
                });
            let (close, target) = if d.finder.is_some() || d.editing() {
                (Msg::Back, Target::Back)
            } else {
                (Msg::Cancel, Target::Cancel)
            };
            ev.response(
                ui.button(close.text())
                    .ghost()
                    .icon(Icon::Close)
                    .icon_only()
                    .w(32)
                    .tooltip(close.text())
                    .response(),
                target,
            );
        });
}

fn sidebar(
    ui: &mut View<'_>,
    d: &Draft,
    ev: &mut Interaction,
    changed: [bool; TABS.len()],
    status: Option<(Msg, u32)>,
) {
    ui.column()
        .w(SIDEBAR)
        .px(16)
        .h_fill()
        .gap(0)
        .bg(color(TINT))
        .children(|ui| {
            ui.row()
                .h(d.frame.brand())
                .pt(4)
                .pl(10)
                .items_center()
                .gap(10)
                .children(|ui| {
                    ui.custom_area(0, 32, 32).revision(1);
                    ui.text("Popik").text_size(style::BRAND).font_bold();
                });
            ui.row()
                .h(d.frame.search_row())
                .w_fill()
                .items_center()
                .children(|ui| {
                    let r = ui
                        .button(format!("{}   Ctrl+F", Msg::FindSettings.text()))
                        .icon(Icon::Search)
                        .outline()
                        .w_fill()
                        .disabled(d.editing() || d.finder.is_some())
                        .response();
                    ev.response(r, Target::FindSettings);
                });
            for (page, name, group) in TABS {
                let icon = match page {
                    Page::Layout => Icon::WindowRestore,
                    Page::Behavior => Icon::Monitor,
                    Page::Keys => Icon::Keyboard,
                    Page::Results => Icon::Search,
                    Page::Folders => Icon::HardDrive,
                    Page::Managers => Icon::Folders,
                    Page::Exceptions => Icon::Ban,
                    Page::Menu => Icon::Mouse,
                    Page::Favorites => Icon::Star,
                    Page::Commands => Icon::Terminal,
                    Page::About => {
                        ui.spacer();
                        gap(ui, (ABOUT_GAP - 1) / 2);
                        ui.row()
                            .h(1)
                            .w_fill()
                            .bg(color(style::LINE))
                            .children(|_| {});
                        gap(ui, (ABOUT_GAP - 1) / 2);
                        Icon::Info
                    }
                };
                if let Some(group) = group {
                    ui.row()
                        .h(d.frame.group())
                        .pl(12)
                        .items_center()
                        .children(|ui| {
                            style::meta(ui, group.text()).font_semibold();
                        });
                }
                let on = d.page == page && d.finder.is_none();
                let ink = color(if on { BLUE } else { INK });
                let (_, r) = ui
                    .row()
                    .h(d.frame.nav_row() - 3)
                    .w_fill()
                    .rounded(style::RADIUS)
                    .px(12)
                    .gap(style::GUTTER)
                    .items_center()
                    .bg(style::fill(on, TINT))
                    .hover(|s| s.bg(style::hover(on)))
                    .disabled(d.editing())
                    .children_with_response(|ui| {
                        ui.icon(icon).size(18).text_color(ink);
                        {
                            let label = ui
                                .text(name.text())
                                .text_size(style::LABEL)
                                .text_color(ink)
                                .w_fill()
                                .truncate();
                            if on {
                                label.font_semibold();
                            }
                        }
                        if changed[page as usize] {
                            ui.row()
                                .w(6)
                                .h(6)
                                .rounded(3)
                                .bg(color(BLUE))
                                .children(|_| {});
                        }
                    });
                ev.response(r, Target::Tab(page));
                gap(ui, 3);
            }
            ui.row()
                .h(LANG_ROW)
                .items_center()
                .w_fill()
                .px(4)
                .children(|ui| {
                    let values = crate::i18n::Language::ALL
                        .iter()
                        .map(|&l| (l, l.native_name()))
                        .collect::<Vec<_>>();
                    let mut lang = d.data.language;
                    ui.row()
                        .w_fill()
                        .items_center()
                        .disabled(d.editing() || d.finder.is_some())
                        .children(|ui| {
                            let r = ui
                                .select(&mut lang, &values)
                                .aria_label(Msg::Language.text())
                                .w_fill()
                                .response();
                            ui.tooltip(&r, format!("{}  F4", Msg::Language.text()));
                            if std::mem::take(&mut ev.focus_language) {
                                ui.focus(&r);
                                ev.select_open = Some(r.id());
                            }
                            ev.select(ui, r, Target::Language(lang));
                        });
                });
            ui.row()
                .pl(10)
                .h(d.frame.language())
                .items_center()
                .children(|ui| {
                    if let Some((msg, ink)) = status {
                        ui.text(msg.text())
                            .text_color(color(ink))
                            .text_size(style::META)
                            .font_semibold();
                    } else if d.page != Page::About || d.finder.is_some() {
                        ui.text(format_args!(
                            "{}{}",
                            crate::ui::preferences::version_title(),
                            env!("CARGO_PKG_VERSION")
                        ))
                        .text_size(style::META)
                        .muted();
                    }
                });
        });
}

fn aim(ui: &mut View<'_>, ev: &mut Interaction) {
    let r = ui
        .button(Msg::Aim.text())
        .tab_stop(false)
        .icon(Icon::Locate)
        .outline()
        .w(175)
        .response();
    ev.clickable(&r);
    if r.pressed() && ui.input().pressed {
        ev.action = Some(Target::Aim);
    }
}

fn footer(ui: &mut View<'_>, d: &Draft, ev: &mut Interaction) {
    ui.row()
        .w_fill()
        .h(1)
        .bg(color(style::LINE))
        .children(|_| {});
    ui.row()
        .w_fill()
        .h(d.frame.footer())
        .gap(10)
        .items_center()
        .children(|ui| {
            if d.finder.is_some() || d.editing() {
                if d.editing() {
                    caption(ui, Msg::ConfirmTip.text());
                } else {
                    ui.spacer();
                }
                ev.response(
                    ui.button(Msg::Back.text())
                        .outline()
                        .w(style::ACTION_WIDTH)
                        .response(),
                    Target::Back,
                );
                if d.editing() {
                    ev.response(
                        ui.button(Msg::Confirm.text())
                            .primary()
                            .w(style::ACTION_WIDTH)
                            .response(),
                        Target::Confirm,
                    );
                }
                return;
            }
            if d.page.collection() && !d.filtering() {
                let add = match d.page {
                    Page::Exceptions => Msg::ChooseExe,
                    Page::Commands => Msg::PlusCommand,
                    Page::Folders if d.excluding => Msg::PlusExclude,
                    Page::Folders | Page::Results => Msg::PlusFolder,
                    _ if d.favorite_files => Msg::PlusFile,
                    _ => Msg::PlusStar,
                };
                ev.response(
                    ui.button(add.text())
                        .outline()
                        .w(if d.page == Page::Results { 118 } else { 139 })
                        .response(),
                    Target::Add,
                );
            }
            if d.page == Page::Exceptions {
                aim(ui, ev);
            }
            if d.page == Page::Results && !d.filter_tab {
                ev.response(
                    ui.button(Msg::RuleFile.text()).outline().w(108).response(),
                    Target::RuleFile,
                );
            }
            if matches!(d.page, Page::Keys | Page::Menu | Page::Results) && !d.filtering() {
                ev.response(
                    ui.button(
                        if d.page == Page::Results {
                            Msg::RestoreRules
                        } else {
                            Msg::Restore
                        }
                        .text(),
                    )
                    .outline()
                    .w(if d.page != Page::Results { 142 } else { 116 })
                    .response(),
                    Target::Reset,
                );
            }
            match d.page {
                Page::Layout => caption(ui, Msg::WindowKeys.text()),
                Page::Behavior => caption(ui, Msg::SelectKeys.text()),
                Page::Menu => caption(ui, Msg::MenuKeys.text()),
                Page::Results if d.filter_tab => caption(
                    ui,
                    if d.data.filters.paused {
                        Msg::FiltersOff
                    } else {
                        Msg::FilterScope
                    }
                    .text(),
                ),
                Page::Results => caption(ui, Msg::PriorityKeys.text()),
                Page::About => about::version(ui),
                _ => {
                    ui.spacer();
                }
            }
            ev.response(
                ui.button(Msg::Cancel.text())
                    .outline()
                    .w(style::ACTION_WIDTH)
                    .response(),
                Target::Cancel,
            );
            ev.response(
                ui.button(Msg::Save.text())
                    .primary()
                    .w(style::ACTION_WIDTH)
                    .response(),
                Target::Done,
            );
        });
}

fn find(
    ui: &mut View<'_>,
    frame: SettingsFrame,
    f: &crate::ui::preferences::finder::Finder,
    ev: &mut Interaction,
) {
    gap(ui, FIND_Y - HEADER);
    ui.row()
        .w_fill()
        .h(style::FIELD_HEIGHT)
        .rounded(style::RADIUS)
        .border(1, color(BLUE))
        .children(|_| {});
    ui.row()
        .w_fill()
        .h(50)
        .items_center()
        .children(|ui| caption(ui, Msg::FindTip.text()));
    if f.hits.is_empty() {
        ui.text(Msg::NoSetting.text()).muted();
    } else {
        let list = ui
            .list(f.hits.len())
            .w(cpui::Sizing::FILL)
            .h(frame.height - FIND_Y - style::FIELD_HEIGHT - 51 - frame.footer())
            .row_height(48)
            .show(|ui, i| {
                let dest = f.hits[i];
                let (_, r) = ui
                    .row()
                    .w_fill()
                    .h(44)
                    .px(15)
                    .gap(style::GUTTER)
                    .items_center()
                    .rounded(style::RADIUS)
                    .bg(style::fill(f.selected == i, WHITE))
                    .hover(|s| s.bg(style::hover(f.selected == i)))
                    .children_with_response(|ui| {
                        ui.icon(Icon::Search).size(16).text_color(color(BLUE));
                        style::label(ui, dest.label).w_fill().truncate();
                        if dest.section().text() != dest.label {
                            style::meta(ui, dest.section().text());
                        }
                    });
                ev.response(r, Target::Found(i));
            });
        if std::mem::take(&mut ev.reveal_match) {
            ui.scroll_to_row(&list, f.selected);
        }
    }
}
