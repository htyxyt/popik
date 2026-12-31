//! Dragging changes a rule's level, never the precedence of paths within a group.
use super::*;
use crate::search::priority::{Level, Rule};

#[derive(Clone, Copy)]
struct Drag(usize);

fn name(rule: &Rule) -> &str {
    rule.path
        .rsplit('\\')
        .find(|s| !s.is_empty())
        .unwrap_or(&rule.path)
}
fn entry(ui: &mut View<'_>, d: &Draft, ev: &mut Interaction, i: usize, rule: &Rule) {
    let selected = d.focus == i;
    let (_, row) = ui
        .row()
        .w_fill()
        .h(46)
        .px(6)
        .gap(5)
        .items_center()
        .rounded(style::RADIUS)
        .bg(style::fill(selected, WHITE))
        .border(1, color(if selected { style::FOCUS } else { WHITE }))
        .hover(|s| s.bg(style::hover(selected)))
        .children_with_response(|ui| {
            let (_, label) = ui
                .row()
                .w_fill()
                .h_fill()
                .gap(6)
                .items_center()
                .children_with_response(|ui| {
                    ui.icon(Icon::GripVertical)
                        .size(15)
                        .text_color(color(style::GRIP));
                    let title = name(rule);
                    pair(ui, title, if title == rule.path { "" } else { &rule.path });
                });
            ui.drag_source(&label, || Drag(i));
            if !ui.is_dragging() {
                ui.tooltip(&label, &rule.path);
            }
            ev.response(label, Target::ListFocus(i));
            ev.response(
                ui.button(Msg::Remove.text()).small().ghost().response(),
                Target::Remove(i),
            );
        });
    let was_selected = ui.local_mut("focus", || false, |last| std::mem::replace(last, selected));
    if selected && !was_selected && !ev.down {
        ui.scroll_into_view(&row);
    }
}
fn zone(ui: &mut View<'_>, d: &Draft, ev: &mut Interaction, level: Level) {
    let rules = &d.data.priorities.0;
    let order = &d.priority_order;
    let first = order.partition_point(|&i| rules[i].level < level);
    let end = order.partition_point(|&i| rules[i].level <= level);
    let ink = match level {
        Level::High => style::SUCCESS,
        Level::Normal => BLUE,
        Level::Low => style::MUTED,
        Level::Hide => style::ERROR,
    };
    let (_, zone) = ui
        .column()
        .w_fill()
        .h_fill()
        .rounded(style::PANEL_RADIUS)
        .bg(color(TINT))
        .p(10)
        .gap(6)
        .children_with_response(|ui| {
            ui.row()
                .h(24)
                .w_fill()
                .gap(8)
                .pl(5)
                .items_center()
                .children(|ui| {
                    ui.row()
                        .w(8)
                        .h(8)
                        .rounded(4)
                        .bg(color(ink))
                        .children(|_| {});
                    style::label(ui, level.label());
                    style::meta(ui, end - first);
                });
            if first == end {
                ui.row()
                    .h_fill()
                    .w_fill()
                    .items_center()
                    .justify_center()
                    .rounded(style::RADIUS)
                    .border(1, color(style::LINE))
                    .children(|ui| {
                        ui.text(Msg::DropHere.text()).muted();
                    });
            } else {
                ui.scroll().w_fill().h_fill().gap(4).children(|ui| {
                    for (i, &index) in order.iter().enumerate().take(end).skip(first) {
                        let rule = &rules[index];
                        ui.key(&rule.path, |ui| entry(ui, d, ev, i, rule));
                    }
                });
            }
        });
    let mut target = ui.drop_target::<Drag>(&zone);
    if target.pointer_relative().is_some() {
        if let Some(Drag(i)) = target.drop() {
            ev.action = Some(Target::Level(i, level));
        }
        let b = zone.rect();
        ui.overlay(cpui::Place::At(b.x, b.y))
            .w(b.w)
            .h(b.h)
            .rounded(style::PANEL_RADIUS)
            .border(2, color(BLUE))
            .children(|_| {});
    }
}
fn priority_heading(ui: &mut View<'_>) {
    ui.row()
        .w_fill()
        .h(INDEX_TOP - HEADER)
        .pb(8)
        .gap(style::GUTTER)
        .items_center()
        .children(|ui| section(ui, Msg::Priorities, Msg::PriorityHint));
}

pub(super) fn show(ui: &mut View<'_>, d: &Draft, ev: &mut Interaction) {
    priority_heading(ui);
    ui.column()
        .w_fill()
        .h(d.viewport().2)
        .gap(style::GUTTER)
        .children(|ui| {
            for pair in Level::ALL.as_chunks::<2>().0 {
                ui.row()
                    .w_fill()
                    .h_fill()
                    .gap(style::GUTTER)
                    .children(|ui| {
                        for &level in pair {
                            ui.key(level as usize, |ui| zone(ui, d, ev, level));
                        }
                    });
            }
        });
    ev.dragging = ui.is_dragging();
    if let Some(Drag(i)) = ui.drag_payload::<Drag>().copied()
        && let Some(&index) = d.priority_order.get(i)
    {
        let rule = &d.data.priorities.0[index];
        ui.drag_preview(|ui| {
            ui.row().items_center().gap(7).children(|ui| {
                ui.icon(Icon::GripVertical).size(15).text_color(color(BLUE));
                ui.text(name(rule)).truncate();
            });
        });
    }
}
