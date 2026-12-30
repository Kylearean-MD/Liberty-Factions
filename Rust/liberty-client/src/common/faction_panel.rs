//! Liberty-Factions: draws the faction report over the game. Ctrl+F12 turns it on and off, and `panel = true` under
//! `[Factions]` in Liberty.ini starts with it on.

use crate::common::DisplayManager;
use crate::common::ResourceStrings;
use crate::common::TextLook;
use crate::common::TextMesh;
use crate::common::text_atlas_generation;
use crate::common::text_color;
use epaint::Color32;
use liberty_engine::cameras::ViewPane;
use liberty_game::common::ReputationGroupId;
use liberty_game::common::StringId;
use liberty_game::content::FactionReport;
use liberty_game::content::Influence;
use liberty_game::content::ReportLine;
use liberty_game::content::ReportTone;
use liberty_game::server::Reputations;
use liberty_platform::Keyboard;
use liberty_platform::Settings;
use liberty_platform::VirtualKey;
use liberty_platform::clock;
use liberty_platform::fonts;
use liberty_platform::fonts::FontStyle;
use liberty_platform::interop::Rect;
use liberty_rendering::interop::RenderHost;
use std::cell::RefCell;

const UPDATE_SECONDS: f64 = 0.25;
const TOGGLE_KEY: VirtualKey = VirtualKey(0x7B);
const FONT_FACE: &str = "Arial Unicode MS";
const FONT_HEIGHT: f32 = 0.018;
const SMALLEST_FONT_HEIGHT: i32 = 12;
/// How far down the window the panel starts, clear of the navigation bar.
const TOP: f32 = 0.12;
const BACKGROUND_ALPHA: u8 = 170;
const NAME_LENGTH: i32 = 64;

thread_local! {
    static PANEL: RefCell<FactionPanel> = RefCell::new(FactionPanel::new());
}

pub struct FactionPanel {
    open: bool,
    key_down: bool,
    updated: f64,
    lines: Vec<ReportLine>,
    mesh: TextMesh,
    built: (ViewPane, u32),
    stale: bool,
}

impl FactionPanel {
    fn new() -> Self {
        FactionReport::set_namer(faction_name);
        Self {
            open: Settings::flag(Influence::SECTION, "panel", false),
            key_down: false,
            updated: f64::NEG_INFINITY,
            lines: Vec::new(),
            mesh: TextMesh::default(),
            built: Default::default(),
            stale: true,
        }
    }
    /// Call once a frame, after everything else is drawn.
    pub fn draw() {
        PANEL.with(|panel| {
            if let Ok(mut panel) = panel.try_borrow_mut() {
                panel.read_key();
                if panel.open {
                    panel.draw_open();
                }
            }
        });
    }
    fn read_key(&mut self) {
        let down = Keyboard::is_down(TOGGLE_KEY) && Keyboard::is_down(VirtualKey::Control);
        if down && !self.key_down {
            self.open = !self.open;
            self.updated = f64::NEG_INFINITY;
        }
        self.key_down = down;
    }
    fn draw_open(&mut self) {
        if !RenderHost::started() {
            return;
        }
        let now = clock::timestamp();
        if now - self.updated >= UPDATE_SECONDS {
            self.updated = now;
            let lines = FactionReport::lines();
            if lines != self.lines {
                self.lines = lines;
                self.stale = true;
            }
        }
        let pane = DisplayManager::window_pane();
        if self.stale || self.built != (pane, text_atlas_generation()) {
            self.build(pane);
        }
        let pipeline = RenderHost::pipeline();
        let (mut x, mut y, mut width, mut height) = (0, 0, 0, 0);
        pipeline
            .borrow()
            .get_viewport(&mut x, &mut y, &mut width, &mut height);
        pipeline.borrow_mut().set_viewport(
            pane.left,
            pane.top,
            pane.right - pane.left + 1,
            pane.bottom - pane.top + 1,
        );
        self.mesh.draw();
        pipeline.borrow_mut().set_viewport(x, y, width, height);
    }
    fn build(&mut self, pane: ViewPane) {
        self.mesh.clear();
        let height = ((DisplayManager::layout_height() as f32 * FONT_HEIGHT).round() as i32)
            .max(SMALLEST_FONT_HEIGHT);
        let font = fonts::Font::get(&FontStyle {
            face: FONT_FACE.to_string(),
            height: -height,
            ..FontStyle::default()
        });
        let gap = height / 2;
        let lines: Vec<(ReportTone, Vec<Vec<u16>>)> = self
            .lines
            .iter()
            .map(|line| {
                let cells = line.cells.iter();
                (
                    line.tone,
                    cells.map(|cell| cell.encode_utf16().collect()).collect(),
                )
            })
            .collect();
        let sizes: Vec<Vec<i32>> = lines
            .iter()
            .map(|(_, cells)| cells.iter().map(|cell| font.extent(cell) + gap).collect())
            .collect();
        let (columns, width) = column_widths(&sizes);
        let line_height = font.metrics().height;
        let top = pane.top + ((pane.bottom - pane.top) as f32 * TOP) as i32;
        let area = Rect {
            left: (pane.right - gap - width).max(pane.left),
            top,
            right: pane.right,
            bottom: top + gap + line_height * lines.len() as i32,
        };
        self.mesh
            .rect(area, TextLook::Tile, text_color(0, 0, 0, BACKGROUND_ALPHA));
        for (index, (tone, cells)) in lines.iter().enumerate() {
            let mut x = area.left + gap;
            let y = area.top + gap / 2 + line_height * index as i32;
            for (cell, column) in cells.iter().zip(&columns) {
                self.mesh
                    .text(&font, [x, y], cell, TextLook::Tile, color(*tone), area);
                x += column;
            }
        }
        self.built = (pane, text_atlas_generation());
        self.stale = false;
    }
}

/// The width of each column, and of the whole panel. A line of one cell widens only the panel.
fn column_widths(sizes: &[Vec<i32>]) -> (Vec<i32>, i32) {
    let mut columns: Vec<i32> = Vec::new();
    let mut widest = 0;
    for line in sizes {
        if let [only] = line[..] {
            widest = widest.max(only);
            continue;
        }
        for (column, &size) in line.iter().enumerate() {
            match columns.get_mut(column) {
                Some(width) => *width = (*width).max(size),
                None => columns.push(size),
            }
        }
    }
    let width = widest.max(columns.iter().sum());
    if columns.is_empty() {
        columns.push(widest);
    }
    (columns, width)
}

fn color(tone: ReportTone) -> Color32 {
    match tone {
        ReportTone::Title => Color32::from_rgb(140, 190, 255),
        ReportTone::Plain => Color32::from_rgb(220, 235, 255),
        ReportTone::Friendly => Color32::from_rgb(130, 230, 130),
        ReportTone::Hostile => Color32::from_rgb(255, 120, 110),
        ReportTone::Fleeing => Color32::from_rgb(255, 215, 90),
    }
}

fn faction_name(faction: ReputationGroupId) -> String {
    let mut name = StringId::None;
    Reputations::get_short_group_name(faction, &mut name);
    if name == StringId::None {
        return String::new();
    }
    ResourceStrings::load(name, NAME_LENGTH)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_text_does_not_widen_the_columns() {
        let sizes = [vec![300], vec![50, 20, 10], vec![40, 30]];
        assert_eq!(column_widths(&sizes), (vec![50, 30, 10], 300));
    }
    #[test]
    fn text_alone_still_has_a_column() {
        assert_eq!(column_widths(&[vec![80], vec![120]]), (vec![120], 120));
    }
}
