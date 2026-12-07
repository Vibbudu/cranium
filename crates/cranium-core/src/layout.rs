use crate::models::{Rect, SidebarSide, SplitOrientation, TabLayoutMode};

pub const OUTER_INSET: f32 = 6.0;
pub const WINDOW_CAPTION_HEIGHT: f32 = 40.0;
pub const TOP_BAR_HEIGHT: f32 = 42.0;
pub const COLLAPSED_TOP_BAR_HEIGHT: f32 = 40.0;
pub const SPLIT_PANE_TOOLBAR_HEIGHT: f32 = 32.0;
pub const SIDEBAR_MIN_WIDTH: f32 = 200.0;
pub const SIDEBAR_MAX_WIDTH: f32 = 440.0;
pub const PANE_GAP: f32 = 6.0;
pub const PANE_RADIUS: f32 = 8.0;

/// Favorites layout geometry:
/// 47pt tile height, 8pt gap, up to 4 columns where each tile stays at least as wide as tall.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FavoritesGridSpec {
    pub columns: usize,
    pub rows: usize,
    pub tile_width: f32,
    pub tile_height: f32,
    pub gap: f32,
    pub grid_height: f32,
}

pub fn compute_favorites_grid(count: usize, available_width: f32) -> FavoritesGridSpec {
    let tile_height = 47.0_f32;
    let gap = 8.0_f32;
    if count == 0 || available_width <= 0.0 {
        return FavoritesGridSpec {
            columns: 1,
            rows: 0,
            tile_width: available_width.max(40.0),
            tile_height,
            gap,
            grid_height: 0.0,
        };
    }
    let widest = (1..=4)
        .rev()
        .find(|&c| (available_width - ((c - 1) as f32) * gap) / (c as f32) >= tile_height)
        .unwrap_or(1);
    let rows_needed = (count + widest - 1) / widest;
    let cols = ((count + rows_needed - 1) / rows_needed).max(1);
    let rows = (count + cols - 1) / cols;
    let tile_width = ((available_width - ((cols - 1) as f32) * gap) / (cols as f32)).max(36.0);
    let grid_height = (rows as f32) * tile_height + ((rows.saturating_sub(1)) as f32) * gap;
    FavoritesGridSpec {
        columns: cols,
        rows,
        tile_width,
        tile_height,
        gap,
        grid_height,
    }
}

/// Space dock cell sizing:
/// 34pt cell width, squeezing to 22pt open cell + dots when many spaces exist.
pub fn compute_space_dock_widths(count: usize, active_idx: Option<usize>, room: f32) -> (Vec<f32>, bool) {
    if count == 0 {
        return (Vec::new(), false);
    }
    let cell_w = 34.0_f32;
    let open_w = 22.0_f32;
    let even = cell_w.min(((room.max(0.0) / count as f32) * 2.0).floor() / 2.0);
    let squeezed = count > 1 && even < open_w;
    if !squeezed {
        return (vec![even.max(20.0); count], false);
    }
    let rest = (((room.max(0.0) - open_w) / ((count - 1) as f32) * 2.0).floor() / 2.0).max(6.0);
    let widths = (0..count)
        .map(|i| if Some(i) == active_idx { open_w } else { rest })
        .collect();
    (widths, true)
}

pub fn clamp_sidebar_width(width: f32) -> f32 {
    width.clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH).round()
}

pub fn clamp_split_ratio(ratio: f32) -> f32 {
    ratio.clamp(0.2, 0.8)
}

#[derive(Debug, Clone)]
pub struct ViewportLayoutInput {
    pub window_width: f32,
    pub window_height: f32,
    pub tab_layout: TabLayoutMode,
    pub sidebar_side: SidebarSide,
    pub sidebar_width_animated: f32,
    pub sidebar_collapsed: bool,
    pub pane_count: usize,
    pub split_ratio: f32,
    pub split_orientation: SplitOrientation,
    pub is_fullscreen: bool,
    pub rounded_frame: bool,
}

#[derive(Debug, Clone)]
pub struct ViewportLayoutResult {
    pub sidebar_rect: Rect,
    pub top_bar_rect: Rect,
    pub caption_strip_rect: Rect,
    pub stage_rect: Rect,
    pub pane_rects: Vec<Rect>,
    pub divider_rect: Option<Rect>,
}

pub fn compute_viewport_bounds(input: &ViewportLayoutInput) -> ViewportLayoutResult {
    let w = input.window_width.max(0.0);
    let h = input.window_height.max(0.0);
    let inset = if input.is_fullscreen || !input.rounded_frame {
        0.0
    } else {
        OUTER_INSET
    };

    let mut sidebar_rect = Rect::default();
    let mut top_bar_rect = Rect::default();
    let mut caption_strip_rect = Rect::default();
    let stage_rect: Rect;

    if input.tab_layout == TabLayoutMode::Top {
        top_bar_rect = Rect {
            x: 0.0,
            y: 0.0,
            width: w,
            height: TOP_BAR_HEIGHT,
        };
        stage_rect = Rect {
            x: inset,
            y: TOP_BAR_HEIGHT,
            width: (w - inset * 2.0).max(0.0),
            height: (h - TOP_BAR_HEIGHT - inset).max(0.0),
        };
    } else {
        let s_width = input.sidebar_width_animated.max(0.0).min(w).round();
        if s_width > 1.0 {
            sidebar_rect = Rect {
                x: if input.sidebar_side == SidebarSide::Left {
                    0.0
                } else {
                    (w - s_width).max(0.0)
                },
                y: 0.0,
                width: s_width,
                height: h,
            };
            let caption_h = if input.is_fullscreen {
                0.0
            } else {
                WINDOW_CAPTION_HEIGHT
            };
            caption_strip_rect = Rect {
                x: if input.sidebar_side == SidebarSide::Left {
                    s_width
                } else {
                    0.0
                },
                y: 0.0,
                width: (w - s_width).max(0.0),
                height: caption_h,
            };
            stage_rect = Rect {
                x: if input.sidebar_side == SidebarSide::Left {
                    s_width + inset
                } else {
                    inset
                },
                y: caption_h,
                width: (w - s_width - inset * 2.0).max(0.0),
                height: (h - caption_h - inset).max(0.0),
            };
        } else {
            let top_h = if input.is_fullscreen {
                0.0
            } else {
                COLLAPSED_TOP_BAR_HEIGHT
            };
            if top_h > 0.0 {
                top_bar_rect = Rect {
                    x: 0.0,
                    y: 0.0,
                    width: w,
                    height: top_h,
                };
            }
            stage_rect = Rect {
                x: inset,
                y: top_h,
                width: (w - inset * 2.0).max(0.0),
                height: (h - top_h - inset).max(0.0),
            };
        }
    }

    if input.pane_count == 0 || stage_rect.width <= 0.0 || stage_rect.height <= 0.0 {
        return ViewportLayoutResult {
            sidebar_rect,
            top_bar_rect,
            caption_strip_rect,
            stage_rect,
            pane_rects: Vec::new(),
            divider_rect: None,
        };
    }

    if input.pane_count == 1 {
        return ViewportLayoutResult {
            sidebar_rect,
            top_bar_rect,
            caption_strip_rect,
            stage_rect,
            pane_rects: vec![stage_rect],
            divider_rect: None,
        };
    }

    let ratio = clamp_split_ratio(input.split_ratio);
    if input.split_orientation == SplitOrientation::Horizontal {
        let usable_w = (stage_rect.width - PANE_GAP).max(0.0);
        let first_w = (usable_w * ratio).round();
        let second_w = (usable_w - first_w).max(0.0);
        ViewportLayoutResult {
            sidebar_rect,
            top_bar_rect,
            caption_strip_rect,
            stage_rect,
            pane_rects: vec![
                Rect {
                    x: stage_rect.x,
                    y: stage_rect.y,
                    width: first_w,
                    height: stage_rect.height,
                },
                Rect {
                    x: stage_rect.x + first_w + PANE_GAP,
                    y: stage_rect.y,
                    width: second_w,
                    height: stage_rect.height,
                },
            ],
            divider_rect: Some(Rect {
                x: stage_rect.x + first_w,
                y: stage_rect.y,
                width: PANE_GAP,
                height: stage_rect.height,
            }),
        }
    } else {
        let usable_h = (stage_rect.height - PANE_GAP).max(0.0);
        let first_h = (usable_h * ratio).round();
        let second_h = (usable_h - first_h).max(0.0);
        ViewportLayoutResult {
            sidebar_rect,
            top_bar_rect,
            caption_strip_rect,
            stage_rect,
            pane_rects: vec![
                Rect {
                    x: stage_rect.x,
                    y: stage_rect.y,
                    width: stage_rect.width,
                    height: first_h,
                },
                Rect {
                    x: stage_rect.x,
                    y: stage_rect.y + first_h + PANE_GAP,
                    width: stage_rect.width,
                    height: second_h,
                },
            ],
            divider_rect: Some(Rect {
                x: stage_rect.x,
                y: stage_rect.y + first_h,
                width: stage_rect.width,
                height: PANE_GAP,
            }),
        }
    }
}
