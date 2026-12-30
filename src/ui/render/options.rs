use super::*;
use crate::ui::Draft;

impl Painter<'_, '_> {
    // The small mark from assets/popik.svg, in logical pixels. Draw it with
    // the sidebar so it never needs a second pass over the window DC.
    fn logo(&mut self) {
        self.shape(box_at(22, 21, 32, 32), 5.75, 0x709fc8, None);
        self.frame.stroke(
            &[
                Stroke::Circle(37.8, 36.75, 7.1),
                Stroke::Line(30.7, 36.75, 30.7, 47.75),
            ],
            3.2,
            Color::hex(WHITE),
            self.clip,
        );
        let mut spark = cpui::Path::new();
        spark
            .move_to(46.45, 25.47)
            .cubic_to(46.62, 24.73, 47.58, 24.73, 47.75, 25.47)
            .quad_to(48.1, 26.95, 49.5, 27.28)
            .cubic_to(50.19, 27.45, 50.19, 28.35, 49.5, 28.52)
            .quad_to(48.1, 28.85, 47.75, 30.33)
            .cubic_to(47.58, 31.07, 46.62, 31.07, 46.45, 30.33)
            .quad_to(46.1, 28.85, 44.7, 28.52)
            .cubic_to(44.01, 28.35, 44.01, 27.45, 44.7, 27.28)
            .quad_to(46.1, 26.95, 46.45, 25.47)
            .close();
        self.frame.fill_path(
            &spark,
            cpui::FillRule::NonZero,
            Color::hex(0xb6f2de),
            self.clip,
        );
    }

    fn begin_list(&mut self, d: &Draft) {
        let (y, _, height) = d.viewport();
        self.clip = self.bounds.intersect(box_at(LEFT - 1, y, 568, height));
    }
    fn end_list(&mut self, d: &Draft) {
        self.clip = self.bounds;
        let (y, _, height) = d.viewport();
        let limit = d.limit();
        if limit > 0 {
            let thumb = (height * height / (height + limit)).max(22);
            let top = y + (height - thumb) * d.scroll_y / limit;
            self.shape(box_at(RIGHT + 7, y, 4, height), 2., SOFT, None);
            self.shape(box_at(RIGHT + 7, top, 4, thumb), 2., 0x9ab3ca, None);
        }
    }
    fn switch(&mut self, x: i32, y: i32, on: bool) {
        self.shape(
            box_at(x, y, 40, 22),
            11.,
            if on { BLUE } else { 0xa4afbf },
            None,
        );
        self.circle(x + if on { 29 } else { 11 }, y + 11, 8., WHITE, 0.);
    }
    fn index_page(&mut self, u: &Ui, d: &Draft) {
        use crate::search::CacheState;
        let (color, label) = match u.index.state {
            CacheState::Checking => (BLUE, crate::i18n::Msg::Checking.text()),
            CacheState::Expanding => (BLUE, crate::i18n::Msg::Expanding.text()),
            CacheState::Building => (BLUE, crate::i18n::Msg::Building.text()),
            CacheState::Saving => (BLUE, crate::i18n::Msg::SavingIndex.text()),
            CacheState::Unavailable => (0xcc7827, crate::i18n::Msg::CacheError.text()),
            _ if u.partial => (0xcc7827, crate::i18n::Msg::Partial.text()),
            CacheState::Restored => (0x15906c, crate::i18n::Msg::Restored.text()),
            CacheState::Saved => (0x15906c, crate::i18n::Msg::Ready.text()),
        };
        self.shape(box_at(LEFT, 60, 566, 49), 9., 0xf5f8fc, None);
        self.circle(235, 84, 4., color, 0.);
        let count = u.count.to_string();
        let mut grouped = String::new();
        for (i, c) in count.chars().enumerate() {
            if i > 0 && (count.len() - i).is_multiple_of(3) {
                grouped.push(',');
            }
            grouped.push(c);
        }
        self.text(
            &msg_format!(Items, grouped),
            box_at(249, 62, 133, 45),
            EMPH,
            INK,
        );
        self.text(label, box_at(372, 62, 275, 45), MINI, SUB);
        for (ex, x, title, n) in [
            (
                false,
                LEFT,
                crate::i18n::Msg::Included.text(),
                d.sources.len() + d.data.folders.len(),
            ),
            (
                true,
                350,
                crate::i18n::Msg::Excluded.text(),
                d.data.excluded.len(),
            ),
        ] {
            let r = box_at(x, 117, 128, 36);
            let on = !d.priority && d.excluding == ex;
            if on || u.hover == Target::Excluded(ex) {
                self.shape(r, 8., if on { SOFT } else { TINT }, None)
            }
            self.center(
                &format!("{title}  {n}"),
                r,
                EMPH,
                if on { BLUE } else { SUB },
            );
        }
        let tab = box_at(482, 117, 110, 36);
        if d.priority || u.hover == Target::Priorities {
            self.shape(tab, 8., if d.priority { SOFT } else { TINT }, None);
        }
        self.center(
            crate::i18n::Msg::Priorities.text(),
            tab,
            EMPH,
            if d.priority { BLUE } else { SUB },
        );
        let hot = u.hover == Target::SearchMinimum;
        self.right(
            crate::i18n::Msg::SearchMinimum.text(),
            box_at(596, 117, 57, 36),
            MINI,
            SUB,
        );
        self.shape(
            box_at(660, 117, 112, 36),
            8.,
            if hot { TINT } else { WHITE },
            Some(if hot { BLUE } else { LINE }),
        );
        self.center(&d.minimum_label(), box_at(662, 117, 83, 36), TEXT, INK);
        self.center("\u{e70d}", box_at(742, 118, 24, 34), SYMBOL, BLUE);
        if d.priority {
            use crate::search::priority::Level;
            if d.count() == 0 {
                self.center(
                    crate::i18n::Msg::EmptyPriority.text(),
                    box_at(LEFT, 265, 566, 45),
                    TEXT,
                    SUB,
                );
            }
            self.begin_list(d);
            for i in d.visible() {
                let rule = &d.data.priorities.0[i];
                let y = d.row_y(i);
                let hot = u.hover == Target::Schedule(i);
                self.shape(
                    box_at(LEFT, y, 566, 51),
                    8.,
                    if hot { TINT } else { 0xf8f9fc },
                    (d.focus == i).then_some(0xd4e1fa),
                );
                let name = rule
                    .path
                    .rsplit('\\')
                    .find(|s| !s.is_empty())
                    .unwrap_or(&rule.path);
                let color = if !rule.enabled {
                    SUB
                } else {
                    match rule.level {
                        Level::High => 0x118265,
                        Level::Normal => BLUE,
                        Level::Low => SUB,
                        Level::Hide => 0xb55343,
                    }
                };
                self.circle(232, y + 25, 4., color, 0.);
                let fg = if rule.enabled { INK } else { SUB };
                if name == rule.path {
                    self.text(name, box_at(246, y, 290, 51), EMPH, fg);
                } else {
                    self.text(name, box_at(246, y + 3, 290, 23), EMPH, fg);
                    self.text(&rule.path, box_at(246, y + 25, 290, 22), MINI, SUB);
                }
                self.shape(
                    box_at(544, y + 9, 108, 33),
                    7.,
                    WHITE,
                    Some(if hot { BLUE } else { LINE }),
                );
                self.center(rule.level.label(), box_at(545, y + 9, 80, 33), TEXT, color);
                self.center("\u{e70d}", box_at(624, y + 9, 24, 33), SYMBOL, color);
                self.switch(667, y + 14, rule.enabled);
                self.center(
                    crate::i18n::Msg::Remove.text(),
                    box_at(715, y, 64, 51),
                    MINI,
                    if u.hover == Target::Remove(i) {
                        0xc03245
                    } else {
                        SUB
                    },
                );
            }
            self.end_list(d);
            if d.error.is_none() {
                self.text(
                    crate::i18n::Msg::PriorityHint.text(),
                    box_at(LEFT, 446, 566, 29),
                    MINI,
                    SUB,
                );
            }
            return;
        }
        if d.count() == 0 {
            self.center(
                if d.excluding {
                    crate::i18n::Msg::EmptyExclude.text()
                } else {
                    crate::i18n::Msg::EmptyIndex.text()
                },
                box_at(LEFT, 246, 566, 32),
                TITLE,
                INK,
            );
            self.center(
                if d.excluding {
                    crate::i18n::Msg::ExclusionTip.text()
                } else {
                    crate::i18n::Msg::AddFolderTip.text()
                },
                box_at(LEFT, 281, 566, 32),
                TEXT,
                SUB,
            );
        }
        self.begin_list(d);
        for i in d.visible() {
            let y = d.row_y(i);
            let path = d.index_path(i);
            let fixed = i < d.fixed();
            let active = !fixed || !d.data.disabled_roots.iter().any(|p| p == path);
            let hot = matches!(u.hover, Target::Toggle(j)|Target::Remove(j) if j==i);
            let name = path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy();
            self.shape(
                box_at(LEFT, y, 566, 51),
                8.,
                if hot { SOFT } else { 0xf8f9fc },
                (d.focus == i).then_some(0xd4e1fa),
            );
            if active && !d.excluding {
                self.folder_icon(241, y + 25);
            } else {
                let color = if active { 0xc77846 } else { 0xaab4c6 };
                self.shape(box_at(231, y + 17, 10, 6), 2., color, None);
                self.shape(box_at(231, y + 19, 20, 14), 2., color, None);
                self.line((236, y + 26), (246, y + 26), WHITE, 1.6);
            }
            self.text(
                &name,
                box_at(264, y + 3, if d.excluding { 365 } else { 266 }, 23),
                EMPH,
                if active { INK } else { SUB },
            );
            self.text(
                &path.to_string_lossy(),
                box_at(264, y + 25, if d.excluding { 444 } else { 266 }, 22),
                MINI,
                SUB,
            );
            if !d.excluding {
                let plan = d.data.plan(path);
                let fallback = plan == crate::settings::Plan::Auto && u.index.manual.contains(path);
                let label = if fallback {
                    crate::i18n::Msg::ManualFallback.text().to_owned()
                } else {
                    plan.label()
                };
                self.shape(
                    box_at(540, y + 9, 170, 33),
                    7.,
                    if u.hover == Target::Schedule(i) {
                        SOFT
                    } else {
                        WHITE
                    },
                    Some(LINE),
                );
                self.center(&label, box_at(541, y + 9, 145, 33), MINI, BLUE);
                self.center("\u{e70d}", box_at(680, y + 9, 25, 33), SYMBOL, BLUE);
            }
            if fixed {
                self.switch(729, y + 14, active);
            } else {
                self.center(
                    crate::i18n::Msg::Remove.text(),
                    box_at(715, y, 64, 51),
                    MINI,
                    if hot { 0xc03245 } else { SUB },
                );
            }
        }
        self.end_list(d);
        if d.error.is_none() {
            self.text(
                if !d.data.same_index(&u.shared.read().unwrap()) {
                    crate::i18n::Msg::ScopeSave.text()
                } else if u.hover == Target::SearchMinimum
                    || d.data.search_min_bytes != u.shared.read().unwrap().search_min_bytes
                {
                    crate::i18n::Msg::MinimumHint.text()
                } else if d.excluding {
                    crate::i18n::Msg::ExcludeTip.text()
                } else {
                    crate::i18n::Msg::PlanTip.text()
                },
                box_at(LEFT, 446, 566, 29),
                MINI,
                SUB,
            );
        }
    }
    fn language_picker(&mut self, u: &Ui, d: &Draft) {
        let expanded = d.language_focus.is_some();
        let hot = expanded || u.hover == Target::LanguageMenu;
        self.shape(
            box_at(LANG_X, LANG_Y, LANG_W, LANG_ROW),
            8.,
            WHITE,
            Some(if hot { BLUE } else { LINE }),
        );
        self.center(
            "\u{e774}",
            box_at(LANG_X + 6, LANG_Y, 26, LANG_ROW),
            SYMBOL,
            if hot { BLUE } else { SUB },
        );
        self.text(
            d.data.language.native_name(),
            box_at(LANG_X + 37, LANG_Y, LANG_W - 64, LANG_ROW),
            TEXT,
            INK,
        );
        let x = LANG_X + LANG_W - 18;
        let y = LANG_Y + LANG_ROW / 2;
        let dy = if expanded { -2 } else { 2 };
        self.line((x - 4, y - dy), (x, y + dy), SUB, 1.4);
        self.line((x, y + dy), (x + 4, y - dy), SUB, 1.4);

        if let Some((top, rows)) = d.language_rows() {
            let height = LANG_ROW * rows.len() as i32;
            self.shape(
                box_at(LANG_X, top - 4, LANG_W, height + 8),
                9.,
                WHITE,
                Some(0xcbd9e6),
            );
            for (slot, i) in rows.enumerate() {
                let language = crate::i18n::Language::ALL[i];
                let active = d.data.language == language;
                let y = top + slot as i32 * LANG_ROW;
                let highlighted = match u.hover {
                    Target::Language(hover) => hover == language,
                    _ => d.language_focus == Some(i),
                };
                if highlighted {
                    self.shape(box_at(LANG_X + 4, y, LANG_W - 8, LANG_ROW), 6., SOFT, None);
                }
                if active {
                    self.center(
                        "\u{e73e}",
                        box_at(LANG_X + 6, y, 26, LANG_ROW),
                        SYMBOL,
                        BLUE,
                    );
                }
                self.text(
                    language.native_name(),
                    box_at(LANG_X + 37, y, LANG_W - 45, LANG_ROW),
                    TEXT,
                    if active { BLUE } else { INK },
                );
            }
        }
    }
    pub(super) fn options(&mut self, u: &Ui, d: &Draft) {
        let page = d.page;
        let button = |p: &mut Self, t: Target, label: &str, x, y, w| {
            let primary = matches!(t, Target::Done | Target::Confirm);
            let hot = u.hover == t;
            let rect = box_at(x, y, w, 38);
            p.shape(
                rect,
                8.,
                match (primary, hot) {
                    (true, true) => 0x2d5b84,
                    (true, false) => BLUE,
                    (false, true) => SOFT,
                    _ => WHITE,
                },
                if primary { None } else { Some(LINE) },
            );
            p.center(
                label,
                rect,
                EMPH,
                if primary {
                    WHITE
                } else if hot {
                    BLUE
                } else {
                    INK
                },
            );
        };
        self.shape(box_at(0, 0, 188, 548), 0., 0xf5f7fb, None);
        self.line((188, 0), (188, 548), LINE, 1.);
        self.logo();
        self.text("Popik", box_at(65, 18, 118, 36), HERO, INK);
        self.text(
            crate::i18n::Msg::General.text(),
            box_at(24, 65, 135, 22),
            MINI,
            SUB,
        );
        self.text(
            crate::i18n::Msg::Storage.text(),
            box_at(24, 265, 135, 22),
            MINI,
            SUB,
        );
        self.text(
            &format!(
                "{}{}",
                crate::i18n::Msg::Version.text(),
                env!("CARGO_PKG_VERSION")
            ),
            box_at(24, 500, 140, 28),
            MINI,
            SUB,
        );
        for ((p, name), icon) in TABS.into_iter().zip([
            "\u{e8a7}", "\u{e7f4}", "\u{e765}", "\u{e756}", "\u{e721}", "\u{e734}", "\u{e8b7}",
        ]) {
            let y = p.y();
            let selected = page == p;
            let c = if selected { BLUE } else { 0x43516a };
            if selected || u.hover == Target::Tab(p) {
                self.shape(
                    box_at(12, y, 164, 42),
                    9.,
                    if selected { 0xe0eef8 } else { 0xeef1f6 },
                    None,
                );
            }
            if selected {
                self.shape(box_at(12, y + 11, 3, 20), 1.5, BLUE, None);
            }
            self.center(icon, box_at(23, y, 28, 42), SYMBOL, c);
            self.text(
                name.text(),
                box_at(59, y, 110, 42),
                if selected { EMPH } else { TEXT },
                c,
            );
        }
        self.text(
            TABS[page as usize].1.text(),
            box_at(LEFT, 18, 300, 40),
            HERO,
            INK,
        );
        if d.form.is_none() {
            self.language_picker(u, d);
        }
        self.line((766, 28), (778, 40), SUB, 1.6);
        self.line((766, 40), (778, 28), SUB, 1.6);
        if let Some(form) = &d.form {
            self.text(
                if form.index.is_none() {
                    crate::i18n::Msg::NewCommand.text()
                } else {
                    crate::i18n::Msg::EditCommand.text()
                },
                box_at(LEFT, 74, 520, 30),
                TITLE,
                INK,
            );
            self.text(
                crate::i18n::Msg::CommandName.text(),
                box_at(LEFT, 115, 500, 26),
                EMPH,
                SUB,
            );
            self.shape(box_at(LEFT, 148, 566, 48), 8., WHITE, Some(BLUE));
            self.text(
                crate::i18n::Msg::Program.text(),
                box_at(LEFT, 218, 520, 26),
                EMPH,
                SUB,
            );
            self.shape(box_at(LEFT, 250, 446, 46), 8., TINT, None);
            self.text(
                &form.path.to_string_lossy(),
                box_at(230, 250, 420, 46),
                TEXT,
                INK,
            );
            button(
                self,
                Target::Browse,
                crate::i18n::Msg::Browse.text(),
                674,
                254,
                108,
            );
            button(
                self,
                Target::Back,
                crate::i18n::Msg::Back.text(),
                573,
                336,
                96,
            );
            button(
                self,
                Target::Confirm,
                crate::i18n::Msg::Confirm.text(),
                680,
                336,
                102,
            );
            self.text(
                crate::i18n::Msg::ConfirmTip.text(),
                box_at(LEFT, 399, 550, 26),
                MINI,
                SUB,
            );
        } else {
            let desc = match page {
                Page::Layout | Page::Behavior => "",
                Page::Keys => crate::i18n::Msg::KeyTip.text(),
                Page::Commands => crate::i18n::Msg::CommandTip.text(),
                Page::Folders => "",
                Page::Managers => {
                    if u.paused {
                        crate::i18n::Msg::Paused.text()
                    } else {
                        crate::i18n::Msg::ManagerTip.text()
                    }
                }
                Page::Favorites => "",
            };
            self.text(desc, box_at(LEFT, 64, 565, 32), TEXT, SUB);
            if page == Page::Layout {
                for (i, y) in CARD_TOP.into_iter().enumerate() {
                    let attached = i == 1;
                    self.text(
                        if attached {
                            crate::i18n::Msg::Companion.text()
                        } else {
                            crate::i18n::Msg::MainSearch.text()
                        },
                        box_at(LEFT, y - 40, 116, 32),
                        TITLE,
                        INK,
                    );
                    self.text(
                        if attached {
                            crate::i18n::Msg::AttachTip.text()
                        } else {
                            crate::i18n::Msg::WakeTip.text()
                        },
                        box_at(332, y - 40, 360, 32),
                        MINI,
                        SUB,
                    );
                    if attached {
                        self.switch(742, y - 35, d.data.companion.enabled);
                    }
                    for (m, left) in [(Mode::Quick, LEFT), (Mode::Files, 506)] {
                        let chosen = m
                            == if attached {
                                d.data.companion.mode
                            } else {
                                d.data.mode
                            };
                        let hot = u.hover == Target::Choice(attached, m);
                        let (title, sub) = match (attached, m) {
                            (false, Mode::Quick) => (
                                crate::i18n::Msg::Quick.text(),
                                crate::i18n::Msg::QuickTip.text(),
                            ),
                            (false, Mode::Files) => (
                                crate::i18n::Msg::List.text(),
                                crate::i18n::Msg::ListTip.text(),
                            ),
                            (true, Mode::Quick) => (
                                crate::i18n::Msg::Bottom.text(),
                                crate::i18n::Msg::BottomTip.text(),
                            ),
                            (true, Mode::Files) => (
                                crate::i18n::Msg::Side.text(),
                                crate::i18n::Msg::SideTip.text(),
                            ),
                        };
                        self.shape(
                            box_at(left, y, 276, 145),
                            11.,
                            if chosen { 0xf5f8ff } else { WHITE },
                            Some(if chosen || hot { BLUE } else { LINE }),
                        );
                        let (a, b, top) = (left + 10, 256, y + 8);
                        self.shape(
                            box_at(a, top, b, 82),
                            7.,
                            if chosen { 0xe3eff8 } else { TINT },
                            None,
                        );
                        let xx = a + 18;
                        let ww = b - 36;
                        if attached {
                            let host_w = if m == Mode::Quick { ww } else { ww * 55 / 100 };
                            self.shape(box_at(xx, top + 9, host_w, 47), 4., WHITE, None);
                            self.shape(
                                box_at(xx + 6, top + 16, host_w - 12, 5),
                                2.,
                                0xe2e8f4,
                                None,
                            );
                            for row in 0..3 {
                                self.shape(
                                    box_at(xx + 7, top + 27 + row * 8, host_w * 2 / 3 - row * 7, 3),
                                    1.,
                                    0xcbd6e8,
                                    None,
                                );
                            }
                            let (x, y, sw, sh) = if m == Mode::Quick {
                                (xx, top + 60, ww, 16)
                            } else {
                                (xx + host_w + 5, top + 9, ww - host_w - 5, 47)
                            };
                            self.shape(box_at(x, y, sw, sh), 4., WHITE, Some(BLUE));
                            self.circle(x + 9, y + 7, 2.6, BLUE, 1.2);
                            self.line((x + 11, y + 9), (x + 13, y + 11), BLUE, 1.);
                            self.shape(box_at(x + 18, y + 6, sw / 2, 3), 1., 0xb2cee5, None);
                            if m == Mode::Files {
                                for row in 0..3 {
                                    self.shape(
                                        box_at(x + 6, y + 17 + row * 9, sw - 14 - row * 4, 4),
                                        1.,
                                        0xcedaf4,
                                        None,
                                    );
                                }
                            }
                        } else {
                            let yy = if m == Mode::Quick { top + 31 } else { top + 10 };
                            self.shape(
                                box_at(xx, yy + 2, ww, if m == Mode::Quick { 24 } else { 65 }),
                                5.,
                                0xd4dcea,
                                None,
                            );
                            self.shape(
                                box_at(xx, yy, ww, if m == Mode::Quick { 24 } else { 65 }),
                                5.,
                                WHITE,
                                None,
                            );
                            self.circle(xx + 12, yy + 11, 3.3, BLUE, 1.4);
                            self.line((xx + 14, yy + 13), (xx + 17, yy + 16), BLUE, 1.);
                            self.shape(box_at(xx + 24, yy + 10, ww / 3, 4), 2., 0xd6deeb, None);
                            if m == Mode::Files {
                                self.line((xx + 1, yy + 21), (xx + ww - 1, yy + 21), LINE, 1.);
                                for i in 0..3 {
                                    let y = yy + 26 + i * 13;
                                    self.shape(
                                        box_at(xx + 10, y, 7, 8),
                                        1.5,
                                        [0xebae45, 0x759ec4, 0x42b996][i as usize],
                                        None,
                                    );
                                    self.shape(
                                        box_at(xx + 24, y + 2, ww / 4 - i * 3, 4),
                                        2.,
                                        0xa9bbd7,
                                        None,
                                    );
                                    self.shape(
                                        box_at(xx + ww / 2, y + 2, ww / 3, 4),
                                        2.,
                                        LINE,
                                        None,
                                    );
                                }
                            }
                        }

                        self.text(title, box_at(left + 15, y + 92, 225, 26), EMPH, INK);
                        self.text(sub, box_at(left + 15, y + 116, 250, 22), MINI, SUB);
                        self.circle(
                            left + 252,
                            y + 108,
                            7.5,
                            if chosen { BLUE } else { 0xbac6d7 },
                            1.5,
                        );
                        if chosen {
                            self.circle(left + 252, y + 108, 4.3, BLUE, 0.);
                        }
                    }
                }
            } else if page == Page::Behavior {
                use crate::i18n::Msg;
                self.text(
                    Msg::StartPosition.text(),
                    box_at(LEFT, 63, 552, 34),
                    TITLE,
                    INK,
                );
                self.text(
                    Msg::FileBehavior.text(),
                    box_at(LEFT, 232, 552, 34),
                    TITLE,
                    INK,
                );
                for (i, (title, hint)) in [
                    (Msg::Centered, Msg::CenteredHint),
                    (Msg::Remember, Msg::RememberHint),
                    (Msg::AutoHide, Msg::AutoHideHint),
                    (Msg::KeepOpen, Msg::KeepOpenHint),
                    (Msg::Pin, Msg::PinHint),
                ]
                .into_iter()
                .enumerate()
                {
                    let y = WINDOW_ROWS[i];
                    let active = if i < 2 {
                        d.data.remember_position == (i == 1)
                    } else {
                        d.data.file_window == crate::settings::FileWindow::MODES[i - 2]
                    };
                    let hot = u.hover == Target::Behavior(i);
                    self.shape(
                        box_at(LEFT, y, 566, 56),
                        9.,
                        if active {
                            SOFT
                        } else if hot {
                            TINT
                        } else {
                            WHITE
                        },
                        Some(if active || hot { BLUE } else { LINE }),
                    );
                    self.circle(LEFT + 24, y + 28, 7., if active { BLUE } else { SUB }, 1.4);
                    if active {
                        self.circle(LEFT + 24, y + 28, 4., BLUE, 0.);
                    }
                    self.text(title.text(), box_at(LEFT + 46, y + 5, 505, 23), EMPH, INK);
                    self.text(hint.text(), box_at(LEFT + 46, y + 28, 505, 22), MINI, SUB);
                    if d.focus == i {
                        self.shape(box_at(LEFT + 1, y + 18, 3, 20), 1., BLUE, None);
                    }
                }
            } else if page == Page::Managers {
                self.begin_list(d);
                for i in d.visible() {
                    let a = &crate::providers::ADAPTERS[i];
                    let y = d.row_y(i);
                    let hot = u.hover == Target::Toggle(i);
                    self.shape(
                        box_at(LEFT, y, 566, 54),
                        8.,
                        if hot { SOFT } else { WHITE },
                        Some(if d.focus == i { BLUE } else { LINE }),
                    );
                    self.text(
                        if i == 0 {
                            crate::i18n::Msg::Explorer.text()
                        } else {
                            a.name
                        },
                        box_at(LEFT + 14, y + 4, 458, 24),
                        EMPH,
                        INK,
                    );
                    self.text(a.hint.text(), box_at(LEFT + 14, y + 27, 465, 22), MINI, SUB);
                    self.switch(725, y + 16, d.data.managers.enabled(i));
                }
                self.end_list(d);
            } else if page == Page::Folders {
                self.index_page(u, d);
                button(
                    self,
                    Target::Reindex,
                    if u.busy {
                        crate::i18n::Msg::Working.text()
                    } else {
                        crate::i18n::Msg::Rebuild.text()
                    },
                    650,
                    65,
                    122,
                );
            } else {
                if page == Page::Favorites {
                    for (files, x, label) in [
                        (false, LEFT, crate::i18n::Msg::Folders.text()),
                        (true, 322, crate::i18n::Msg::Files.text()),
                    ] {
                        let selected = d.favorite_files == files;
                        let n = d
                            .data
                            .favorites
                            .iter()
                            .filter(|f| f.folder != files)
                            .count();
                        let r = box_at(x, 68, 100, 36);
                        if selected || u.hover == Target::FavoriteFiles(files) {
                            self.shape(r, 8., if selected { SOFT } else { TINT }, None);
                        }
                        self.center(
                            &format!("{label}  {n}"),
                            r,
                            EMPH,
                            if selected { BLUE } else { SUB },
                        );
                    }
                    self.right(
                        crate::i18n::Msg::ShowWindows.text(),
                        box_at(568, 68, 162, 36),
                        TEXT,
                        SUB,
                    );
                    self.switch(742, 75, d.data.show_windows);
                }
                if d.count() == 0 {
                    self.center(
                        if page == Page::Commands {
                            crate::i18n::Msg::CommandEmpty.text()
                        } else {
                            crate::i18n::Msg::StarEmpty.text()
                        },
                        box_at(LEFT, 234, 566, 40),
                        TEXT,
                        SUB,
                    );
                }
                self.begin_list(d);
                for i in d.visible() {
                    let y = d.row_y(i);
                    let hot = matches!(u.hover,Target::Edit(n)|Target::Remove(n)|Target::Record(n)|Target::Toggle(n) if n==i);
                    self.shape(
                        box_at(LEFT, y, 566, 56),
                        9.,
                        if hot || d.recording == Some(i) {
                            SOFT
                        } else {
                            0xf7f9fc
                        },
                        if d.focus == i { Some(0xd4e1fa) } else { None },
                    );
                    let mut pair = |title: &str, desc: &str| {
                        self.text(title, box_at(232, y + 6, 390, 22), EMPH, INK);
                        self.text(desc, box_at(232, y + 28, 390, 22), MINI, SUB);
                    };
                    match page {
                        Page::Keys => {
                            pair(
                                keys::LABELS[i].text(),
                                if i == 0 {
                                    crate::i18n::Msg::Global.text()
                                } else {
                                    crate::i18n::Msg::InSearch.text()
                                },
                            );
                            let rect = box_at(546, y + 10, 220, 36);
                            self.shape(
                                rect,
                                7.,
                                WHITE,
                                Some(if d.recording == Some(i) { BLUE } else { LINE }),
                            );
                            let label = d.data.keys.bindings[i].label();
                            self.center(
                                if d.recording == Some(i) {
                                    crate::i18n::Msg::Record.text()
                                } else {
                                    &label
                                },
                                rect,
                                EMPH,
                                BLUE,
                            );
                        }
                        Page::Commands => {
                            let a = &d.data.commands.0[i];
                            pair(&a.keyword, &a.path.to_string_lossy());
                            self.center(
                                crate::i18n::Msg::Edit.text(),
                                box_at(650, y, 64, 56),
                                MINI,
                                BLUE,
                            );
                        }
                        Page::Favorites => {
                            let path = &d.favorites().nth(i).unwrap().1.path;
                            pair(
                                &path
                                    .file_name()
                                    .unwrap_or(path.as_os_str())
                                    .to_string_lossy(),
                                &path.to_string_lossy(),
                            );
                        }
                        _ => {}
                    }
                    if page != Page::Keys
                        && (i > 0 || matches!(page, Page::Commands | Page::Favorites))
                    {
                        self.center(
                            crate::i18n::Msg::Remove.text(),
                            box_at(715, y, 64, 56),
                            MINI,
                            if u.hover == Target::Remove(i) {
                                0xc03245
                            } else {
                                SUB
                            },
                        );
                    }
                }
                self.end_list(d);
            }
            self.line((188, 479), (810, 479), LINE, 1.);
            if page.collection() {
                let label = match page {
                    Page::Commands => crate::i18n::Msg::PlusCommand.text(),
                    Page::Folders => {
                        if d.excluding {
                            crate::i18n::Msg::PlusExclude.text()
                        } else {
                            crate::i18n::Msg::PlusFolder.text()
                        }
                    }
                    _ => {
                        if d.favorite_files {
                            crate::i18n::Msg::PlusFile.text()
                        } else {
                            crate::i18n::Msg::PlusStar.text()
                        }
                    }
                };
                button(self, Target::Add, label, LEFT, FOOTER, 142);
                if page == Page::Folders && d.priority {
                    button(
                        self,
                        Target::RuleFile,
                        crate::i18n::Msg::RuleFile.text(),
                        366,
                        FOOTER,
                        112,
                    );
                    button(
                        self,
                        Target::Reset,
                        crate::i18n::Msg::Restore.text(),
                        486,
                        FOOTER,
                        94,
                    );
                }
            } else if page == Page::Keys {
                button(
                    self,
                    Target::Reset,
                    crate::i18n::Msg::Restore.text(),
                    LEFT,
                    FOOTER,
                    142,
                );
            }
            button(
                self,
                Target::Cancel,
                crate::i18n::Msg::Cancel.text(),
                590,
                FOOTER,
                90,
            );
            button(
                self,
                Target::Done,
                crate::i18n::Msg::Save.text(),
                690,
                FOOTER,
                92,
            );
        }
        if let Some(err) = d.error {
            self.text(err, box_at(LEFT, 450, 565, 28), MINI, 0xbc3546);
        }
    }
}
