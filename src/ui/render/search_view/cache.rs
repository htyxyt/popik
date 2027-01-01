use super::*;
use crate::{search::Highlights, settings::Settings};
use std::sync::Arc;

#[derive(Default)]
pub(in crate::ui) struct VisibleRows {
    term: String,
    highlights: Highlights,
    slots: Vec<Option<Row>>,
    star: Option<(Hit, Arc<Settings>, bool)>,
}

pub(super) struct Row {
    pub hit: Hit,
    pub title: String,
    pub path: String,
    pub name_spans: Vec<(usize, usize)>,
    pub path_spans: Vec<(usize, usize)>,
    pub icon: (Icon, u32),
    pub details: Option<(String, String)>,
}

impl VisibleRows {
    pub(super) fn prepare(&mut self, term: &str, rows: usize) {
        if self.term != term {
            self.term = term.to_owned();
            self.highlights = Highlights::new(term);
            self.slots.clear();
            self.star = None;
        }
        // Bound retained records by the viewport, including partially visible edges.
        self.slots.resize_with(rows + 2, || None);
    }

    pub(super) fn starred(&mut self, u: &Ui, hit: &Hit) -> bool {
        let saved = u.shared.read().unwrap().clone();
        if let Some((prev, config, value)) = &self.star
            && prev.same(hit)
            && Arc::ptr_eq(config, &saved)
        {
            return *value;
        }
        let value = saved.favorite_index(&hit.path()).is_some();
        self.star = Some((hit.clone(), saved, value));
        value
    }

    pub(super) fn get(&mut self, i: usize, hit: Hit, details: bool) -> &Row {
        let index = i % self.slots.len();
        let slot = &mut self.slots[index];
        let details = details && hit.kind() != Kind::Command;
        // The same path can acquire new metadata while the query is unchanged.
        if slot
            .as_ref()
            .is_some_and(|r| !r.hit.same(&hit) || r.details.is_some() != details)
        {
            *slot = None;
        }
        slot.get_or_insert_with(|| {
            let title = hit.title().into_owned();
            let path = if hit.kind() == Kind::Command {
                hit.path().to_string_lossy().into_owned()
            } else {
                hit.parent().to_string_lossy().into_owned()
            };
            Row {
                name_spans: self.highlights.spans(&title, false),
                path_spans: self.highlights.spans(&path, true),
                icon: file_icon(&hit),
                details: details.then(|| (date(hit.modified()), size(hit.size()))),
                title,
                path,
                hit,
            }
        })
    }
}

#[test]
fn visible_rows_follow_query_record_and_columns() {
    let mut rows = VisibleRows::default();
    let hit = Hit::new(r"C:\目录\实验报告.PDF".into(), false, 0, 15);
    rows.prepare("sybg", 3);
    assert_eq!(rows.get(0, hit.clone(), false).name_spans, [(0, 12)]);
    assert_eq!(
        rows.get(0, hit.clone(), true).details.as_ref().unwrap().1,
        "15 B"
    );
    rows.prepare("报告", 3);
    assert_eq!(rows.get(0, hit.clone(), true).name_spans, [(6, 12)]);
    let new = Hit::new(hit.path(), false, 0, 30);
    assert_eq!(rows.get(0, new, true).details.as_ref().unwrap().1, "30 B");
    for i in 0..100 {
        rows.get(i, hit.clone(), false);
    }
    assert_eq!(rows.slots.len(), 5);
}
