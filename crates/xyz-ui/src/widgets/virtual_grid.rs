//! 虚拟网格：只渲染可见行（对齐画廊/词库/画师索引的虚拟列表）。

use egui::{Pos2, Rect, ScrollArea, Ui, Vec2};

#[derive(Debug, Clone, Copy)]
pub struct GridSpec {
    pub columns: usize,
    pub cell: Vec2,
    pub gap: Vec2,
}

impl GridSpec {
    pub fn new(columns: usize, cell: Vec2, gap: Vec2) -> Self {
        Self {
            columns: columns.max(1),
            cell,
            gap,
        }
    }

    pub fn row_height(&self) -> f32 {
        self.cell.y + self.gap.y
    }

    pub fn total_rows(&self, count: usize) -> usize {
        count.div_ceil(self.columns)
    }

    pub fn total_height(&self, count: usize) -> f32 {
        let rows = self.total_rows(count);
        if rows == 0 {
            0.0
        } else {
            rows as f32 * self.row_height() - self.gap.y
        }
    }

    pub fn cell_rect(&self, origin: Pos2, index: usize) -> Rect {
        let row = index / self.columns;
        let col = index % self.columns;
        let x = origin.x + col as f32 * (self.cell.x + self.gap.x);
        let y = origin.y + row as f32 * self.row_height();
        Rect::from_min_size(egui::pos2(x, y), self.cell)
    }
}

/// 虚拟网格滚动区：`add` 只对可见项调用，`rect` 为该项的绝对矩形。
pub fn virtual_grid(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    spec: GridSpec,
    count: usize,
    mut add: impl FnMut(&mut Ui, usize, Rect),
) {
    let total_rows = spec.total_rows(count);
    if total_rows == 0 {
        return;
    }
    ScrollArea::vertical()
        .id_salt(id_salt)
        .auto_shrink([false, false])
        .show_rows(ui, spec.row_height(), total_rows, |ui, row_range| {
            let origin = ui.max_rect().min;
            for row in row_range {
                for col in 0..spec.columns {
                    let index = row * spec.columns + col;
                    if index >= count {
                        break;
                    }
                    let rect = spec.cell_rect(origin, index);
                    let mut child = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(rect)
                            .layout(egui::Layout::top_down(egui::Align::LEFT)),
                    );
                    add(&mut child, index, rect);
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_geometry() {
        let spec = GridSpec::new(3, Vec2::new(100.0, 50.0), Vec2::new(10.0, 10.0));
        assert_eq!(spec.total_rows(7), 3);
        assert_eq!(spec.total_height(7), 3.0 * 60.0 - 10.0);
        let origin = Pos2::new(0.0, 0.0);
        assert_eq!(
            spec.cell_rect(origin, 0),
            Rect::from_min_size(Pos2::ZERO, Vec2::new(100.0, 50.0))
        );
        assert_eq!(
            spec.cell_rect(origin, 4),
            Rect::from_min_size(Pos2::new(110.0, 60.0), Vec2::new(100.0, 50.0))
        );
    }

    #[test]
    fn zero_columns_is_clamped() {
        let spec = GridSpec::new(0, Vec2::splat(10.0), Vec2::ZERO);
        assert_eq!(spec.columns, 1);
        assert_eq!(spec.total_rows(3), 3);
    }
}
