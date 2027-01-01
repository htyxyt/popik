//! Search keeps keyboard focus in the native edit. List and row controls have
//! a single selection model, shared with asynchronous search and the picker.
use super::*;

pub(super) fn search(ui: &mut View<'_>, u: &Ui, ev: &mut Interaction) {
    let l = u.layout;
    ui.column()
        .w_fill()
        .h_fill()
        .gap(0)
        .bg(color(WHITE))
        .children(|ui| {
            ui.row()
                .h(HEAD)
                .drag_window()
                .w_fill()
                .pl(19)
                .pr(TOOL_PADDING)
                .gap(TOOL_GAP)
                .items_center()
                .children(|ui| {
                    ui.icon(Icon::Search).size(24).text_color(color(BLUE));
                    ui.spacer(); // Native EDIT occupies the stretch between the tools.
                    if u.file_list() {
                        let pinned = u.file_window == crate::settings::FileWindow::Topmost;
                        let b = ui
                            .button(Msg::Pin.text())
                            .icon(Icon::Pin)
                            .icon_only()
                            .tooltip(Msg::Pin.text())
                            .w(TOOL_WIDTH);
                        ev.response(
                            if pinned { b.primary() } else { b.ghost() }.response(),
                            Target::Pin,
                        );
                    }
                    if let Some(hit) = u.current_hit() {
                        let on = if u.home() {
                            !u.shelf.groups.windows(u.selected)
                        } else {
                            u.starred(&hit)
                        };
                        let b = ui
                            .button(Msg::Favorites.text())
                            .icon(Icon::Star)
                            .icon_only()
                            .tooltip(Msg::Favorites.text())
                            .w(TOOL_WIDTH);
                        ev.response(
                            if on { b.primary() } else { b.ghost() }.response(),
                            Target::Star,
                        );
                    } else if u.file_list() {
                        ui.row().w(TOOL_WIDTH).children(|_| {});
                    }
                    ui.row().w(1).h(22).bg(color(LINE)).children(|_| {});
                    ev.response(
                        ui.button(Msg::Settings.text())
                            .icon(Icon::Settings)
                            .icon_only()
                            .tooltip(Msg::Settings.text())
                            .ghost()
                            .w(SETTINGS_WIDTH)
                            .response(),
                        Target::Settings,
                    );
                });
            if l.rows == 0 {
                return;
            }
            if l.files {
                ui.row()
                    .w_fill()
                    .h(BAR)
                    .px(16)
                    .gap(0)
                    .items_center()
                    .bg(color(TINT))
                    .children(|ui| {
                        if u.home() {
                            ui.text(Msg::Favorites.text()).font_semibold();
                            ui.spacer();
                            ev.response(
                                ui.button(Msg::Manage.text())
                                    .small()
                                    .ghost()
                                    .w(90)
                                    .response(),
                                Target::Manage,
                            );
                        } else {
                            for (col, start, end) in l.cols() {
                                if start >= end {
                                    continue;
                                }
                                let name = match col {
                                    Column::Name => Msg::Name,
                                    Column::Path => Msg::Parent,
                                    Column::Modified => Msg::Modified,
                                    Column::Size => Msg::Size,
                                };
                                let mark =
                                    u.query.order().filter(|(c, _)| *c == col).map(|(_, desc)| {
                                        if desc { Icon::ArrowDown } else { Icon::ArrowUp }
                                    });
                                let (_, r) = ui
                                    .row()
                                    .w(end - start)
                                    .h(BAR)
                                    .items_center()
                                    .pl(if col == Column::Name { 38 } else { 6 })
                                    .rounded(5)
                                    .hover(|s| s.bg(color(SOFT)))
                                    .children_with_response(|ui| {
                                        ui.text(name.text())
                                            .text_size(13)
                                            .text_color(color(if mark.is_none() {
                                                SUB
                                            } else {
                                                BLUE
                                            }))
                                            .truncate();
                                        if let Some(icon) = mark {
                                            ui.icon(icon).size(14).text_color(color(BLUE));
                                        }
                                    });
                                ev.response(r, Target::Sort(col));
                            }
                        }
                    });
            }
            if u.hits.is_empty() {
                let msg = if u.home() {
                    msg_format!(
                        EmptyStar,
                        u.shared.read().unwrap().keys.bindings[keys::STAR].label()
                    )
                } else if u.building() {
                    Msg::IndexWait.text().into()
                } else if u.pending {
                    Msg::Finding.text().into()
                } else if u.index.state == crate::search::CacheState::Expanding {
                    Msg::Expanding.text().into()
                } else {
                    Msg::NoMatch.text().into()
                };
                ui.row()
                    .h_fill()
                    .w_fill()
                    .items_center()
                    .justify_center()
                    .children(|ui| {
                        ui.text(msg).muted();
                    });
            } else {
                let list = ui
                    .list(u.visual_len())
                    .row_height(l.row)
                    .w(cpui::Sizing::FILL)
                    .h(l.rows as i32 * l.row)
                    .scrollbar(cpui::Scrollbar::Auto)
                    .show(|ui, row| result(ui, u, ev, row));
                if ev.scroll_drag {
                    ev.offset = Some(ui.top_row(&list).0);
                } else {
                    ui.set_top_row(&list, u.offset, 0);
                }
                ui.spacer();
            }
            footer(ui, u);
        });
}

fn result(ui: &mut View<'_>, u: &Ui, ev: &mut Interaction, row: usize) {
    let l = u.layout;
    let Some(i) = u.item(row) else {
        let g = u.shelf.groups;
        let (name, n) = if row == 0 && g.folders > 0 {
            (Msg::Folders, g.folders)
        } else {
            (Msg::Files, g.files)
        };
        ui.row()
            .w_fill()
            .h(l.row)
            .px(22)
            .items_center()
            .children(|ui| {
                ui.text(format_args!("{}   {n}", name.text()))
                    .text_size(13)
                    .muted();
                ui.row().h(1).w_fill().bg(color(LINE)).children(|_| {});
            });
        return;
    };
    let Some(hit) = u.hits.get(i) else { return };
    let selected = !u.selection_lost && i == u.selected;
    let title = hit.title();
    let directory = hit.parent();
    let path = directory.to_string_lossy();
    let fg = if selected { 0x224d74 } else { INK };
    ui.row()
        .h(l.row)
        .w_fill()
        .px(10)
        .py(1)
        .gap(0)
        .children(|ui| {
            let (_, r) = ui
                .row()
                .h_fill()
                .w_fill()
                .items_center()
                .gap(0)
                .px(12)
                .rounded(7)
                .bg(color(if selected { SOFT } else { WHITE }))
                .hover(|s| s.bg(color(if selected { SOFT } else { TINT })))
                .children_with_response(|ui| {
                    let (icon, c) = file_icon(&hit);
                    ui.row().w(34).items_center().children(|ui| {
                        ui.icon(icon).size(21).text_color(color(c));
                    });
                    if hit.kind() == Kind::Command {
                        ui.column().gap(1).w_fill().children(|ui| {
                            ui.text(&title).font_semibold().w_fill().truncate();
                            if !l.files {
                                ui.text(hit.path().to_string_lossy())
                                    .text_size(12.5)
                                    .muted()
                                    .w_fill()
                                    .truncate();
                            }
                        });
                        ui.badge(Msg::Commands.text());
                    } else if u.home() {
                        ui.text(&title)
                            .text_color(color(fg))
                            .w(if l.width >= 520 {
                                l.width * 42 / 100 - 55
                            } else {
                                l.width - 150
                            })
                            .truncate();
                        if l.width >= 520 {
                            ui.text(&path).muted().text_size(12.5).truncate().w_fill();
                        }
                        ui.badge(if u.shelf.groups.windows(i) {
                            "Windows"
                        } else {
                            "Popik"
                        });
                    } else if l.files {
                        let cols = l.cols();
                        ui.row()
                            .w(cols[0].2 - 50)
                            .pr(12)
                            .children(|ui| matched(ui, &u.query.term, &title, false, 14., fg));
                        ui.row()
                            .w_fill()
                            .pr(12)
                            .children(|ui| matched(ui, &u.query.term, &path, true, 12.5, SUB));
                        if cols[2].1 < cols[2].2 {
                            ui.text(date(hit.modified()))
                                .w(154)
                                .text_size(12.5)
                                .muted()
                                .truncate();
                            ui.text(size(hit.size()))
                                .w(82)
                                .text_size(12.5)
                                .muted()
                                .text_align(cpui::Align::End)
                                .truncate();
                        }
                    } else {
                        ui.column().gap(2).w_fill().pr(8).children(|ui| {
                            matched(ui, &u.query.term, &title, false, 16., fg);
                            matched(ui, &u.query.term, &path, true, 12.5, SUB);
                        });
                        if selected || u.hover == Target::Row(i) {
                            let msg = if u.dock.is_some() {
                                Msg::JumpParent
                            } else {
                                Msg::Location
                            };
                            ev.response(
                                ui.button(msg.text()).outline().small().w(106).response(),
                                Target::Locate(i),
                            );
                        }
                    }
                });
            ev.response(r, Target::Row(i));
        });
}

fn matched(ui: &mut View<'_>, query: &str, s: &str, path: bool, size: f32, fg: u32) {
    let ranges = crate::search::highlights(query, s, path);
    ui.rich_text::<()>(|runs| {
        let mut pos = 0;
        for (start, end) in ranges {
            if start > pos {
                runs.text(&s[pos..start]);
                pos = start;
            }
            if end > pos {
                runs.text(&s[pos..end])
                    .font_bold()
                    .text_color(color(0x126bb5));
                pos = end;
            }
        }
        if pos < s.len() {
            runs.text(&s[pos..]);
        }
    })
    .text_color(color(fg))
    .text_size(size)
    .truncate()
    .w_fill();
}

fn file_icon(hit: &Hit) -> (Icon, u32) {
    if hit.size().is_none() {
        return (Icon::Folder, 0xe8a224);
    }
    if hit.kind() == Kind::Application {
        return (Icon::FileBinary, 0x6b63d9);
    }
    match hit
        .path()
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
        .as_str()
    {
        "exe" | "lnk" => (Icon::FileBinary, 0x6b63d9),
        "doc" | "docx" => (Icon::FileText, 0x3974df),
        "pdf" => (Icon::FileText, 0xeb5351),
        "ppt" | "pptx" => (Icon::FileImage, 0xe77839),
        "csv" | "xls" | "xlsx" => (Icon::FileData, 0x15966c),
        "jpg" | "png" | "webp" | "jpeg" | "svg" => (Icon::FileImage, 0x9770dc),
        "mp4" | "mov" | "mkv" => (Icon::FileVideo, 0xd461a6),
        "zip" | "7z" | "rar" => (Icon::FileArchive, 0xcc8b3c),
        "rs" | "ts" | "py" | "js" | "toml" | "json" => (Icon::FileCode, 0x327f9a),
        _ => (Icon::FileText, 0x8295af),
    }
}

fn footer(ui: &mut View<'_>, u: &Ui) {
    ui.row().h(1).w_fill().bg(color(LINE)).children(|_| {});
    ui.row()
        .h(FOOT - 1)
        .w_fill()
        .px(18)
        .gap(8)
        .items_center()
        .children(|ui| {
            ui.row()
                .w(7)
                .h(7)
                .rounded(4)
                .bg(color(if u.busy { 0xe0a02c } else { 0x18ab86 }))
                .children(|_| {});
            if u.selection_lost && !u.hits.is_empty() {
                ui.text(Msg::SelectAgain.text()).text_size(12.5).muted();
                return;
            }
            let status = if let Some(err) = u.shelf.save_error {
                err.into()
            } else if let Some(note) = u.feedback {
                note.text().into()
            } else if u.home() {
                if u.shelf.failed {
                    Msg::WindowsError.text().into()
                } else {
                    msg_format!(StarCount, u.hits.len())
                }
            } else if u.busy {
                match u.index.state {
                    crate::search::CacheState::Checking => msg_format!(CheckCount, u.count),
                    crate::search::CacheState::Saving => msg_format!(Results, u.hits.len()),
                    _ => msg_format!(IndexCount, u.count),
                }
            } else if u.pending {
                Msg::Searching.text().into()
            } else {
                msg_format!(Results, u.hits.len())
            };
            ui.text(status).text_size(12.5).muted().truncate();
            ui.spacer();
            if !u.hits.is_empty() && u.shelf.save_error.is_none() && !(u.home() && u.shelf.failed) {
                let locate = u.shared.read().unwrap().keys.bindings[keys::LOCATE].label();
                let (text, c) = if let Some(d) = &u.dock {
                    let file = u.current_hit().is_some_and(|hit| hit.size().is_some());
                    let hint = if d.failed {
                        Msg::DialogError
                    } else if d.pending {
                        Msg::Pending
                    } else if file && d.picker.can_open() {
                        Msg::Submit
                    } else if file {
                        Msg::GoParent
                    } else {
                        Msg::GoInside
                    };
                    (
                        msg_format!(ParentHint, hint.text(), locate.replace(" + ", "+")),
                        if d.failed { 0xb42d38 } else { SUB },
                    )
                } else {
                    (msg_format!(OpenHint, locate), SUB)
                };
                ui.text(text)
                    .text_size(12.5)
                    .text_color(color(c))
                    .truncate();
            }
            if u.file_list() {
                ui.text("◢").text_size(11).text_color(color(0xa5bacc));
            }
        });
}
