use super::*;

pub(super) fn appearance(ui: &mut View<'_>, d: &Draft, ev: &mut Interaction) {
    for attached in [false, true] {
        if attached {
            gap(ui, 26 - (d.frame.short() / 6));
        }
        let section = if attached {
            Msg::Companion
        } else {
            Msg::MainSearch
        };
        ui.row()
            .w_fill()
            .h(54 - d.frame.short() / 15)
            .gap(16)
            .items_center()
            .children(|ui| {
                ui.text(section.text()).text_size(17).font_semibold();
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
        let reduction = d.frame.short() / 3;
        ui.row().w_fill().h(174 - reduction).gap(18).children(|ui| {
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
                    .p(16)
                    .gap(8)
                    .rounded(11)
                    .bg(color(if selected { 0xf6faff } else { WHITE }))
                    .border(1, color(if selected { BLUE } else { LINE }))
                    .hover(|s| s.border(1, color(BLUE)))
                    .children_with_response(|ui| {
                        ui.row()
                            .w_fill()
                            .h(80 - reduction)
                            .items_center()
                            .justify_center()
                            .rounded(7)
                            .bg(color(if selected { 0xe4f0f9 } else { TINT }))
                            .children(|ui| {
                                ui.icon(icon)
                                    .size((40 - reduction / 3) as f32)
                                    .text_color(color(if selected { BLUE } else { SUB }));
                            });
                        ev.response(ui.radio(&mut choice, mode, name.text()).response(), target);
                        caption(ui, desc.text());
                    });
                ev.response(r, target);
            }
        });
    }
}

pub(super) fn behavior(ui: &mut View<'_>, d: &Draft, ev: &mut Interaction) {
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
                .h((if i == 0 { 56 } else { 54 }) - d.frame.short() / 9)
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
                    .text_size(17)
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
            .h(68 - d.frame.short() / 10)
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
        gap(ui, 10 - d.frame.short() / 22);
    }
}
