//! One drag payload for the three sections. Slots refer to the pre-drop
//! order so the row above and below a gap agree on the insertion point.
use super::*;
use crate::settings::{MenuCommand, Placement, ResultMenu};
use crate::ui::Draft;

#[derive(Clone, Copy)]
struct Drag(usize);

fn describe(cmd: &MenuCommand, short: bool) -> (&str, Icon) {
    match cmd {
        MenuCommand::Windows { label, .. } => (label.as_str(), Icon::ExternalLink),
        MenuCommand::Builtin(id) => {
            let (msg, glyph) = crate::ui::results::description(*id);
            let msg = match (*id, short) {
                (2, true) => Msg::ShortFolder,
                (3, true) => Msg::Star,
                _ => msg,
            };
            (msg.text(), glyph)
        }
    }
}

fn target(
    ui: &mut View<'_>,
    r: &Response,
    p: Placement,
    slot: usize,
    ev: &mut Interaction,
    zone: bool,
) {
    let mut target = ui.drop_target::<Drag>(r);
    if let Some((x, y)) = target.pointer_relative() {
        let after = !zone && (if p == Placement::Top { x } else { y }) >= 0.5;
        if let Some(Drag(i)) = target.drop() {
            ev.action = Some(Target::DropCommand(i, p, slot + usize::from(after)));
        }
        if !zone {
            let b = r.rect();
            let (x, y, w, h) = if p == Placement::Top {
                (b.x + if after { b.w - 2. } else { 0. }, b.y, 2., b.h)
            } else {
                (b.x, b.y + if after { b.h - 2. } else { 0. }, b.w, 2.)
            };
            ui.overlay(cpui::Place::At(x, y))
                .w(w)
                .h(h)
                .bg(color(BLUE))
                .children(|_| {});
        }
    }
}

fn row(ui: &mut View<'_>, d: &Draft, m: &ResultMenu, i: usize, ev: &mut Interaction) {
    let (cmd, place) = &m.0[i];
    let top = *place == Placement::Top;
    let (text, icon) = describe(cmd, top);
    let selected = d.focus == i;
    let bg = if selected { SOFT } else { WHITE };
    let (_, r) = ui
        .row()
        .w_fill()
        .h(if top { 60 } else { 37 })
        .gap(7)
        .px(if top { 3 } else { 9 })
        .items_center()
        .rounded(7)
        .bg(color(bg))
        .hover(|s| s.bg(color(SOFT)))
        .children_with_response(|ui| {
            if top {
                ui.column().w_fill().items_center().gap(4).children(|ui| {
                    ui.icon(icon).size(18).text_color(color(BLUE));
                    ui.text(text).text_size(13).truncate();
                });
            } else {
                ui.icon(Icon::GripVertical)
                    .size(14)
                    .text_color(color(0x91a1b6));
                ui.icon(icon).size(16).text_color(color(BLUE));
                ui.text(text).text_size(14).w_fill().truncate();
            }
        });
    let last = ui.local_mut("focus", || false, |prev| std::mem::replace(prev, selected));
    if selected && !last && !ev.down {
        ui.scroll_into_view(&r);
    }
    ui.drag_source(&r, || Drag(i));
    if !ui.is_dragging() {
        ui.tooltip(&r, text);
    }
    ev.response(r, Target::MenuFocus(i));
    target(ui, &r, *place, i, ev, false);
}

fn zone(ui: &mut View<'_>, d: &Draft, m: &ResultMenu, p: Placement, ev: &mut Interaction) {
    let start = m.0.partition_point(|v| v.1 < p);
    let end = m.0.partition_point(|v| v.1 <= p);
    let title = match p {
        Placement::List => Msg::MenuList,
        Placement::More => Msg::MoreOptions,
        Placement::Top => Msg::QuickBar,
    };
    let top = p == Placement::Top;
    let section = ui
        .column()
        .w_fill()
        .rounded(10)
        .bg(color(TINT))
        .p(10)
        .gap(7);
    let (_, r) = if top {
        section.h(112)
    } else {
        section.h_fill()
    }
    .children_with_response(|ui| {
        ui.row()
            .h(24)
            .w_fill()
            .gap(8)
            .items_center()
            .children(|ui| {
                ui.text(title.text()).text_size(15).font_semibold();
                ui.text(if top {
                    format!("{end} / 4")
                } else if p == Placement::More {
                    "Windows".into()
                } else {
                    (end - start).to_string()
                })
                .muted()
                .text_size(13);
                if p == Placement::More
                    && let Some(t) = &d.sample_type
                {
                    ui.spacer();
                    ui.text(t).muted().text_size(13).truncate();
                }
            });
        if top {
            ui.row().w_fill().h(60).gap(5).children(|ui| {
                for i in start..end {
                    ui.key(i, |ui| row(ui, d, m, i, ev));
                }
                if start == end {
                    ui.text(Msg::DropHere.text()).muted();
                }
            });
        } else {
            ui.scroll().w_fill().h_fill().gap(4).children(|ui| {
                if p == Placement::List {
                    ui.row()
                        .h(34)
                        .px(10)
                        .w_fill()
                        .items_center()
                        .gap(9)
                        .children(|ui| {
                            ui.icon(Icon::ExternalLink).size(16).text_color(color(SUB));
                            ui.text(Msg::EnterFile.text()).muted();
                            ui.spacer();
                            ui.text("Enter").text_size(12).muted();
                        });
                }
                for i in start..end {
                    ui.key(i, |ui| row(ui, d, m, i, ev));
                }
                if p == Placement::More {
                    ui.column().w_fill().p(8).gap(12).children(|ui| {
                        ui.text(
                            if d.sample_type.is_none() {
                                Msg::SampleTip
                            } else {
                                Msg::NativeTip
                            }
                            .text(),
                        )
                        .w_fill()
                        .text_size(13)
                        .muted();
                        if start == end {
                            ui.text(Msg::DropHere.text())
                                .text_size(13)
                                .text_color(color(BLUE));
                        }
                    });
                }
            });
        }
    });
    target(ui, &r, p, end, ev, true);
}
pub(super) fn show(ui: &mut View<'_>, d: &Draft, ev: &mut Interaction) {
    let m = d.menu();
    ui.row().w_fill().h(38).items_center().children(|ui| {
        ui.text(Msg::MenuHint.text())
            .text_size(13.5)
            .muted()
            .w_fill()
            .truncate();
    });
    ui.row()
        .w_fill()
        .h(d.frame.height
            - HEADER
            - 38
            - d.frame.footer()
            - 1
            - if d.error.is_some() { 30 } else { 0 })
        .gap(12)
        .pb(12)
        .children(|ui| {
            ui.column().w_fill().h_fill().gap(10).children(|ui| {
                zone(ui, d, &m, Placement::Top, ev);
                zone(ui, d, &m, Placement::List, ev);
            });
            ui.column().w_fill().h_fill().gap(10).children(|ui| {
                ui.row().w_fill().gap(8).h(32).children(|ui| {
                    for (dir, label, icon) in [
                        (false, Msg::SampleFile, Icon::FileText),
                        (true, Msg::SampleDir, Icon::FolderOpen),
                    ] {
                        ev.response(
                            ui.button(label.text())
                                .outline()
                                .icon(icon)
                                .w_fill()
                                .response(),
                            Target::Sample(dir),
                        );
                    }
                });
                zone(ui, d, &m, Placement::More, ev);
            });
        });
    ev.dragging = ui.is_dragging();
    if let Some(Drag(i)) = ui.drag_payload::<Drag>().copied()
        && let Some((cmd, _)) = m.0.get(i)
    {
        let (label, icon) = describe(cmd, false);
        ui.drag_preview(|ui| {
            ui.row().items_center().gap(7).children(|ui| {
                ui.icon(icon).size(16).text_color(color(BLUE));
                ui.text(label);
            });
        });
    }
}
