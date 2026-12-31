use super::*;

pub(super) fn appearance(ui: &mut View<'_>, d: &Draft, ev: &mut Interaction) {
    for attached in [false, true] {
        if attached {
            gap(ui, d.frame.fit(6, 20));
        }
        let section = if attached {
            Msg::Companion
        } else {
            Msg::MainSearch
        };
        ui.row()
            .w_fill()
            .h(d.frame.fit(40, 54))
            .gap(16)
            .items_center()
            .children(|ui| {
                ui.text(section.text())
                    .text_size(17)
                    .font_semibold()
                    .text_color(color(if d.companion == attached { BLUE } else { INK }));
                caption(
                    ui,
                    if attached && !d.data.companion.enabled {
                        Msg::CompanionOff
                    } else if attached {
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
        let height = d.frame.fit(128, 202);
        let preview = d.frame.fit(56, 108);
        ui.row().w_fill().h(height).gap(18).children(|ui| {
            for mode in [Mode::Quick, Mode::Files] {
                let mut choice = if attached {
                    d.data.companion.mode
                } else {
                    d.data.mode
                };
                let selected = choice == mode;
                let (name, desc, tag) = match (attached, mode) {
                    (false, Mode::Quick) => (Msg::Quick, Msg::QuickTip, 1),
                    (false, Mode::Files) => (Msg::List, Msg::ListTip, 2),
                    (true, Mode::Quick) => (Msg::Bottom, Msg::BottomTip, 3),
                    (true, Mode::Files) => (Msg::Side, Msg::SideTip, 4),
                };
                let target = Target::Choice(attached, mode);
                let (_, r) = ui
                    .column()
                    .w_fill()
                    .h_fill()
                    .p(d.frame.fit(9, 16))
                    .gap(d.frame.fit(5, 8))
                    .rounded(11)
                    .bg(color(if selected { 0xf6faff } else { WHITE }))
                    .border(1, color(if selected { BLUE } else { LINE }))
                    .hover(|s| s.border(1, color(BLUE)))
                    .children_with_response(|ui| {
                        ui.row()
                            .w_fill()
                            .h(preview)
                            .items_center()
                            .justify_center()
                            .rounded(7)
                            .bg(color(if selected { 0xe4f0f9 } else { TINT }))
                            .children(|ui| {
                                ui.custom_area(tag, 232, preview)
                                    .pointer_events_none()
                                    .revision(tag as u64);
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
    for (i, (name, hint)) in WINDOW_OPTIONS.into_iter().enumerate() {
        if i == 0 || i == 2 {
            ui.row()
                .h(d.frame.fit(38, 54))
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
            .h(d.frame.fit(50, 76))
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
        if i + 1 < WINDOW_OPTIONS.len() {
            gap(ui, d.frame.fit(4, 10));
        }
    }
}

// The blue panel is Popik. Companion previews include the host file dialog.
pub(in crate::ui::render) fn preview(frame: &mut Frame<'_>, rect: Rect, tag: u32) {
    let scale = (rect.h / 100.).min(1.);
    let x = rect.x + (rect.w - 220. * scale) * 0.5;
    let y = rect.y + (rect.h - 100. * scale) * 0.5;
    let mut block = |left: f32, top: f32, w: f32, h: f32, r: f32, c| {
        frame.rect_clipped(
            Rect::new(x + left * scale, y + top * scale, w * scale, h * scale),
            r * scale,
            color(c),
            rect,
        );
    };
    if tag >= 3 {
        let w = if tag == 3 { 160. } else { 128. };
        let h = if tag == 3 { 60. } else { 84. };
        let left = if tag == 3 { 30. } else { 4. };
        block(left, 8., w, h, 6., 0xbacbdb);
        block(left + 1., 19., w - 2., h - 12., 5., WHITE);
        block(left + 6., 24., 26., h - 22., 2., 0xe3ebf4);
        for i in 0..3 {
            let top = 26. + i as f32 * (h - 22.) / 3.;
            block(left + 39., top, 8., 6., 1., 0xe7b663);
            block(left + 52., top + 1., [47., 59., 39.][i], 4., 2., 0xc6d2df);
        }
    }
    let (left, top, w, h) = match tag {
        1 => (12., 34., 196., 32.),
        2 => (21., 8., 178., 84.),
        3 => (30., 73., 160., 20.),
        _ => (138., 8., 78., 84.),
    };
    block(left, top + 3., w, h, 6., 0xcadcea);
    block(left, top, w, h, 6., 0x5186b5);
    block(left + 1.5, top + 1.5, w - 3., h - 3., 5., WHITE);
    let mid = top + if tag == 1 { 16. } else { 10. };
    block(left + 8., mid - 4., 8., 8., 4., BLUE);
    block(left + 10., mid - 2., 4., 4., 2., WHITE);
    block(left + 15., mid + 3., 3., 2., 1., BLUE);
    block(left + 23., mid - 2., w * 0.36, 4., 2., 0x9dbad5);
    block(left + w - 15., mid - 3., 6., 6., 3., 0x6d9ac1);
    if tag == 2 || tag == 4 {
        block(left + 5., top + 21., w - 10., 13., 3., 0xd9ebfb);
        for i in 0..4 {
            let row = top + 25. + 14. * i as f32;
            block(
                left + 9.,
                row,
                6.,
                6.,
                1.,
                if i == 1 { 0xe7b663 } else { 0x78a6d1 },
            );
            block(
                left + 21.,
                row + 1.,
                [32., 44., 24., 36.][i],
                4.,
                2.,
                0x95afc9,
            );
            if tag == 2 {
                block(left + 86., row + 1., 37., 4., 2., 0xcad7e3);
                block(left + 142., row + 1., 24., 4., 2., 0xcad7e3);
            }
        }
    }
}
