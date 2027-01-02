//! Only a click on a fixed project link hands off to the default browser.
use super::*;
use crate::ui::actions::PROJECT_URL;
use crate::ui::preferences::{VERSION_DETAILS, version_title};

pub(super) fn version(ui: &mut View<'_>) {
    ui.row().w_fill().gap(8).items_center().children(|ui| {
        ui.icon(Icon::Monitor)
            .size(16)
            .text_color(color(style::MUTED));
        ui.text(format_args!("{}{VERSION_DETAILS}", version_title()))
            .text_size(style::META)
            .text_color(color(style::MUTED));
    });
}

pub(super) fn show(ui: &mut View<'_>, u: &Ui, d: &Draft, ev: &mut Interaction) {
    let f = d.frame;
    ui.row()
        .h(f.fit(160, 230))
        .w_fill()
        .px(f.fit(20, 28))
        .gap(10)
        .rounded(style::PANEL_RADIUS)
        .bg(color(SOFT))
        .items_center()
        .children(|ui| {
            ui.column().w_fill().gap(f.fit(6, 9)).children(|ui| {
                ui.text(Msg::Slogan.text())
                    .text_size(style::BRAND)
                    .font_bold()
                    .text_color(color(BLUE));
                gap(ui, 3);
                style::label(ui, Msg::NameStory.text());
                ui.text(Msg::Introduction.text()).muted();
            });
            ui.custom_area(4, f.fit(189, 230), f.fit(108, 132))
                .revision(4);
        });
    gap(ui, f.fit(10, 18));
    let copied = matches!(u.feedback, Some(Msg::ProjectCopied));
    ui.row()
        .w_fill()
        .h(f.fit(62, 86))
        .px(20)
        .gap(style::GUTTER)
        .items_center()
        .rounded(style::PANEL_RADIUS)
        .border(1, color(style::LINE))
        .children(|ui| {
            ui.column().w_fill().gap(2).children(|ui| {
                style::label(ui, Msg::Repository.text());
                ev.response(
                    ui.button(PROJECT_URL)
                        .link()
                        .tooltip(Msg::OpenProject.text())
                        .response(),
                    Target::OpenProject,
                );
            });
            ev.response(
                ui.button(
                    if copied {
                        Msg::ProjectCopied
                    } else {
                        Msg::CopyProject
                    }
                    .text(),
                )
                .icon(Icon::Copy)
                .outline()
                .w(123)
                .tooltip("Ctrl + C")
                .response(),
                Target::CopyProject,
            );
        });
    for (title, hint, button, target) in [
        (
            Msg::Guide,
            Msg::GuideHint.text(),
            Msg::ReadGuide,
            Target::OpenGuide,
        ),
        (
            Msg::LicenseNotices,
            crate::ui::reader::SUMMARY,
            Msg::ShowLicenses,
            Target::ShowLicenses,
        ),
    ] {
        gap(ui, f.fit(8, 14));
        ui.row()
            .w_fill()
            .h(f.fit(62, 86))
            .px(20)
            .gap(style::GUTTER)
            .items_center()
            .rounded(style::PANEL_RADIUS)
            .border(1, color(style::LINE))
            .children(|ui| {
                ui.column().w_fill().gap(2).children(|ui| {
                    style::label(ui, title.text());
                    ui.text(hint).muted();
                });
                ev.response(ui.button(button.text()).outline().w(123).response(), target);
            });
    }
}
