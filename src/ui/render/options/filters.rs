//! Two independent lists. Both share the native text editor and settings draft.
use super::*;
use crate::search::filters::Field;

pub(super) fn tabs(ui: &mut View<'_>, d: &Draft, ev: &mut Interaction) {
    for (filters, title) in [(false, Msg::PriorityTab), (true, Msg::FilterTab)] {
        tab(
            ui,
            ev,
            title.text(),
            106,
            d.filter_tab == filters,
            Target::FilterTab(filters),
        );
    }
    ui.spacer();
    if d.filter_tab {
        ui.text(Msg::EnableFilters.text());
        toggle(
            ui,
            ev,
            !d.data.filters.paused,
            Msg::EnableFilters,
            Target::EnableFilters,
        );
    }
}

fn toggle(ui: &mut View<'_>, ev: &mut Interaction, mut on: bool, title: Msg, target: Target) {
    ev.response(
        ui.switch(&mut on, "").aria_label(title.text()).response(),
        target,
    );
}

pub(super) fn editor(ui: &mut View<'_>, field: Field) {
    let (title, hint, example) = match field {
        Field::Extension => (
            Msg::ExtensionFilter,
            Msg::ExtensionInput,
            Msg::ExtensionExample,
        ),
        Field::Keyword => (Msg::KeywordFilter, Msg::KeywordInput, Msg::KeywordExample),
    };
    ui.row()
        .h(EDIT_Y - HEADER)
        .w_fill()
        .gap(style::GUTTER)
        .items_center()
        .children(|ui| section(ui, title, hint));
    ui.row()
        .h(style::FIELD_HEIGHT)
        .w_fill()
        .rounded(style::RADIUS)
        .border(1, color(BLUE))
        .children(|_| {});
    gap(ui, 16);
    caption(ui, example.text());
}

pub(super) fn show(ui: &mut View<'_>, d: &Draft, ev: &mut Interaction) {
    let options = &d.data.filters;
    let min_height = d.frame.fit(44, 56);
    let quick_height = d.frame.fit(60, 72);
    let space = style::GUTTER;
    ui.row()
        .w_fill()
        .h(min_height)
        .gap(space)
        .items_center()
        .children(|ui| minimum(ui, d, ev));
    gap(ui, space);
    ui.row().w_fill().h(quick_height).gap(space).children(|ui| {
        for (label, hint, on, target) in [
            (
                Msg::OfficeLocks,
                Msg::OfficeLocksHint,
                options.office_locks,
                Target::OfficeLocks,
            ),
            (
                Msg::Downloads,
                Msg::DownloadTypes,
                options.downloads,
                Target::Downloads,
            ),
        ] {
            let (_, row) = ui
                .row()
                .w_fill()
                .h_fill()
                .items_center()
                .gap(6)
                .px(12)
                .rounded(style::PANEL_RADIUS)
                .border(1, color(style::LINE))
                .hover(|s| s.border(1, color(BLUE)))
                .children_with_response(|ui| {
                    pair(ui, label.text(), hint.text());
                    toggle(ui, ev, on, label, target);
                });
            ev.response(row, target);
        }
    });
    gap(ui, space);
    let height = d.frame.height
        - HEADER
        - min_height
        - quick_height
        - space * 3
        - d.frame.footer()
        - if d.error.is_some() { 30 } else { 0 };
    ui.row().w_fill().h(height).gap(space).children(|ui| {
        for (field, label, hint) in [
            (Field::Extension, Msg::ExtensionFilter, Msg::ExtensionsHint),
            (Field::Keyword, Msg::KeywordFilter, Msg::KeywordsHint),
        ] {
            let values = options.list(field);
            ui.column()
                .w_fill()
                .h_fill()
                .p(12)
                .gap(8)
                .rounded(style::PANEL_RADIUS)
                .bg(color(TINT))
                .children(|ui| {
                    ui.row()
                        .w_fill()
                        .h(34)
                        .gap(8)
                        .items_center()
                        .children(|ui| {
                            style::heading(ui, label.text());
                            style::meta(ui, values.len());
                            ui.spacer();
                            ev.response(
                                ui.button(Msg::AddFilter.text()).outline().w(82).response(),
                                Target::FilterEdit(field, None),
                            );
                        });
                    caption(ui, hint.text());
                    if values.is_empty() {
                        ui.row()
                            .w_fill()
                            .h_fill()
                            .items_center()
                            .justify_center()
                            .rounded(style::RADIUS)
                            .border(1, color(style::LINE))
                            .children(|ui| {
                                ui.text(Msg::FilterEmpty.text()).muted();
                            });
                    } else {
                        ui.scroll().w_fill().h_fill().gap(5).children(|ui| {
                            for (i, word) in values.iter().enumerate() {
                                ui.key(word, |ui| {
                                    ui.row()
                                        .w_fill()
                                        .h(42)
                                        .px(10)
                                        .gap(4)
                                        .items_center()
                                        .rounded(style::RADIUS)
                                        .bg(color(WHITE))
                                        .children(|ui| {
                                            let (_, r) = ui
                                                .row()
                                                .w_fill()
                                                .items_center()
                                                .children_with_response(|ui| {
                                                    style::label(ui, word).truncate().w_fill();
                                                });
                                            ui.tooltip(&r, word);
                                            ev.response(r, Target::FilterEdit(field, Some(i)));
                                            ev.response(
                                                ui.button(Msg::Edit.text())
                                                    .small()
                                                    .ghost()
                                                    .response(),
                                                Target::FilterEdit(field, Some(i)),
                                            );
                                            ev.response(
                                                ui.button(Msg::Remove.text())
                                                    .small()
                                                    .ghost()
                                                    .response(),
                                                Target::FilterRemove(field, i),
                                            );
                                        });
                                });
                            }
                        });
                    }
                });
        }
    });
}

fn minimum(ui: &mut View<'_>, d: &Draft, ev: &mut Interaction) {
    section(ui, Msg::SearchMinimum, Msg::MinimumHint);
    let mut min = d.data.search_min_bytes;
    let mut opts = [
        0, 1, 512, 1024, 2048, 3072, 4096, 10240, 32768, 102400, 512000, 1048576,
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
