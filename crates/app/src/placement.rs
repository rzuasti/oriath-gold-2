//! Where the panel goes over the game window.

use og_platform::Rect;

/// Panel width in logical pixels.
pub const PANEL_WIDTH: u32 = 460;

/// Height of a panel that only shows a message.
pub const MESSAGE_HEIGHT: u32 = 110;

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
