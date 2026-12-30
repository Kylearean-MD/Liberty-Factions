//! Liberty-Factions: draws the faction report and notices over the game. Ctrl+F12 turns the report on and off, and
//! `panel = true` under `[Factions]` in Liberty.ini starts with it on.

use crate::common::Rgba;
use crate::common::faction_text::FactionText;
use crate::common::faction_text::FactionTextPlace;
use crate::common::faction_text::color;
use crate::screens::Chat;
use crate::screens::faction_name;
use crate::screens::load_text;
use liberty_game::content::FactionReport;
use liberty_game::content::Influence;
use liberty_platform::Keyboard;
use liberty_platform::Settings;
use liberty_platform::VirtualKey;
use liberty_platform::clock;
use std::cell::RefCell;

const UPDATE_SECONDS: f64 = 0.25;
const NOTICE_SECONDS: f64 = 6.0;
const TOGGLE_KEY: VirtualKey = VirtualKey(0x7B);
/// Clear of the navigation bar.
const PANEL_PLACE: FactionTextPlace = FactionTextPlace {
    top: 0.12,
    font_height: 0.018,
    centered: false,
    background: 170,
};
const NOTICE_PLACE: FactionTextPlace = FactionTextPlace {
    top: 0.2,
    font_height: 0.026,
    centered: true,
    background: 150,
};

thread_local! {
    static PANEL: RefCell<FactionPanel> = RefCell::new(FactionPanel::new());
}

pub struct FactionPanel {
    open: bool,
    key_down: bool,
    updated: f64,
    report: FactionText,
    notice: FactionText,
    notice_until: f64,
}

impl FactionPanel {
    fn new() -> Self {
        FactionReport::set_namer(faction_name);
        FactionReport::set_texts(load_text);
        Self {
            open: Settings::flag(Influence::SECTION, "panel", false),
            key_down: false,
            updated: f64::NEG_INFINITY,
            report: FactionText::new(PANEL_PLACE),
            notice: FactionText::new(NOTICE_PLACE),
            notice_until: f64::NEG_INFINITY,
        }
    }
    /// Call once a frame, after everything else is drawn.
    pub fn draw() {
        PANEL.with(|panel| {
            if let Ok(mut panel) = panel.try_borrow_mut() {
                panel.read_key();
                panel.tell_notices();
                if panel.open {
                    panel.draw_report();
                }
            }
        });
    }
    /// Notices go in the chat, or on the screen for a while when there is none.
    fn tell_notices(&mut self) {
        let now = clock::timestamp();
        for line in FactionReport::take_notices() {
            let color = color(line.tone);
            let color = Rgba {
                r: color.r(),
                g: color.g(),
                b: color.b(),
                a: u8::MAX,
            };
            if !Chat::show_notice(&line.cells.concat(), color) {
                self.notice.set_lines(vec![line]);
                self.notice_until = now + NOTICE_SECONDS;
            }
        }
        if now < self.notice_until {
            self.notice.draw();
        }
    }
    fn read_key(&mut self) {
        let down = Keyboard::is_down(TOGGLE_KEY) && Keyboard::is_down(VirtualKey::Control);
        if down && !self.key_down {
            self.open = !self.open;
            self.updated = f64::NEG_INFINITY;
        }
        self.key_down = down;
    }
    fn draw_report(&mut self) {
        let now = clock::timestamp();
        if now - self.updated >= UPDATE_SECONDS {
            self.updated = now;
            self.report.set_lines(FactionReport::lines());
        }
        self.report.draw();
    }
}
