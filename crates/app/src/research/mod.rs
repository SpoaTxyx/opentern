//! Research's pages and the row of tabs that switches between them.

use crate::app::App;
use crate::i18n::{nt, tr};
use crate::theme::Theme;
use crate::widgets as w;
use egui::{Align, Layout, Rect, Ui, pos2, vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Page {
    /// What matters at a glance (`front.rs`).
    #[default]
    Front,
    World,
    /// Sectors and stocks as a table.
    Table,
    Charts,
    Map,
}

impl Page {
    pub const ALL: [Page; 5] = [Page::Front, Page::World, Page::Table, Page::Charts, Page::Map];

    pub fn title(self) -> &'static str {
        match self {
            Page::Front => nt!("Summary"),
            Page::World => nt!("World"),
            Page::Table => nt!("Sectors"),
            Page::Charts => nt!("Charts"),
            Page::Map => nt!("Heatmap"),
        }
    }
}

#[derive(Default)]
pub struct Research {
    pub page: Page,
}

const TABS_H: f32 = 44.0;

impl App {
    pub(crate) fn research_area(&mut self, ui: &mut Ui, t: &Theme) {
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0, t.bg);
        let head = Rect::from_min_size(area.min, vec2(area.width(), TABS_H));
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(head.shrink2(vec2(10.0, 0.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        c.set_clip_rect(head.intersect(ui.clip_rect()));
        let tabs = Page::ALL.map(|p| (p, tr(p.title())));
        w::segmented_within(&mut c, t, &mut self.research.page, &tabs, head.width() - 20.0);
        let body = Rect::from_min_max(pos2(area.left(), head.bottom()), area.max);
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(body));
        c.set_clip_rect(body.intersect(ui.clip_rect()));
        match self.research.page {
            Page::Front => self.front_page(&mut c, t),
            Page::World => self.world_page(&mut c, t),
            Page::Table => self.table_page(&mut c, t),
            Page::Charts | Page::Map => self.research_page(&mut c, t),
        }
        self.research_escape(&c);
    }
}
