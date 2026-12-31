//! Only a click on the fixed project URL hands off to the default browser.
use super::*;
use crate::ui::actions::PROJECT_URL;

pub(super) fn version(ui: &mut View<'_>) {
    ui.row().w_fill().gap(8).items_center().children(|ui| {
        ui.icon(Icon::Monitor).size(16).text_color(color(SUB));
        ui.text(format_args!(
            "{}{}   ·   Windows x64",
            Msg::Version.text(),
            env!("CARGO_PKG_VERSION")
        ))
        .text_size(13.5)
        .text_color(color(SUB));
    });
}

pub(super) fn show(ui: &mut View<'_>, u: &Ui, d: &Draft, ev: &mut Interaction) {
    let f = d.frame;
    ui.row()
        .h(f.fit(160, 230))
        .w_fill()
        .px(f.fit(20, 28))
        .gap(10)
        .rounded(14)
        .bg(color(0xeff5fb))
        .items_center()
        .children(|ui| {
            ui.column().w_fill().gap(f.fit(6, 9)).children(|ui| {
                ui.text(Msg::Slogan.text())
                    .text_size(f.fit(22, 26) as f32)
                    .font_bold()
                    .text_color(color(BLUE));
                gap(ui, 3);
                ui.text(Msg::NameStory.text()).text_size(15).font_semibold();
                ui.text(Msg::Introduction.text())
                    .text_size(14)
                    .text_color(color(SUB));
            });
            ui.custom_area(4, f.fit(189, 230), f.fit(108, 132))
                .revision(4);
        });
    gap(ui, f.fit(16, 24));
    let copied = matches!(u.feedback, Some(Msg::ProjectCopied));
    ui.row()
        .w_fill()
        .h(f.fit(76, 90))
        .px(20)
        .gap(14)
        .items_center()
        .rounded(10)
        .border(1, color(LINE))
        .children(|ui| {
            ui.column().w_fill().gap(2).children(|ui| {
                ui.text(Msg::Repository.text()).font_semibold();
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
    gap(ui, f.fit(12, 16));
    ui.row()
        .w_fill()
        .h(f.fit(76, 90))
        .px(20)
        .gap(14)
        .items_center()
        .rounded(10)
        .border(1, color(LINE))
        .children(|ui| {
            ui.column().w_fill().gap(4).children(|ui| {
                ui.text(Msg::LicenseNotices.text()).font_semibold();
                ui.text("MITNC-1.0  ·  © 2026 htyxyt")
                    .text_size(14)
                    .text_color(color(SUB));
            });
            ev.response(
                ui.button(Msg::ShowLicenses.text())
                    .outline()
                    .w(123)
                    .response(),
                Target::ShowLicenses,
            );
        });
}
