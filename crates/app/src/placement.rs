// Ported from Kalandra app/renderer/src/web/stash-prices/stash-grid.ts (the grid measures) @ 584d817 (AGPL-3.0).
//! Where the panel and the stash marks go over the game window.

use og_platform::Rect;

/// Panel width in logical pixels.
pub const PANEL_WIDTH: u32 = 460;

/// Height of a panel that only shows a message.
pub const MESSAGE_HEIGHT: u32 = 110;

/// The stash grid as parts of the game's height: its left edge, its top for a tab in a folder, one of its 12 cells,
/// and the folder's row of tabs.
const GRID_LEFT: f64 = 17.0 / 1080.0;
const GRID_TOP: f64 = 161.0 / 1080.0;
const GRID_CELL: f64 = 52.5 / 1080.0;
const FOLDER_ROW: f64 = 47.0 / 1440.0;

/// Where the marks go: the square of the open tab's grid, and below it room for the progress bar.
pub fn stash_marks(game: Rect, folder: bool) -> Rect {
    let part = |of_height: f64| f64::from(game.height) * of_height;
    let side = part(GRID_CELL * 12.0);
    // The bar is at the same place for both kinds of tab.
    let (top, below) = if folder {
        (GRID_TOP, 0.0)
    } else {
        (GRID_TOP - FOLDER_ROW, FOLDER_ROW)
    };
    let bar = part(below + GRID_CELL * 0.6);
    Rect {
        x: game.x + part(GRID_LEFT).round() as i32,
        y: game.y + part(top).round() as i32,
        width: side.round() as u32,
        height: (side + bar).round() as u32,
    }
}

/// Panel height: most of the game window below the panel's top, within readable limits.
pub fn panel_height(game: Rect) -> u32 {
    (game.height * 4 / 5).clamp(360, 900)
}

/// Top-left corner of the panel: beside the game's side panel on the cursor's side, as EE2 places it.
///
/// The cursor in the right half means the inventory is open, so the panel goes left of it; otherwise right of the
/// stash.
pub fn panel_origin(game: Rect, cursor: (i32, i32), panel_width: u32) -> (i32, i32) {
    // The game's side panel is 370 px wide at 600 px high (EE2's `GameWindow.uiSidebarWidth`).
    let sidebar = (f64::from(game.height) * 370.0 / 600.0).round() as i32;
    let width = game.width as i32;
    let x = if cursor.0 > game.x + width / 2 {
        game.x + width - sidebar - panel_width as i32
    } else {
        game.x + sidebar
    };
    let y = game.y + game.height as i32 / 10;
    (x.max(game.x), y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_is_most_of_the_game_s_height_within_limits() {
        let game = |height| Rect {
            x: 0,
            y: 0,
            width: 1920,
            height,
        };
        assert_eq!(panel_height(game(1080)), 864);
        assert_eq!(panel_height(game(2160)), 900);
        assert_eq!(panel_height(game(300)), 360);
    }

    const GAME: Rect = Rect {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };

    #[test]
    fn the_marks_cover_the_stash_grid() {
        // Kalandra's measures at 1920 x 1080: 17, 161 in a folder and 17, 125.75 outside one; 12 cells of 52.5.
        let folder = stash_marks(GAME, true);
        assert_eq!((folder.x, folder.y, folder.width), (17, 161, 630));
        let root = stash_marks(GAME, false);
        assert_eq!((root.x, root.y, root.width), (17, 126, 630));
        let bottom = |r: Rect| r.y + r.height as i32;
        assert!((bottom(folder) - bottom(root)).abs() <= 1);
        let moved = stash_marks(
            Rect {
                x: 100,
                y: 50,
                ..GAME
            },
            true,
        );
        assert_eq!((moved.x, moved.y), (117, 211));
    }

    #[test]
    fn inventory_side_puts_the_panel_left_of_the_inventory() {
        // Sidebar: 1080 * 370 / 600 = 666.
        assert_eq!(
            panel_origin(GAME, (1700, 500), 480),
            (1920 - 666 - 480, 108)
        );
    }

    #[test]
    fn stash_side_puts_the_panel_right_of_the_stash() {
        assert_eq!(panel_origin(GAME, (300, 500), 480), (666, 108));
    }

    #[test]
    fn follows_the_game_window_offset() {
        let game = Rect {
            x: 100,
            y: 50,
            ..GAME
        };
        assert_eq!(panel_origin(game, (400, 500), 480), (766, 158));
    }

    #[test]
    fn stays_inside_a_narrow_window() {
        let game = Rect { width: 800, ..GAME };
        assert_eq!(panel_origin(game, (700, 500), 480).0, 0);
    }
}
