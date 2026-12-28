//! Draws the price-check panel and turns clicks and keys into edits of its state and actions.

use std::time::{Duration, SystemTime};

use egui::{Color32, RichText, Ui};
use og_core::estimate::{Estimate, Reliability, listed_at};
use og_core::filters::{
    Element, Extra, Flag, HideReason, ItemFilters, Numeric, PresetKind, Slot, StatFilter,
};
use og_core::item::Rarity;
use og_core::prices::{Rates, rounded, shown};
use og_core::trade::api::Online;
use og_core::trade::check::{ExchangeResult, Row};

use crate::panel::{Action, Panel, Results, Status, seconds_left};

const DIM: Color32 = Color32::from_gray(140);

/// Draws the panel; returns what the user asked for. `now` dates listings and the rate-limit countdown. egui may run
/// a frame twice: the caller keeps the actions of every pass.
pub fn price_check(ui: &mut Ui, panel: &mut Panel, now: SystemTime) -> Vec<Action> {
    let mut actions = Vec::new();
    egui::CentralPanel::default().show(ui, |ui| {
        header(ui, panel);
        presets(ui, panel);
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            let mut edited = item_filters(ui, &mut panel.preset_mut().item);
            edited |= stat_filters(ui, panel);
            if edited {
                panel.edited();
            }
            ui.separator();
            status(ui, panel, now, &mut actions);
        });
        ui.separator();
        ui.horizontal(|ui| {
            if let Some(url) = panel.trade_url()
                && ui.button("Open on the trade site").clicked()
            {
                actions.push(Action::Open(url));
            }
            if ui.button("Close").clicked() {
                actions.push(Action::Close);
            }
        });
    });
    ui.input(|input| {
        if input.key_pressed(egui::Key::Escape) {
            actions.push(Action::Close);
        }
    });
    let enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
    let can_search = match &panel.status {
        Status::Ready | Status::Failed(_) => true,
        Status::RateLimited { until } => seconds_left(*until, now) == 0,
        Status::Searching | Status::Done(_) => false,
    };
    if enter && can_search {
        actions.push(panel.search());
    }
    actions
}

/// A message in place of a price check (the copied text is no item, the game data failed); Escape or Close hides it.
pub fn message(ui: &mut Ui, text: &str) -> Vec<Action> {
    let mut actions = Vec::new();
    egui::CentralPanel::default().show(ui, |ui| {
        ui.label(text);
        if ui.button("Close").clicked() {
            actions.push(Action::Close);
        }
    });
    if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
        actions.push(Action::Close);
    }
    actions
}

fn rarity_colour(rarity: Option<Rarity>) -> Color32 {
    match rarity {
        Some(Rarity::Magic) => Color32::from_rgb(136, 136, 255),
        Some(Rarity::Rare) => Color32::from_rgb(255, 255, 119),
        Some(Rarity::Unique) => Color32::from_rgb(175, 96, 37),
        _ => Color32::from_gray(200),
    }
}

fn header(ui: &mut Ui, panel: &Panel) {
    let header = &panel.header;
    ui.horizontal(|ui| {
        ui.heading(RichText::new(&header.name).color(rarity_colour(header.rarity)));
        if header.base != header.name {
            ui.label(RichText::new(&header.base).color(DIM));
        }
    });
    let estimate = match &panel.status {
        Status::Done(Results::Listings { estimate, .. }) => estimate.as_ref(),
        _ => None,
    };
    if header.reference.is_none() && estimate.is_none() {
        return;
    }
    ui.horizontal(|ui| {
        if let Some(divines) = header.reference {
            ui.label("poe.ninja");
            ui.label(price(money(divines, panel.rates)));
            if let Some(count) = header.stack.filter(|count| *count > 1) {
                ui.label("each");
                ui.separator();
                ui.label(price(money(divines * f64::from(count), panel.rates)));
                ui.label(format!("for {count}"));
            }
        }
        if header.reference.is_some() && estimate.is_some() {
            ui.separator();
        }
        if let Some(estimate) = estimate {
            estimate_labels(ui, estimate, panel.rates);
        }
    });
}

/// A price that stands out.
fn price(text: String) -> RichText {
    RichText::new(text).size(16.0).strong()
}

fn presets(ui: &mut Ui, panel: &mut Panel) {
    if panel.presets.presets.len() < 2 {
        return;
    }
    let kinds: Vec<PresetKind> = panel.presets.presets.iter().map(|p| p.kind).collect();
    ui.horizontal(|ui| {
        for kind in kinds {
            let label = match kind {
                PresetKind::Default => "Default",
                PresetKind::BaseItem => "Base item",
                PresetKind::Exact => "Exact",
            };
            if ui.selectable_label(panel.active() == kind, label).clicked() {
                panel.choose(kind);
            }
        }
    });
}

/// A value in divines as the panel writes it; plain divines without the price file's rates.
fn money(divines: f64, rates: Option<Rates>) -> String {
    match rates {
        Some(rates) => shown(divines, rates).text(),
        None => format!("{} div", rounded(divines)),
    }
}

fn item_filters(ui: &mut Ui, filters: &mut ItemFilters) -> bool {
    let mut edited = false;
    ui.horizontal_wrapped(|ui| {
        if let Some(relaxed) = &mut filters.relaxed {
            edited |= ui
                .checkbox(&mut relaxed.enabled, "Any of the category")
                .changed();
        }
        if let Some(rarity) = &mut filters.rarity {
            let label = format!("{:?}", rarity.value).replace("NonUnique", "Non-unique");
            edited |= ui.checkbox(&mut rarity.enabled, label).changed();
        }
        let numbers: [(&str, &mut Option<Numeric>); 9] = [
            ("Item level", &mut filters.item_level),
            ("Required level ≤", &mut filters.requires_level),
            ("Quality", &mut filters.quality),
            ("Rune sockets", &mut filters.rune_sockets),
            ("Gem level", &mut filters.gem_level),
            ("Tier", &mut filters.waystone_tier),
            ("Area level", &mut filters.area_level),
            ("Ascendancy points", &mut filters.ascendancy_points),
            ("Stack", &mut filters.stack_size),
        ];
        for (label, number) in numbers {
            if let Some(number) = number {
                edited |= numeric(ui, label, number);
            }
        }
        if let Some(hint) = &mut filters.ultimatum_hint {
            edited |= ui
                .checkbox(&mut hint.enabled, format!("{:?}", hint.value))
                .changed();
        }
        if let Some(unidentified) = &mut filters.unidentified {
            let label = match unidentified.value {
                Some(tier) => format!("Unidentified tier {tier}+"),
                None => "Unidentified".to_owned(),
            };
            edited |= ui.checkbox(&mut unidentified.enabled, label).changed();
        }
        if let Some(unrevealed) = &mut filters.unrevealed {
            edited |= numeric(ui, "Unrevealed", unrevealed);
        }
        let flags: [(&str, &mut Flag); 5] = [
            ("Corrupted", &mut filters.corrupted),
            ("Twice corrupted", &mut filters.twice_corrupted),
            ("Mirrored", &mut filters.mirrored),
            ("Sanctified", &mut filters.sanctified),
            ("Fractured", &mut filters.fractured),
        ];
        for (label, flag) in flags {
            edited |= flag_button(ui, label, flag);
        }
    });
    edited
}

/// A number filter: on or off, and its value.
fn numeric(ui: &mut Ui, label: &str, number: &mut Numeric) -> bool {
    let mut edited = ui.checkbox(&mut number.enabled, label).changed();
    edited |= ui
        .add(egui::DragValue::new(&mut number.value).speed(0.2))
        .changed();
    edited
}

/// A yes/no property: any, no or yes, in turn on each click.
fn flag_button(ui: &mut Ui, label: &str, flag: &mut Flag) -> bool {
    let text = match flag {
        Flag::Any => format!("{label}: any"),
        Flag::No => format!("Not {}", label.to_lowercase()),
        Flag::Yes => label.to_owned(),
    };
    if ui.selectable_label(*flag != Flag::Any, text).clicked() {
        *flag = match flag {
            Flag::Any => Flag::No,
            Flag::No => Flag::Yes,
            Flag::Yes => Flag::Any,
        };
        return true;
    }
    false
}

fn stat_filters(ui: &mut Ui, panel: &mut Panel) -> bool {
    let show_hidden = panel.show_hidden;
    let stats = &mut panel.preset_mut().stats;
    let hidden = stats.iter().filter(|f| f.view.hidden.is_some()).count();
    let mut edited = false;
    egui::Grid::new("stats")
        .num_columns(3)
        .striped(true)
        .show(ui, |ui| {
            for (index, filter) in stats.iter_mut().enumerate() {
                if filter.view.hidden.is_some() && !show_hidden {
                    continue;
                }
                edited |= stat_row(ui, index, filter);
                ui.end_row();
            }
        });
    if hidden > 0 {
        let label = if show_hidden {
            "Hide the filters hidden by default".to_owned()
        } else {
            format!("Show hidden filters ({hidden})")
        };
        if ui.small_button(label).clicked() {
            panel.show_hidden = !show_hidden;
        }
    }
    edited
}

fn hide_reason(reason: HideReason) -> &'static str {
    match reason {
        HideReason::ConstRoll => "every copy has the same roll",
        HideReason::ForMap => "waystones are searched by their properties",
        HideReason::Revives => "few buyers care about revives",
        HideReason::ForCrafting => "the same stat is searched as an explicit modifier",
        HideReason::NotMaxLevel => "the skill is below level 19",
        HideReason::EmptyModifier => "open modifier slots rarely set the price",
        HideReason::Anointment => "the anointment can still be changed",
        HideReason::LowItemLevel => "the item level is low for a crafting base",
        HideReason::NotCannon => "only leaves out cannons",
        HideReason::FlaskEnchant => "flask enchants rarely set the price",
        HideReason::TotalAllResistances | HideReason::ElementalResistance => {
            "the total elemental resistance is offered instead"
        }
        HideReason::CraftedChaos => "it comes from a rune only",
        HideReason::AttributeSameSecondAndThird | HideReason::AttributeSmallestTotal => {
            "small next to the item's highest attribute"
        }
        HideReason::ElementalDps | HideReason::PhysicalDps => "under 15% of the total DPS",
    }
}

fn stat_row(ui: &mut Ui, index: usize, filter: &mut StatFilter) -> bool {
    let mut edited = false;
    let text = match &filter.view.roll {
        Some(roll) => filter.view.text.replacen('#', &rounded(roll.value), 1),
        None => filter.view.text.clone(),
    };
    let colour = if filter.view.hidden.is_some() {
        DIM
    } else {
        Color32::from_gray(220)
    };
    edited |= ui
        .checkbox(
            &mut filter.search.enabled,
            RichText::new(text).color(colour),
        )
        .on_hover_text(format!(
            "{:?}{}",
            filter.view.tag,
            filter
                .view
                .hidden
                .map(|r| format!("\nHidden: {}", hide_reason(r)))
                .unwrap_or_default()
        ))
        .changed();
    ui.horizontal(|ui| {
        let id = egui::Id::unique(("og-stat", index));
        for (side, value) in [
            ("min", &mut filter.search.min),
            ("max", &mut filter.search.max),
        ] {
            let (changed, focused) = optional_number(ui, id.with(side), value);
            if focused && !filter.search.enabled {
                filter.search.enabled = true;
                edited = true;
            }
            edited |= changed;
        }
    });
    ui.horizontal(|ui| match &mut filter.search.extra {
        Some(Extra::Elemental(elemental)) => {
            let before = elemental.choice;
            egui::ComboBox::from_id_salt(("element", index))
                .selected_text(format!("{:?}", elemental.choice))
                .show_ui(ui, |ui| {
                    for element in [
                        Element::Any,
                        Element::Fire,
                        Element::Cold,
                        Element::Lightning,
                    ] {
                        ui.selectable_value(&mut elemental.choice, element, format!("{element:?}"));
                    }
                });
            edited |= elemental.choice != before;
        }
        Some(Extra::EmptyModifier { slot, counts }) => {
            let before = *slot;
            egui::ComboBox::from_id_salt(("slot", index))
                .selected_text(format!("{slot:?} ({})", counts.get(*slot)))
                .show_ui(ui, |ui| {
                    for choice in [Slot::Any, Slot::Prefix, Slot::Suffix] {
                        ui.selectable_value(
                            slot,
                            choice,
                            format!("{choice:?} ({})", counts.get(choice)),
                        );
                    }
                });
            edited |= *slot != before;
        }
        _ => {}
    });
    edited
}

/// A number field that may be empty; returns whether the value changed and whether the field got focus.
fn optional_number(ui: &mut Ui, id: egui::Id, value: &mut Option<f64>) -> (bool, bool) {
    let shown_text = value.map(rounded).unwrap_or_default();
    let mut text = ui
        .data_mut(|d| d.get_temp::<String>(id))
        .unwrap_or(shown_text.clone());
    let response = ui.add(
        egui::TextEdit::singleline(&mut text)
            .id(id)
            .desired_width(44.0),
    );
    let mut changed = false;
    if response.secondary_clicked() {
        text.clear();
    }
    if response.changed() || response.secondary_clicked() {
        let parsed = if text.trim().is_empty() {
            Some(None)
        } else {
            text.trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .map(Some)
        };
        if let Some(parsed) = parsed
            && parsed != *value
        {
            *value = parsed;
            changed = true;
        }
    }
    if response.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text));
    } else {
        ui.data_mut(|d| d.remove::<String>(id));
    }
    (changed, response.gained_focus())
}

fn status(ui: &mut Ui, panel: &mut Panel, now: SystemTime, actions: &mut Vec<Action>) {
    match &panel.status {
        Status::Done(Results::Listings {
            total, left, rows, ..
        }) => {
            ui.label(RichText::new(format!("{total} matched")).color(DIM));
            if rows.is_empty() {
                ui.label("No listings match.");
            } else {
                listings(ui, rows, now);
            }
            if *left > 0 && pending(ui, &panel.more, "Load more", now) {
                actions.push(panel.load_more());
            }
        }
        Status::Done(Results::Offers(offers)) => exchange(ui, offers),
        status => {
            if pending(ui, status, "Search", now) {
                actions.push(panel.search());
            }
        }
    }
}

/// A request not answered yet: its button, or why it waits. `true` when the button was clicked.
fn pending(ui: &mut Ui, status: &Status, button: &str, now: SystemTime) -> bool {
    match status {
        Status::Searching => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Searching…");
            });
            return false;
        }
        Status::RateLimited { until } => {
            let left = seconds_left(*until, now);
            if left > 0 {
                ui.label(format!("Rate limited: try again in {left} s"));
                ui.ctx().request_repaint_after(Duration::from_secs(1));
                return false;
            }
        }
        Status::Failed(error) => {
            ui.colored_label(Color32::from_rgb(230, 110, 90), error);
        }
        Status::Ready | Status::Done(_) => {}
    }
    ui.button(button).clicked()
}

fn estimate_labels(ui: &mut Ui, estimate: &Estimate, rates: Option<Rates>) {
    let (word, colour) = match estimate.reliability {
        Reliability::High => ("high", Color32::from_rgb(110, 200, 110)),
        Reliability::Medium => ("medium", Color32::from_rgb(220, 200, 90)),
        Reliability::Low => ("low", Color32::from_rgb(230, 150, 80)),
    };
    let low = money(estimate.low, rates);
    let high = money(estimate.high, rates);
    let range = if low == high {
        low
    } else {
        format!("{low} – {high}")
    };
    ui.label("Estimate");
    ui.label(price(format!("~{}", money(estimate.price, rates))));
    ui.label(format!("({range})"));
    ui.label(RichText::new(word).color(colour))
        .on_hover_text(format!(
            "{} sellers, {} left out as price fixing",
            estimate.sellers, estimate.left_out
        ));
}

fn listings(ui: &mut Ui, rows: &[Row], now: SystemTime) {
    egui::Grid::new("listings")
        .num_columns(5)
        .striped(true)
        .show(ui, |ui| {
            for row in rows {
                let listing = &row.listing;
                let price = listing
                    .price
                    .as_ref()
                    .map(|p| format!("{} {}", rounded(p.amount), p.currency))
                    .unwrap_or_else(|| "no price".to_owned());
                ui.label(price);
                ui.label(
                    listing
                        .stack_size
                        .map(|s| format!("×{s}"))
                        .unwrap_or_default(),
                );
                ui.label(
                    listing
                        .item_level
                        .map(|l| format!("ilvl {l}"))
                        .unwrap_or_default(),
                );
                ui.label(age(&listing.indexed, now));
                ui.horizontal(|ui| {
                    seller_dot(ui, listing.online);
                    if row.listed_times > 1 {
                        ui.label(RichText::new(format!("×{}", row.listed_times)).color(DIM));
                    }
                });
                ui.end_row();
            }
        });
}

/// The seller's status, painted: the bundled fonts have no usable circles.
fn seller_dot(ui: &mut Ui, online: Online) {
    const RADIUS: f32 = 4.0;
    let (rect, response) =
        ui.allocate_exact_size(egui::Vec2::splat(RADIUS * 2.0 + 2.0), egui::Sense::hover());
    let (centre, painter) = (rect.center(), ui.painter());
    let text = match online {
        Online::Online => {
            painter.circle_filled(centre, RADIUS, Color32::from_rgb(110, 200, 110));
            "Seller online"
        }
        Online::Afk => {
            painter.circle_filled(centre, RADIUS, Color32::from_rgb(220, 200, 90));
            "Seller away"
        }
        Online::Offline => {
            painter.circle_stroke(centre, RADIUS, egui::Stroke::new(1.0, DIM));
            "Seller offline"
        }
    };
    response.on_hover_text(text);
}

/// How long ago a listing was listed: `5m`, `3h`, `2d`.
fn age(indexed: &str, now: SystemTime) -> String {
    let Some(age) = listed_at(indexed).and_then(|at| now.duration_since(at).ok()) else {
        return String::new();
    };
    let minutes = age.as_secs() / 60;
    match minutes {
        0..60 => format!("{minutes}m"),
        60..1440 => format!("{}h", minutes / 60),
        _ => format!("{}d", minutes / 1440),
    }
}

fn exchange(ui: &mut Ui, offers: &ExchangeResult) {
    ui.label(RichText::new(format!("{} offers", offers.total)).color(DIM));
    for currency in &offers.currencies {
        ui.label(RichText::new(format!("In {} ({})", currency.currency, currency.total)).strong());
        egui::Grid::new(("offers", &currency.currency))
            .num_columns(3)
            .striped(true)
            .show(ui, |ui| {
                for offer in &currency.offers {
                    ui.label(format!("{} {}", rounded(offer.pays), offer.currency));
                    ui.label(format!("for {}", rounded(offer.items)));
                    ui.label(RichText::new(format!("stock {}", offer.stock)).color(DIM));
                    ui.end_row();
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel::tests::panel;

    /// Runs one frame of the view headless, with these input events.
    fn frame(panel: &mut Panel, events: Vec<egui::Event>) -> Vec<Action> {
        let ctx = egui::Context::default();
        let mut actions = Vec::new();
        let input = egui::RawInput {
            events,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(460.0, 600.0),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            // egui may run a frame twice: keep the actions of every pass.
            actions.extend(price_check(ui, panel, SystemTime::now()));
        });
        output.textures_delta.clear();
        actions
    }

    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn draws_every_status_without_panicking() {
        let mut panel = panel();
        frame(&mut panel, Vec::new());
        panel.search();
        frame(&mut panel, Vec::new());
        panel.status = Status::Failed("trade site answered HTTP 503".into());
        frame(&mut panel, Vec::new());
        panel.status = Status::RateLimited {
            until: SystemTime::now() + Duration::from_secs(5),
        };
        frame(&mut panel, Vec::new());
    }

    /// The texts one frame of the panel draws, top to bottom.
    fn texts(panel: &mut Panel) -> Vec<(f32, String)> {
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(460.0, 600.0),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            price_check(ui, panel, SystemTime::now());
        });
        output.textures_delta.clear();
        output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(text) => Some((text.pos.y, text.galley.job.text.clone())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_prices_share_a_line_above_the_filters() {
        let mut panel = panel();
        panel.header.reference = Some(2.0);
        let y = |texts: &[(f32, String)], text: &str| {
            texts.iter().find(|(_, t)| t == text).map(|(y, _)| *y)
        };
        // Known before and without any search.
        panel.status = Status::RateLimited {
            until: SystemTime::now() + Duration::from_secs(550),
        };
        let limited = texts(&mut panel);
        assert!(y(&limited, "poe.ninja").is_some() && y(&limited, "2 div").is_some());

        panel.status = Status::Done(Results::Listings {
            query_id: "abc".into(),
            total: 9,
            left: 0,
            rows: Vec::new(),
            estimate: Some(Estimate {
                price: 3.0,
                low: 3.0,
                high: 4.0,
                reliability: Reliability::High,
                sellers: 9,
                left_out: 0,
            }),
        });
        let done = texts(&mut panel);
        assert_eq!(y(&done, "2 div").unwrap(), y(&done, "~3 div").unwrap());
        assert!(y(&done, "~3 div") < y(&done, "9 matched"));
    }

    #[test]
    fn a_stack_shows_the_price_of_one_and_of_all() {
        let mut panel = panel();
        panel.header.reference = Some(2.0);
        let drawn = |panel: &mut Panel| -> Vec<String> {
            texts(panel).into_iter().map(|(_, text)| text).collect()
        };
        panel.header.stack = Some(15);
        let stack = drawn(&mut panel);
        for text in ["2 div", "each", "30 div", "for 15"] {
            assert!(stack.iter().any(|t| t == text), "{text}");
        }
        panel.header.stack = Some(1);
        assert!(!drawn(&mut panel).iter().any(|t| t == "each"));
    }

    #[test]
    fn the_seller_status_is_painted() {
        for online in [Online::Online, Online::Afk, Online::Offline] {
            let ctx = egui::Context::default();
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| seller_dot(ui, online));
            output.textures_delta.clear();
            let circles = output
                .shapes
                .iter()
                .filter(|s| matches!(s.shape, egui::Shape::Circle(_)))
                .count();
            assert_eq!(circles, 1, "{online:?}");
        }
    }

    /// Clicks a label's middle and returns what the panel asked for.
    fn click(panel: &mut Panel, label: &str) -> Vec<Action> {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(460.0, 600.0));
        let mut run = |events: Vec<egui::Event>| {
            let mut actions = Vec::new();
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                actions = price_check(ui, panel, SystemTime::now());
            });
            output.textures_delta.clear();
            let at = output.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(text) if text.galley.job.text == label => {
                    Some(text.pos + text.galley.size() / 2.0)
                }
                _ => None,
            });
            (at, actions)
        };
        run(Vec::new());
        let at = run(Vec::new()).0.expect("the label is drawn");
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        run(vec![egui::Event::PointerMoved(at)]);
        run(vec![button(true)]);
        run(vec![button(false)]).1
    }

    #[test]
    fn more_listings_load_from_a_button_while_some_are_left() {
        let listings = |left| {
            Status::Done(Results::Listings {
                query_id: "abc".into(),
                total: 40,
                left,
                rows: Vec::new(),
                estimate: None,
            })
        };
        let shows = |panel: &mut Panel, text: &str| texts(panel).iter().any(|(_, t)| t == text);
        let mut panel = panel();
        panel.status = listings(0);
        assert!(!shows(&mut panel, "Load more"));
        panel.status = listings(30);
        let actions = click(&mut panel, "Load more");
        assert!(matches!(actions[..], [Action::Search { more: true, .. }]));
        assert!(shows(&mut panel, "Searching…") && shows(&mut panel, "40 matched"));
        // A refusal counts down under the results, a failure offers the button again.
        panel.more = Status::RateLimited {
            until: SystemTime::now() + Duration::from_secs(60),
        };
        assert!(
            texts(&mut panel)
                .iter()
                .any(|(_, t)| t.starts_with("Rate limited: try again in "))
        );
        assert!(!shows(&mut panel, "Load more") && shows(&mut panel, "40 matched"));
        panel.more = Status::Failed("offline".into());
        assert!(shows(&mut panel, "offline") && shows(&mut panel, "Load more"));
    }

    #[test]
    fn a_failed_search_says_why_and_can_be_sent_again() {
        let mut panel = panel();
        panel.status = Status::Failed("cannot reach the trade site".into());
        assert!(
            texts(&mut panel)
                .iter()
                .any(|(_, t)| t == "cannot reach the trade site")
        );
        let actions = click(&mut panel, "Search");
        assert!(matches!(actions[..], [Action::Search { more: false, .. }]));
    }

    #[test]
    fn enter_searches_and_escape_closes() {
        let mut panel = panel();
        let actions = frame(&mut panel, vec![key(egui::Key::Enter)]);
        assert!(matches!(
            actions[..],
            [Action::Search { generation: 1, .. }]
        ));
        let actions = frame(&mut panel, vec![key(egui::Key::Escape)]);
        assert_eq!(actions, [Action::Close]);
    }

    #[test]
    fn ages_read_in_the_largest_unit() {
        let now = listed_at("2026-12-27T12:00:00Z").unwrap();
        assert_eq!(age("2026-12-27T11:55:00Z", now), "5m");
        assert_eq!(age("2026-12-27T09:00:00Z", now), "3h");
        assert_eq!(age("2026-12-25T12:00:00Z", now), "2d");
        assert_eq!(age("garbage", now), "");
    }
}
