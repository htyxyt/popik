mod lists;
mod window;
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
    ui.text(s).text_size(13.5).muted().truncate().w_fill();
}

fn pair(ui: &mut View<'_>, name: &str, hint: &str) {
    ui.column().w_fill().gap(2).children(|ui| {
        ui.text(name)
            .text_size(15)
            .font_semibold()
            .truncate()
            .w_fill();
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
            sidebar(ui, d, ev);
            ui.column()
                .h_fill()
                .w_fill()
                .px(d.frame.padding())
                .gap(0)
                .children(|ui| {
                    ui.row()
                        .h(HEADER)
                        .pt(6)
                        .w_fill()
                        .items_center()
                        .children(|ui| {
                            ui.text(TABS[d.page as usize].1.text())
                                .text_size(23)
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
                        command(ui, d.frame, form, ev);
                    } else {
                        ui.key(d.page as u8, |ui| match d.page {
                            Page::Menu => super::menu_editor::show(ui, d, ev),
                            Page::Layout => appearance(ui, d, ev),
                            Page::Behavior => behavior(ui, d, ev),
                            _ => collection(ui, u, d, ev),
                        });
                    }
                    if let Some(err) = d.error {
                        ui.row().w_fill().h(30).items_center().children(|ui| {
                            ui.text(err)
                                .text_color(color(0xb42d38))
                                .text_size(13.5)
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
}

fn sidebar(ui: &mut View<'_>, d: &Draft, ev: &mut Interaction) {
    ui.column()
        .w(SIDEBAR)
        .px(16)
        .h_fill()
        .gap(0)
        .bg(color(0xf5f7fb))
        .children(|ui| {
            ui.row()
                .h(76 - d.frame.short() / 7)
                .pt(10)
                .pl(10)
                .items_center()
                .gap(10)
                .children(|ui| {
                    ui.custom_area(0, 32, 32).revision(1);
                    ui.text("Popik").text_size(23).font_bold();
                });
            let icons = [
                Icon::WindowRestore,
                Icon::Monitor,
                Icon::Keyboard,
                Icon::Terminal,
                Icon::HardDrive,
                Icon::Star,
                Icon::Folders,
                Icon::Mouse,
            ];
            for ((page, name), icon) in TABS.into_iter().zip(icons) {
                if matches!(page, Page::Layout | Page::Folders) {
                    let general = page == Page::Layout;
                    ui.row()
                        .h((if general { 34 } else { 40 }) - d.frame.short() / 16)
                        .pl(12)
                        .items_center()
                        .children(|ui| {
                            ui.text(if general { Msg::General } else { Msg::Storage }.text())
                                .text_size(13)
                                .muted();
                        });
                }
                let on = d.page == page;
                let ink = color(if on { BLUE } else { 0x43516a });
                let (_, r) = ui
                    .row()
                    .h(44 - d.frame.short() / 12)
                    .w_fill()
                    .rounded(9)
                    .pl(13)
                    .gap(13)
                    .items_center()
                    .bg(color(if on { 0xe0eef8 } else { 0xf5f7fb }))
                    .hover(|s| s.bg(color(if on { 0xe0eef8 } else { 0xeef1f6 })))
                    .disabled(d.form.is_some())
                    .children_with_response(|ui| {
                        ui.icon(icon).size(18).text_color(ink);
                        let label = ui
                            .text(name.text())
                            .text_size(15)
                            .text_color(ink)
                            .w_fill()
                            .truncate();
                        if on {
                            label.font_bold();
                        }
                    });
                ev.response(r, Target::Tab(page));
                gap(ui, 4);
            }
            ui.spacer();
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
                        .disabled(d.form.is_some())
                        .children(|ui| {
                            let r = ui.select(&mut lang, &values).w_fill().response();
                            if std::mem::take(&mut ev.focus_language) {
                                ui.focus(&r);
                                ev.select_open = Some(r.id());
                            }
                            ev.select(ui, r, Target::Language(lang));
                        });
                });
            ui.row()
                .pl(10)
                .h(76 - d.frame.short() / 5)
                .items_center()
                .children(|ui| {
                    ui.text(format_args!(
                        "{}{}",
                        Msg::Version.text(),
                        env!("CARGO_PKG_VERSION")
                    ))
                    .text_size(13)
                    .muted();
                });
        });
}

fn footer(ui: &mut View<'_>, d: &Draft, ev: &mut Interaction) {
    ui.row().w_fill().h(1).bg(color(LINE)).children(|_| {});
    ui.row()
        .w_fill()
        .h(d.frame.footer())
        .gap(10)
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
            if matches!(d.page, Page::Keys | Page::Menu) || d.page == Page::Folders && d.priority {
                ev.response(
                    ui.button(Msg::Restore.text())
                        .outline()
                        .w(if d.page != Page::Folders { 142 } else { 94 })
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
