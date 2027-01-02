//! Search-session transitions shared by the main popup and the attached picker.
//! No window messages or painting here. The window procedure handles invalidation.
use super::*;

impl Ui {
    pub(super) fn search_input(&self) -> SearchInput {
        if self.query.term.trim().is_empty() {
            SearchInput::Empty
        } else if self.shared.read().unwrap().hide_categories {
            SearchInput::Plain
        } else {
            SearchInput::WithCategories
        }
    }

    fn prepend_commands(&mut self) {
        if self.dock.is_none()
            && matches!(
                self.query.category,
                search::Category::All | search::Category::App
            )
            && !self.query.term.trim().is_empty()
        {
            self.shared
                .read()
                .unwrap()
                .commands
                .prepend(&self.query.term, &mut self.hits);
        }
    }

    pub(super) fn row_hit(&self, target: Target) -> Option<search::Hit> {
        match target {
            Target::Row(i) | Target::Locate(i) => self.hits.get(i),
            _ => None,
        }
    }

    pub(super) fn matches_press(&self, target: Target, pressed: Option<&search::Hit>) -> bool {
        pressed
            .zip(self.row_hit(target))
            .is_some_and(|(old, hit)| old.same_target(&hit))
    }
    pub(super) fn current_hit(&self) -> Option<search::Hit> {
        if self.selection_lost {
            None
        } else {
            self.hits.get(self.selected)
        }
    }
    pub(super) fn building(&self) -> bool {
        self.busy && self.index.state == search::CacheState::Building
    }
    pub(super) fn begin_rebuild(&mut self) {
        self.busy = true;
        self.partial = false;
        self.count = 0;
        self.index.state = search::CacheState::Building;
        self.hits = Default::default();
        let _ = self.search.tx.send(search::Request::Refresh);
        self.issue();
    }
    pub(super) fn issue(&mut self) {
        if self.search_input() != SearchInput::WithCategories {
            self.query.category = search::Category::All;
        }
        self.query.attached = self.dock.is_some();
        self.query.min_bytes = self.shared.read().unwrap().search_min_bytes;
        self.pending = true;
        if let Some(d) = &mut self.dock {
            d.failed = false;
        }
        self.shelf.save_error = None;
        self.hits = Default::default();
        if !self.building() {
            self.prepend_commands();
        }
        self.selected = 0;
        self.selection_lost = false;
        self.offset = 0;
        self.rebuild_home();
        self.hover = Target::None;
        self.search.find(self.query.clone());
    }
    pub(super) fn select(&mut self, at: usize) {
        // An arrow key on a temporarily empty list cannot confirm a future row.
        if !self.hits.is_empty() {
            self.selection_lost = false;
        }
        self.selected = at.min(self.hits.len().saturating_sub(1));
        if self.layout.rows > 0 && !self.hits.is_empty() {
            let row = self.row(self.selected);
            self.offset = self
                .offset
                .min(if self.selected == 0 { 0 } else { row })
                .max((row + 1).saturating_sub(self.layout.rows));
        }
        self.scroll(self.offset);
        self.hover = Target::None;
    }
    pub(super) fn scroll(&mut self, offset: usize) {
        let rows = self.layout.rows;
        if rows == 0 {
            return;
        }
        self.offset = offset.min(self.visual_len().saturating_sub(rows));
        let last = self.offset + rows - 1;
        let row = self.row(self.selected).clamp(self.offset, last);
        if let Some(i) = self.item(row).or_else(|| {
            if row == self.offset {
                self.item(row + 1)
            } else {
                self.item(row - 1)
            }
        }) {
            self.selected = i;
        }
    }

    pub(super) fn receive(&mut self) -> bool {
        let mut changed = false;
        while let Ok(r) = self.search.rx.try_recv() {
            if !self.search.current(&r) {
                continue;
            }
            changed = true;
            self.count = r.count;
            self.index = r.index;
            if let Some(d) = self.preferences.as_mut()
                && !Arc::ptr_eq(&d.sources, &self.index.sources)
            {
                d.sources = self.index.sources.clone();
                if d.page == Page::Folders {
                    d.reveal()
                }
            }
            self.busy = r.busy;
            self.partial = r.partial;
            if let Some(hits) = r.hits
                && r.query == self.query
                && !self.home()
            {
                self.replace_hits(hits);
            }
        }
        changed
    }

    pub(super) fn replace_hits(&mut self, hits: search::Hits) {
        let previous = (!self.pending && !self.selection_lost)
            .then(|| self.hits.get(self.selected))
            .flatten();
        self.hits = hits;
        self.prepend_commands();
        self.pending = false;
        if let Some(prev) = previous {
            if let Some(i) = self.hits.relocated(&prev, self.selected) {
                self.offset = i.saturating_sub(self.selected.saturating_sub(self.offset));
                self.selected = i;
            } else {
                self.selection_lost = true;
            }
        }
        self.selected = self.selected.min(self.hits.len().saturating_sub(1));
    }
}
