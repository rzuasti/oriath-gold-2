//! Draws the prices over the open stash tab: a mark on each item's cells, and a progress bar under the tab.

use egui::{Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use og_core::trade::own::Cells;

const PRICED: Color32 = Color32::from_rgb(240, 215, 90);
const TRASH: Color32 = Color32::from_rgb(230, 60, 60);
const NO_PRICE: Color32 = Color32::from_gray(170);
const WAITING: Color32 = Color32::from_rgb(110, 180, 255);
/// Behind text, so it reads over any item.
const BACKDROP: Color32 = Color32::from_black_alpha(215);
const PROGRESS: Color32 = Color32::from_rgb(35, 95, 75);

/// What the marks show. Plain data, as the worker last sent it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StashMarks {
    /// Cells on a side: 12, or 24 for a quad tab.
    pub side: u32,
    pub marks: Vec<Mark>,
    /// The bar's text.
    pub status: String,
    /// The tab cannot be read until the user signs in.
    pub sign_in: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub cells: Cells,
    pub kind: MarkKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkKind {
    /// Worth keeping, with its price.
    Priced(String),
    /// Worth less than the threshold.
    Trash,
    NoPrice,
    /// Not priced yet.
    Waiting,
}

impl StashMarks {
    /// How many items have been looked at, priced or not.
    pub fn done(&self) -> usize {
        self.marks
            .iter()
            .filter(|mark| mark.kind != MarkKind::Waiting)
            .count()
    }
}

/// Draws the marks; the grid is the square at the top of the whole area.
pub fn stash_marks(ui: &mut Ui, marks: &StashMarks) {
    let area = ui.max_rect();
    let cell = area.width() / marks.side.max(1) as f32;
    for mark in &marks.marks {
        draw_mark(ui, cell_rect(area, cell, mark.cells), cell, &mark.kind);
    }
    bar(ui, area, marks);
}

fn cell_rect(area: Rect, cell: f32, cells: Cells) -> Rect {
    Rect::from_min_size(
        area.min + vec2(cells.x as f32, cells.y as f32) * cell,
        vec2(cells.w as f32, cells.h as f32) * cell,
    )
}

fn draw_mark(ui: &Ui, rect: Rect, cell: f32, kind: &MarkKind) {
    let painter = ui.painter();
    let frame = |color| {
        painter.rect_stroke(rect, 0.0, Stroke::new(1.5, color), StrokeKind::Inside);
    };
    match kind {
        MarkKind::Priced(price) => {
            frame(PRICED);
            let height = price_size(rect.width(), price.chars().count());
            let strip = Rect::from_min_max(pos2(rect.min.x, rect.max.y - height - 3.0), rect.max)
                .shrink2(vec2(1.5, 1.5));
            painter.rect_filled(strip, 0.0, BACKDROP);
            painter.text(
                strip.center(),
                Align2::CENTER_CENTER,
                price,
                FontId::proportional(height),
                PRICED,
            );
        }
        MarkKind::Trash => {
            painter.rect_filled(rect, 0.0, TRASH.gamma_multiply(0.35));
            frame(TRASH);
            painter.extend(trash_can(rect.center(), (cell * 0.7).clamp(12.0, 30.0)));
        }
        MarkKind::NoPrice => {
            let corners = [
                rect.left_top(),
                rect.right_top(),
                rect.right_bottom(),
                rect.left_bottom(),
                rect.left_top(),
            ]
            .map(|corner| corner + (rect.center() - corner).normalized());
            painter.extend(Shape::dashed_line(
                &corners,
                Stroke::new(1.5, NO_PRICE),
                4.0,
                3.0,
            ));
        }
        MarkKind::Waiting => frame(WAITING),
    }
}

/// A trash can of this height, in lines: the font has no such glyph.
fn trash_can(center: Pos2, height: f32) -> Vec<Shape> {
    let stroke = Stroke::new((height / 12.0).max(1.0), Color32::WHITE);
    let at = |x: f32, y: f32| center + vec2(x, y) * height;
    let line = |points: &[Pos2]| Shape::line(points.to_vec(), stroke);
    vec![
        // Handle, lid, body, ribs.
        line(&[
            at(-0.12, -0.38),
            at(-0.12, -0.48),
            at(0.12, -0.48),
            at(0.12, -0.38),
        ]),
        line(&[at(-0.42, -0.36), at(0.42, -0.36)]),
        line(&[
            at(-0.32, -0.36),
            at(-0.26, 0.48),
            at(0.26, 0.48),
            at(0.32, -0.36),
        ]),
        line(&[at(-0.1, -0.18), at(-0.08, 0.32)]),
        line(&[at(0.1, -0.18), at(0.08, 0.32)]),
    ]
}

/// A text size at which `chars` fit in `width`, within readable limits.
fn price_size(width: f32, chars: usize) -> f32 {
    (width / (chars.max(1) as f32 * 0.52)).clamp(8.0, 14.0)
}

fn bar(ui: &Ui, area: Rect, marks: &StashMarks) {
    let normal_cell = area.width() / 12.0;
    let bar = Rect::from_min_max(
        // Right of the game's chat icon.
        pos2(
            area.min.x + normal_cell * 0.25,
            area.max.y - normal_cell * 0.45,
        ),
        area.max,
    );
    let painter = ui.painter();
    painter.rect_filled(bar, 3.0, BACKDROP);
    if !marks.marks.is_empty() {
        let mut filled = bar;
        filled.set_width(bar.width() * marks.done() as f32 / marks.marks.len() as f32);
        painter.rect_filled(filled, 3.0, PROGRESS);
    }
    painter.text(
        bar.left_center() + vec2(8.0, 0.0),
        Align2::LEFT_CENTER,
        &marks.status,
        FontId::proportional((bar.height() * 0.6).clamp(10.0, 15.0)),
        Color32::WHITE,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marks() -> StashMarks {
        let mark = |x, kind| Mark {
            cells: Cells {
                x,
                y: 22,
                w: 2,
                h: 2,
            },
            kind,
        };
        StashMarks {
            side: 24,
            marks: vec![
                mark(0, MarkKind::Priced("5 ex".into())),
                mark(2, MarkKind::Trash),
                mark(4, MarkKind::NoPrice),
                mark(22, MarkKind::Waiting),
            ],
            status: "3 of 4 priced".into(),
            sign_in: false,
        }
    }

    #[test]
    fn marks_sit_on_their_cells() {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(630.0, 690.0));
        let rect = cell_rect(area, 630.0 / 24.0, marks().marks[3].cells);
        assert_eq!(
            (rect.min, rect.max),
            (pos2(577.5, 577.5), pos2(630.0, 630.0))
        );
    }

    #[test]
    fn a_price_fits_a_quad_cell() {
        assert_eq!(price_size(26.0, 5), 10.0_f32.min(26.0 / 2.6));
        assert_eq!(price_size(200.0, 3), 14.0);
    }

    #[test]
    fn shows_prices_a_trash_can_and_the_progress() {
        let marks = marks();
        assert_eq!(marks.done(), 3);
        let context = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(630.0, 690.0))),
            ..Default::default()
        };
        let mut output = context.run_ui(input, |ui| stash_marks(ui, &marks));
        output.textures_delta.clear();
        let font = FontId::proportional(14.0);
        assert!(context.fonts_mut(|fonts| fonts.has_glyphs(&font, "0 ex div c … ·")));
        let texts: Vec<String> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        assert_eq!(texts, ["5 ex", "3 of 4 priced"]);
        let paths = output.shapes.iter();
        let paths = paths.filter(|shape| matches!(shape.shape, Shape::Path(_)));
        assert_eq!(paths.count(), 5, "the lines of the can");
    }
}
