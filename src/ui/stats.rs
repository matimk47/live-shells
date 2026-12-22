//! Read-only profile statistics and a snapshot of the paused run.

use super::*;

const ROWS_PER_PAGE: usize = 12;
const BESTS_SECTION: &str = "Personal bests";

type StatRow = (&'static str, String);

struct StatPage {
    heading: &'static str,
    rows: Vec<StatRow>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Tab {
    #[default]
    Lifetime,
    Bests,
    Run,
}

impl Tab {
    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Lifetime => "Lifetime",
            Self::Bests => BESTS_SECTION,
            Self::Run => "Current run",
        }
    }

    fn pages(self, profile: &crate::persistence::ProfileData, session: &Session) -> Vec<StatPage> {
        if self == Self::Run {
            return vec![StatPage {
                heading: Self::Run.title(),
                rows: run_rows(session),
            }];
        }
        let mut pages = Vec::new();
        for (heading, rows) in crate::achievements::stats_sections(profile) {
            let is_best = matches!(heading, BESTS_SECTION | "Fastest wins");
            if is_best != (self == Self::Bests) {
                continue;
            }
            for group in rows.chunks(ROWS_PER_PAGE) {
                pages.push(StatPage {
                    heading,
                    rows: group
                        .iter()
                        .map(|(label, value)| {
                            let display = value
                                .parse::<u64>()
                                .map_or_else(|_| value.clone(), format_score);
                            (*label, display)
                        })
                        .collect(),
                });
            }
        }
        if self == Self::Bests {
            pages.sort_by_key(|page| page.heading != BESTS_SECTION);
        }
        if pages.is_empty() {
            pages.push(StatPage {
                heading: self.title(),
                rows: Vec::new(),
            });
        }
        pages
    }
}

fn run_rows(session: &Session) -> Vec<StatRow> {
    if !session.live_run() {
        return Vec::new();
    }
    let run = &session.run;
    let game = &session.game;
    let seconds = run.run_time as u32;
    vec![
        ("Mode", run.rules.mode.label().into()),
        ("Chamber", format_score(u64::from(run.depth) + 1)),
        (
            "Furthest chamber",
            format_score(u64::from(run.best_depth.max(run.depth)) + 1),
        ),
        (
            "Chambers cleared",
            format_score(u64::from(run.streak) + u64::from(game.world.cleared)),
        ),
        ("Score", format_score(game.score)),
        ("Best score", format_score(run.best_score.max(game.score))),
        ("Current combo", format!("×{}", game.combo.max(1))),
        (
            "Best combo",
            format!("×{}", run.best_combo.max(game.best_combo).max(1)),
        ),
        ("Hits taken", format_score(u64::from(run.damage_taken))),
        (
            "Combat time",
            format!("{}:{:02}", seconds / 60, seconds % 60),
        ),
        (
            "Challenges",
            if run.rules.seals.is_empty() {
                run.rules.seals.label()
            } else {
                format!(
                    "{} · {} {}",
                    run.rules.seals.label(),
                    sim::modes::BURDEN_LABEL,
                    run.rules.seals.burden()
                )
            },
        ),
    ]
}

#[derive(Default)]
pub(super) struct View {
    pub(super) tab: Tab,
    page: usize,
    pub(super) clicked_page: i8,
}

impl View {
    pub(super) fn select(&mut self, tab: Tab) -> bool {
        if self.tab == tab {
            return false;
        }
        *self = Self { tab, ..default() };
        true
    }

    pub(super) fn step(
        &mut self,
        direction: i8,
        profile: &crate::persistence::ProfileData,
        session: &Session,
    ) -> bool {
        if direction == 0 {
            return false;
        }
        let pages = self.tab.pages(profile, session).len();
        let next = self
            .page
            .saturating_add_signed(isize::from(direction))
            .min(pages - 1);
        std::mem::replace(&mut self.page, next) != next
    }
}

pub(super) fn spawn(
    commands: &mut Commands,
    root: Entity,
    menu: &MenuState,
    profile: &crate::persistence::ProfileData,
    session: &Session,
    fonts: &UiFonts,
    kit: &Kit,
) {
    let panel = commands
        .spawn((
            Node {
                width: px(640),
                max_width: percent(96),
                flex_direction: FlexDirection::Column,
                row_gap: px(12),
                padding: Slab::Panel.pad(24.0, 18.0).with_top(px(36)),
                ..default()
            },
            kit.slab(Slab::Panel),
        ))
        .id();
    commands.entity(root).add_child(panel);
    kit::heading(commands, kit, fonts, panel, MenuPage::Stats.heading(), 26.0);

    let tabs = commands
        .spawn(Node {
            column_gap: px(5),
            row_gap: px(5),
            flex_wrap: FlexWrap::Wrap,
            ..default()
        })
        .id();
    commands.entity(panel).add_child(tabs);
    for (idx, &row) in MenuPage::Stats.rows().iter().enumerate() {
        let focused = idx == menu.focus;
        let slab = menu.row_slab(idx);
        let button = commands
            .spawn((
                RowButton(idx),
                Node {
                    flex_grow: 1.0,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    padding: slab.pad(9.0, 7.0),
                    ..default()
                },
                kit.slab(slab),
            ))
            .observe(
                move |_: On<PointerOver>, device: Res<InputDevice>, mut menu: ResMut<MenuState>| {
                    if *device == InputDevice::Kbm {
                        menu.focus = idx;
                    }
                },
            )
            .observe(move |_: On<PointerClick>, mut menu: ResMut<MenuState>| {
                menu.focus = idx;
                menu.clicked = Some(idx);
            })
            .id();
        let title = if row == MenuRow::Back && menu.standalone {
            "Close"
        } else {
            row.title()
        };
        let label = kit::text(
            commands,
            &fonts.display,
            title,
            15.0,
            if focused { TEXT_DARK } else { TEXT_IVORY },
        );
        commands.entity(label).insert(RowLabel(idx));
        commands.entity(button).add_child(label);
        commands.entity(tabs).add_child(button);
    }

    let pages = menu.stats.tab.pages(profile, session);
    let page = menu.stats.page.min(pages.len() - 1);
    let StatPage { heading, rows } = &pages[page];
    let table = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(1),
                min_height: if pages.len() > 1 { px(408) } else { auto() },
                padding: Slab::Well.pad(12.0, 10.0),
                ..default()
            },
            kit.slab(Slab::Well),
        ))
        .id();
    commands.entity(panel).add_child(table);
    let header = commands
        .spawn(Node {
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: px(12),
            margin: UiRect::bottom(px(6)),
            ..default()
        })
        .id();
    let title = kit::text(commands, &fonts.display, heading, 18.0, TEXT_BRASS);
    commands.entity(header).add_child(title);
    if menu.stats.tab != Tab::Run {
        let known = match crate::achievements::title(profile) {
            Some(title) => format!("{}, the {title}", profile.nickname),
            None => profile.nickname.clone(),
        };
        let name = kit::text(commands, &fonts.ui, &known, 14.0, TEXT_MUTED);
        commands.entity(header).add_child(name);
    }
    commands.entity(table).add_child(header);
    if rows.is_empty() {
        let message = if menu.stats.tab == Tab::Run {
            "Start a run to see its stats."
        } else {
            "No stats recorded yet."
        };
        let label = kit::text(commands, &fonts.ui, message, 16.0, TEXT_MUTED);
        commands.entity(table).add_child(label);
    }
    for (name, value) in rows {
        let line = commands
            .spawn((
                Node {
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    column_gap: px(16),
                    padding: Slab::Tile.pad(10.0, 3.0),
                    ..default()
                },
                kit.slab(Slab::Tile),
            ))
            .id();
        let name = kit::text(commands, &fonts.ui, name, 16.0, TEXT_IVORY);
        let value = kit::text(commands, &fonts.display, value, 16.0, TEXT_BRASS);
        commands
            .entity(value)
            .insert(TextLayout::justify(Justify::Right));
        commands.entity(line).add_children(&[name, value]);
        commands.entity(table).add_child(line);
    }

    if menu.stats.tab == Tab::Lifetime && page == 0 && profile.has_legacy_stats {
        let note = kit::text(
            commands,
            &fonts.ui,
            "Chamber totals include earlier play. Runs started and other newer stats count from when tracking began.",
            14.0,
            TEXT_MUTED,
        );
        commands.entity(note).insert(Node {
            margin: UiRect::top(px(6)),
            ..default()
        });
        commands.entity(table).add_child(note);
    }

    if pages.len() > 1 {
        let pager = commands
            .spawn(Node {
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                column_gap: px(12),
                ..default()
            })
            .id();
        commands.entity(panel).add_child(pager);
        page_button(commands, pager, fonts, kit, -1, page > 0);
        let number = kit::text(
            commands,
            &fonts.ui,
            &format!("{} / {}", page + 1, pages.len()),
            14.0,
            TEXT_BRASS,
        );
        commands.entity(pager).add_child(number);
        page_button(commands, pager, fonts, kit, 1, page + 1 < pages.len());
    }
    let legend = if pages.len() > 1 {
        "← / →  Focus · Enter / A  Select · ↑ / ↓  Page · Esc / B  Back"
    } else {
        "← / →  Focus · Enter / A  Select · Esc / B  Back"
    };
    let legend = kit::legend(commands, kit, fonts, legend);
    commands.entity(panel).add_child(legend);
}

fn page_button(
    commands: &mut Commands,
    pager: Entity,
    fonts: &UiFonts,
    kit: &Kit,
    direction: i8,
    enabled: bool,
) {
    let slab = if enabled { Slab::Tile } else { Slab::Well };
    let button = commands
        .spawn((
            Node {
                padding: slab.pad(9.0, 3.0),
                ..default()
            },
            kit.slab(slab),
        ))
        .id();
    if enabled {
        commands
            .entity(button)
            .observe(move |_: On<PointerClick>, mut menu: ResMut<MenuState>| {
                menu.stats.clicked_page = direction;
            });
    }
    let title = if direction < 0 {
        "‹ Previous"
    } else {
        "Next ›"
    };
    let color = if enabled { TEXT_IVORY } else { TEXT_MUTED };
    let label = kit::text(commands, &fonts.ui, title, 14.0, color);
    commands.entity(button).add_child(label);
    commands.entity(pager).add_child(button);
}
