//! Liberty-Factions: a box of text over the game, for the debug panel and the notices.

use crate::common::DisplayManager;
use crate::common::TextLook;
use crate::common::TextMesh;
use crate::common::text_atlas_generation;
use crate::common::text_color;
use epaint::Color32;
use liberty_engine::cameras::ViewPane;
use liberty_game::content::ReportLine;
use liberty_game::content::ReportTone;
use liberty_platform::fonts;
use liberty_platform::fonts::FontStyle;
use liberty_platform::interop::Rect;
use liberty_rendering::interop::RenderHost;

const FONT_FACE: &str = "Arial Unicode MS";
const SMALLEST_FONT_HEIGHT: i32 = 12;

/// Where the box is and how it looks. The sizes are parts of the window's height.
pub(crate) struct FactionTextPlace {
    pub top: f32,
    pub font_height: f32,
    pub centered: bool,
    pub background: u8,
}

pub(crate) struct FactionText {
    place: FactionTextPlace,
    lines: Vec<ReportLine>,
    mesh: TextMesh,
    built: Option<(ViewPane, u32)>,
}

impl FactionText {
    pub fn new(place: FactionTextPlace) -> Self {
        Self {
            place,
            lines: Vec::new(),
            mesh: TextMesh::default(),
            built: None,
        }
    }
    pub fn set_lines(&mut self, lines: Vec<ReportLine>) {
        if lines != self.lines {
            self.lines = lines;
            self.built = None;
        }
    }
    /// Call after everything else in the frame is drawn.
    pub fn draw(&mut self) {
        if !RenderHost::started() || self.lines.is_empty() {
            return;
        }
        let pane = DisplayManager::window_pane();
        if self.built != Some((pane, text_atlas_generation())) {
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
        let height = ((DisplayManager::layout_height() as f32 * self.place.font_height).round()
            as i32)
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
        let top = pane.top + ((pane.bottom - pane.top) as f32 * self.place.top) as i32;
        let right = if self.place.centered {
            (pane.left + pane.right + gap + width) / 2
        } else {
            pane.right
        };
        let area = Rect {
            left: (right - gap - width).max(pane.left),
            top,
            right,
            bottom: top + gap + line_height * lines.len() as i32,
        };
        self.mesh.rect(
            area,
            TextLook::Tile,
            text_color(0, 0, 0, self.place.background),
        );
        for (index, (tone, cells)) in lines.iter().enumerate() {
            let mut x = area.left + gap;
            let y = area.top + gap / 2 + line_height * index as i32;
            for (cell, column) in cells.iter().zip(&columns) {
                self.mesh
                    .text(&font, [x, y], cell, TextLook::Tile, color(*tone), area);
                x += column;
            }
        }
        self.built = Some((pane, text_atlas_generation()));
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

pub(crate) fn color(tone: ReportTone) -> Color32 {
    match tone {
        ReportTone::Title => Color32::from_rgb(140, 190, 255),
        ReportTone::Plain => Color32::from_rgb(220, 235, 255),
        ReportTone::Friendly => Color32::from_rgb(130, 230, 130),
        ReportTone::Hostile => Color32::from_rgb(255, 120, 110),
        ReportTone::Fleeing => Color32::from_rgb(255, 215, 90),
    }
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
