//! Minimal controller-navigable Pause overlay and soft death-reset fade scrim.
//! Per SPEC.md §7, this is the only UI allowed in the game.

use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input_focus::tab_navigation::TabIndex;
use bevy::input_focus::{FocusCause, FocusedInput, InputFocus};
use bevy::picking::events::{PointerClick, PointerOver};
use bevy::prelude::*;
use bevy::text::{
    EditableText, EditableTextFilter, EditableTextSystems, LetterSpacing, TextCursorStyle,
};
use bevy::ui::{BackgroundGradient, ColorStop, LinearGradient};
use bevy::ui_widgets::{SelectAllOnFocus, TextInput};
use bevy::window::PrimaryWindow;

use crate::GameContent;
use crate::audio::AudioMix;
use crate::camera::PixelMode;
use crate::frame_cap::FrameCap;
use crate::sandbox::Sandbox;
use crate::session::{
    BANNER_SECS, DEATH_LOCKOUT_SECS, ENTER_TRANSITION_SECS, EXIT_TRANSITION_SECS, Intent,
    RESET_FADE_SECS, RunPhase, Session, TransitionPhase,
};
use crate::vfx::Shake;

/// The window height the UI is laid out for; it scales with anything taller or shorter.
const DESIGN_HEIGHT: f32 = 720.0;
/// Seconds the screen stays dark at launch, while the shaders compile, and then takes to clear.
const BOOT_HOLD_SECS: f32 = 1.1;
const BOOT_FADE_SECS: f32 = 0.8;
const BOOT_DUSK: Color = Color::srgb_u8(0x10, 0x0B, 0x1E);
const VOLUME_STEP: f32 = 0.05;
const STICK_NAV_THRESHOLD: f32 = 0.55;
const STICK_REPEAT_INITIAL: f32 = 0.34;
const STICK_REPEAT_FAST: f32 = 0.14;
/// Digits the frame cap box takes.
const CAP_DIGITS: usize = 6;
/// The caps that left and right step through, for a pad with nothing to type with. The last
/// stands for no cap.
const CAP_STEPS: [u32; 10] = [30, 60, 90, 120, 144, 165, 180, 240, 360, u32::MAX];

/// Discrete screenshake levels mapped onto `Shake::scale`.
const SHAKE_LEVELS: [(f32, &str); 3] = [(1.0, "On"), (0.45, "Reduced"), (0.0, "Off")];

// Calm architectural slate + ivory + brass/turquoise accent palette.
const SCRIM_BG: Color = Color::srgba_u8(0x14, 0x16, 0x22, 0xBE);
const PANEL_BG: Color = Color::srgba_u8(0x1C, 0x20, 0x30, 0xEC);
const PANEL_BORDER: Color = Color::srgba_u8(0xC9, 0xA4, 0x5C, 0x55);
const ROW_FOCUS_BG: Color = Color::srgba_u8(0x2E, 0xE6, 0xD6, 0x26);
const ROW_FOCUS_BORDER: Color = Color::srgba_u8(0x2E, 0xE6, 0xD6, 0xA8);
const ROW_IDLE_BG: Color = Color::srgba_u8(0x00, 0x00, 0x00, 0x00);
const TEXT_IVORY: Color = Color::srgb_u8(0xFA, 0xF7, 0xF0);
const TEXT_MUTED: Color = Color::srgb_u8(0xB4, 0xBC, 0xCE);
const TEXT_ACCENT: Color = Color::srgb_u8(0x2E, 0xE6, 0xD6);
const TEXT_BRASS: Color = Color::srgb_u8(0xDF, 0xBA, 0x76);

#[derive(Resource, Default)]
pub struct Paused(pub bool);

/// Embedded OFL fonts: architectural serif display face for titles/banners and crisp sans
/// for HUD numbers, shell names, and menus — includes full glyphs (`·`, `×`, etc.).
#[derive(Resource, Clone)]
struct UiFonts {
    display: Handle<Font>,
    ui: Handle<Font>,
}

fn load_fonts(mut commands: Commands, mut fonts: ResMut<Assets<Font>>) {
    let display = fonts.add(Font::from_bytes(
        include_bytes!("../../assets/fonts/NotoSerifDisplay-Medium.ttf").to_vec(),
    ));
    let ui = fonts.add(Font::from_bytes(
        include_bytes!("../../assets/fonts/NotoSans-Medium.ttf").to_vec(),
    ));
    commands.insert_resource(UiFonts { display, ui });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum MenuRow {
    Resume,
    Master,
    Ambient,
    Sfx,
    Video,
    Restart,
    Quit,
    PixelMode,
    Retro,
    Screenshake,
    FrameCap,
    Back,
}

impl MenuRow {
    fn title(self) -> &'static str {
        match self {
            Self::Resume => "Resume",
            Self::Master => "Master Volume",
            Self::Ambient => "Ambient Volume",
            Self::Sfx => "SFX Volume",
            Self::Video => "Video Options",
            Self::Restart => "Restart Run",
            Self::Quit => "Quit",
            Self::PixelMode => "Pixel Mode",
            Self::Retro => "8-Bit Mode",
            Self::Screenshake => "Screenshake",
            Self::FrameCap => "Frame Cap",
            Self::Back => "Back",
        }
    }
}

/// Which panel of the pause menu is up.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MenuPage {
    #[default]
    Main,
    Video,
}

impl MenuPage {
    fn rows(self) -> &'static [MenuRow] {
        use MenuRow::*;
        match self {
            Self::Main => &[Resume, Master, Ambient, Sfx, Video, Restart, Quit],
            Self::Video => &[PixelMode, Retro, Screenshake, FrameCap, Back],
        }
    }

    fn heading(self) -> &'static str {
        match self {
            Self::Main => "PAUSED",
            Self::Video => "VIDEO",
        }
    }
}

/// Demo only: open the pause menu at this page as soon as play starts, for screenshots.
#[derive(Resource)]
pub struct StagedMenu(pub MenuPage);

#[derive(Resource, Default)]
struct MenuState {
    page: MenuPage,
    focus: usize,
    clicked: Option<usize>,
    /// The panel has to be built again, for another page.
    redraw: bool,
    stick_y_held: i8,
    stick_x_held: i8,
    stick_timer_y: f32,
    stick_timer_x: f32,
    /// What the frame cap box held at the end of the last frame, while it is being typed in.
    draft: Option<String>,
    /// Enter was pressed in the box.
    submitted: bool,
}

impl MenuState {
    /// Shows `page` with the focus on `row`.
    fn turn_to(&mut self, page: MenuPage, row: MenuRow) {
        self.page = page;
        self.focus = page.rows().iter().position(|&r| r == row).unwrap_or(0);
        self.clicked = None;
        self.redraw = true;
    }
}

#[derive(Component)]
struct Overlay;

#[derive(Component)]
struct RowButton(usize);

#[derive(Component)]
struct RowLabel(usize);

#[derive(Component)]
struct RowValue(usize);

#[derive(Component)]
struct FooterText;

/// The frame cap's text box, the border around it and the word shown while it is empty.
#[derive(Component)]
struct CapBox;

#[derive(Component)]
struct CapFrame;

#[derive(Component)]
struct CapHint;

#[derive(Component)]
struct LostFadeScrim;

#[derive(Component)]
struct BootCurtain;

#[derive(Component)]
struct ScoreHud;

#[derive(Component)]
struct ClearedBadge;

#[derive(Component)]
struct ComboHud;

#[derive(Component)]
struct HealthHud;

#[derive(Component)]
struct HealthPip(usize);

#[derive(Component)]
struct ClipHud;

#[derive(Component)]
struct ClipName;

#[derive(Component)]
struct ClipSlot(usize);

#[derive(Component)]
struct ClipCore(usize);

#[derive(Component)]
struct ScoreNumber;

#[derive(Component)]
struct ComboText;

#[derive(Component)]
struct ComboBarFill;

#[derive(Component)]
struct TransitionCurtain;

#[derive(Component)]
struct ChamberBanner;

#[derive(Component)]
struct BannerTitle;

#[derive(Component)]
struct BannerSub;

#[derive(Component)]
struct BannerRule;

#[derive(Component)]
struct TitleOverlay;

#[derive(Component)]
struct TitlePrompt;

#[derive(Component)]
struct DeathOverlay;

#[derive(Component)]
struct DeathStats;

#[derive(Component)]
struct DeathPrompt;

pub fn plugin(app: &mut App) {
    app.init_resource::<Paused>()
        .init_resource::<MenuState>()
        .add_systems(PreStartup, load_fonts)
        .add_systems(
            Startup,
            (
                spawn_lost_scrim,
                spawn_boot_curtain,
                spawn_score_hud,
                spawn_combo_hud,
                spawn_health_hud,
                spawn_clip_hud,
                spawn_transition_curtain,
                spawn_chamber_banner,
                spawn_title_overlay,
                spawn_death_overlay,
            ),
        )
        .add_systems(PreUpdate, scale_ui)
        .add_systems(
            Update,
            (
                handle_title_and_death_input,
                update_lost_scrim,
                lift_boot_curtain,
                update_transition_and_banner,
                update_score_hud,
                update_combo_hud,
                update_health_hud,
                update_clip_hud,
                toggle,
                navigate,
                quick_shortcuts,
                redraw_menu,
                sync_overlay,
                sync_cap_box,
            )
                .chain(),
        )
        .add_systems(PostUpdate, commit_cap.after(EditableTextSystems));
}

fn scale_ui(window: Query<&Window, With<PrimaryWindow>>, mut scale: ResMut<UiScale>) {
    let Ok(window) = window.single() else {
        return;
    };
    let wanted = (window.height() / DESIGN_HEIGHT).clamp(0.75, 3.0);
    if (scale.0 - wanted).abs() > 0.001 {
        scale.0 = wanted;
    }
}

/// A small square stood on its corner: the shape of the game's gems.
fn gem(commands: &mut Commands, size: f32, color: Color) -> Entity {
    commands
        .spawn((
            Node {
                width: px(size),
                height: px(size),
                border: UiRect::all(px(1.5)),
                ..default()
            },
            BackgroundColor(color),
            BorderColor::all(TEXT_IVORY.with_alpha(0.85)),
            UiTransform::from_rotation(Rot2::radians(std::f32::consts::FRAC_PI_4)),
        ))
        .id()
}

/// A dark plate that keeps a corner of the HUD readable over anything.
fn plate(padding: UiRect) -> (Node, BackgroundColor, BorderColor) {
    (
        Node {
            padding,
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(4)),
            ..default()
        },
        BackgroundColor(Color::srgba_u8(0x12, 0x12, 0x20, 0xB4)),
        BorderColor::all(Color::srgba_u8(0xDF, 0xBA, 0x76, 0x48)),
    )
}

fn spawn_transition_curtain(mut commands: Commands) {
    commands.spawn((
        TransitionCurtain,
        GlobalZIndex(15),
        Node {
            position_type: PositionType::Absolute,
            left: percent(-110),
            top: percent(0),
            width: percent(110),
            height: percent(100),
            border: UiRect::axes(px(4), px(0)),
            ..default()
        },
        BackgroundColor(Color::srgba_u8(0x14, 0x16, 0x22, 0xFA)),
        BorderColor::all(Color::srgba_u8(0xDF, 0xBA, 0x76, 0xD8)),
        Visibility::Hidden,
    ));
}

fn spawn_chamber_banner(mut commands: Commands, fonts: Res<UiFonts>) {
    let root = commands
        .spawn((
            ChamberBanner,
            GlobalZIndex(6),
            Node {
                position_type: PositionType::Absolute,
                top: px(88),
                left: percent(0),
                width: percent(100),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(5),
                ..default()
            },
            Visibility::Hidden,
        ))
        .id();

    let title = commands
        .spawn((
            BannerTitle,
            Text::new(""),
            TextFont {
                font: fonts.display.clone().into(),
                font_size: FontSize::Px(34.0),
                ..default()
            },
            LetterSpacing::Px(5.0),
            TextColor(TEXT_IVORY.with_alpha(0.0)),
            TextShadow {
                offset: Vec2::new(0.0, 1.5),
                color: Color::srgba_u8(0x10, 0x12, 0x1C, 0xB8),
            },
        ))
        .id();

    let rule = commands
        .spawn((
            BannerRule,
            Node {
                width: px(110),
                height: px(1),
                ..default()
            },
            BackgroundColor(TEXT_BRASS.with_alpha(0.0)),
        ))
        .id();

    let sub = commands
        .spawn((
            BannerSub,
            Text::new(""),
            TextFont {
                font: fonts.ui.clone().into(),
                font_size: FontSize::Px(14.0),
                ..default()
            },
            TextColor(TEXT_BRASS.with_alpha(0.0)),
        ))
        .id();

    commands.entity(root).add_children(&[title, rule, sub]);
}

#[allow(clippy::type_complexity)]
fn update_transition_and_banner(
    session: Res<Session>,
    mut curtain: Single<(&mut Node, &mut Visibility), With<TransitionCurtain>>,
    mut banner: Single<&mut Visibility, (With<ChamberBanner>, Without<TransitionCurtain>)>,
    mut title: Single<(&mut Text, &mut TextColor), With<BannerTitle>>,
    mut sub: Single<(&mut Text, &mut TextColor), (With<BannerSub>, Without<BannerTitle>)>,
    mut rule: Single<&mut BackgroundColor, With<BannerRule>>,
) {
    // Hades-style horizontal gold-trimmed dark sanctuary curtain sweep.
    match session.run.transition {
        TransitionPhase::None => {
            *curtain.1 = Visibility::Hidden;
        }
        TransitionPhase::Exiting { timer, .. } => {
            let t = (timer / EXIT_TRANSITION_SECS).clamp(0.0, 1.0);
            // Fast smooth ease-in-out sweep from left to cover whole screen.
            let ease = t * t * (3.0 - 2.0 * t);
            curtain.0.left = percent(-110.0 + ease * 105.0);
            *curtain.1 = Visibility::Visible;
        }
        TransitionPhase::Entering { timer } => {
            let t = (timer / ENTER_TRANSITION_SECS).clamp(0.0, 1.0);
            let ease = 1.0 - (1.0 - t) * (1.0 - t);
            curtain.0.left = percent(-5.0 + ease * 115.0);
            *curtain.1 = Visibility::Visible;
        }
    }

    // Whisper-clean Hades-style biome/chamber title banner fading in and away on entry.
    let left = session.run.banner_timer;
    if left <= 0.001 || session.run.banner_title.is_empty() {
        **banner = Visibility::Hidden;
        return;
    }
    **banner = Visibility::Visible;
    let elapsed = BANNER_SECS - left;
    let alpha = if elapsed < 0.32 {
        (elapsed / 0.32).clamp(0.0, 1.0)
    } else if left < 0.55 {
        (left / 0.55).clamp(0.0, 1.0)
    } else {
        1.0
    };
    if title.0.0 != session.run.banner_title {
        title.0.0 = session.run.banner_title.clone();
    }
    if sub.0.0 != session.run.banner_sub {
        sub.0.0 = session.run.banner_sub.clone();
    }
    title.1.0 = TEXT_IVORY.with_alpha(alpha * 0.94);
    sub.1.0 = TEXT_BRASS.with_alpha(alpha * 0.88);
    rule.0 = TEXT_BRASS.with_alpha(alpha * 0.65);
}

fn format_score(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn footer_line(session: &Session) -> String {
    format!(
        "Depth {} · Best {}    Score {} · Best {} · ×{}",
        session.run.depth,
        session.run.best_depth,
        format_score(session.game.score),
        format_score(session.run.best_score.max(session.game.score)),
        session.run.best_combo.max(session.game.best_combo).max(1),
    )
}

fn spawn_score_hud(mut commands: Commands, fonts: Res<UiFonts>) {
    let root = commands
        .spawn((
            ScoreHud,
            GlobalZIndex(2),
            Node {
                position_type: PositionType::Absolute,
                top: px(18),
                right: px(22),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexEnd,
                row_gap: px(6),
                ..default()
            },
        ))
        .id();

    let score = commands
        .spawn((
            ScoreNumber,
            Text::new("0"),
            TextFont {
                font: fonts.display.clone().into(),
                font_size: FontSize::Px(32.0),
                ..default()
            },
            TextColor(TEXT_IVORY),
            TextShadow {
                offset: Vec2::new(0.0, 1.5),
                color: Color::srgba_u8(0x10, 0x12, 0x1C, 0xB8),
            },
        ))
        .id();

    let cleared = commands
        .spawn((
            ClearedBadge,
            Node {
                padding: UiRect::axes(px(9), px(3)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(2)),
                ..default()
            },
            BackgroundColor(Color::srgba_u8(0x14, 0x1C, 0x26, 0xB8)),
            BorderColor::all(Color::srgba_u8(0x2E, 0xE6, 0xD6, 0xB8)),
            Visibility::Hidden,
        ))
        .with_child((
            Text::new("CLEARED"),
            TextFont {
                font: fonts.ui.clone().into(),
                font_size: FontSize::Px(13.0),
                ..default()
            },
            LetterSpacing::Px(3.0),
            TextColor(TEXT_ACCENT),
        ))
        .id();

    let backing = commands.spawn(plate(UiRect::axes(px(16), px(2)))).id();
    commands.entity(backing).add_child(score);
    commands.entity(root).add_children(&[backing, cleared]);
}

fn spawn_combo_hud(mut commands: Commands, fonts: Res<UiFonts>) {
    let root = commands
        .spawn((
            ComboHud,
            GlobalZIndex(2),
            Node {
                position_type: PositionType::Absolute,
                top: px(18),
                left: percent(0),
                width: percent(100),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(3),
                ..default()
            },
            Visibility::Hidden,
        ))
        .id();

    let combo_label = commands
        .spawn((
            ComboText,
            Text::new("×2"),
            TextFont {
                font: fonts.display.clone().into(),
                font_size: FontSize::Px(22.0),
                ..default()
            },
            TextColor(TEXT_ACCENT),
            TextShadow {
                offset: Vec2::new(0.0, 1.5),
                color: Color::srgba_u8(0x10, 0x12, 0x1C, 0xCC),
            },
        ))
        .id();

    let bar_bg = commands
        .spawn((
            Node {
                width: px(118),
                height: px(3),
                border: UiRect::all(px(0.5)),
                border_radius: BorderRadius::all(px(2)),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(Color::srgba_u8(0x14, 0x16, 0x22, 0x8A)),
            BorderColor::all(Color::srgba_u8(0xFA, 0xF7, 0xF0, 0x35)),
        ))
        .id();

    let bar_fill = commands
        .spawn((
            ComboBarFill,
            Node {
                width: percent(100),
                height: percent(100),
                border_radius: BorderRadius::all(px(2)),
                ..default()
            },
            BackgroundColor(TEXT_ACCENT),
        ))
        .id();

    commands.entity(bar_bg).add_child(bar_fill);
    commands.entity(root).add_children(&[combo_label, bar_bg]);
}

#[allow(clippy::type_complexity)]
fn update_score_hud(
    time: Res<Time>,
    paused: Res<Paused>,
    session: Res<Session>,
    mut hud: Single<&mut Visibility, With<ScoreHud>>,
    mut score_text: Single<(&mut Text, &mut TextColor), With<ScoreNumber>>,
    mut cleared_badge: Single<
        (&mut Visibility, &mut BorderColor),
        (With<ClearedBadge>, Without<ScoreHud>),
    >,
) {
    let hide = paused.0 || session.run.phase != RunPhase::Playing;
    **hud = if hide {
        Visibility::Hidden
    } else {
        Visibility::Visible
    };
    if hide {
        return;
    }

    let game = &session.game;
    let formatted = format_score(game.score);
    if score_text.0.0 != formatted {
        score_text.0.0 = formatted;
    }
    // Minimal translucent resting alpha that brightens cleanly on score gains.
    let pop = (1.0 - game.last_score_age / 0.28).clamp(0.0, 1.0);
    score_text.1.0 = TEXT_IVORY
        .with_alpha(0.72 + pop * 0.26)
        .mix(&TEXT_BRASS, pop * 0.65);

    if game.world.cleared {
        *cleared_badge.0 = Visibility::Visible;
        let pulse = 0.65 + 0.35 * (time.elapsed_secs() * 4.2).sin();
        *cleared_badge.1 = BorderColor::all(TEXT_ACCENT.mix(&TEXT_BRASS, pulse * 0.45));
    } else {
        *cleared_badge.0 = Visibility::Hidden;
    }
}

#[allow(clippy::type_complexity)]
fn update_combo_hud(
    paused: Res<Paused>,
    session: Res<Session>,
    mut combo_hud: Single<&mut Visibility, With<ComboHud>>,
    mut combo_text: Single<(&mut Text, &mut TextColor), With<ComboText>>,
    mut bar_fill: Single<(&mut Node, &mut BackgroundColor), With<ComboBarFill>>,
) {
    let hide = paused.0 || session.run.phase != RunPhase::Playing;
    let game = &session.game;
    if hide || game.combo < 2 || game.combo_timer <= 0.0 {
        **combo_hud = Visibility::Hidden;
        return;
    }
    **combo_hud = Visibility::Visible;
    let label = format!("×{}", game.combo);
    if combo_text.0.0 != label {
        combo_text.0.0 = label;
    }
    let heat = ((game.combo.saturating_sub(2)) as f32 / 6.0).clamp(0.0, 1.0);
    let accent = TEXT_ACCENT.mix(&Color::srgb(1.0, 0.70, 0.26), heat);
    combo_text.1.0 = accent;
    let frac = (game.combo_timer / sim::game::COMBO_WINDOW_SECS).clamp(0.0, 1.0) * 100.0;
    bar_fill.0.width = percent(frac);
    bar_fill.1.0 = accent;
}

fn spawn_health_hud(mut commands: Commands) {
    let (mut node, background, border) = plate(UiRect::axes(px(18), px(13)));
    node.position_type = PositionType::Absolute;
    node.top = px(18);
    node.left = px(22);
    node.align_items = AlignItems::Center;
    node.column_gap = px(18);
    let root = commands
        .spawn((HealthHud, GlobalZIndex(2), node, background, border))
        .id();

    for i in 0..3 {
        let pip = gem(&mut commands, 18.0, TEXT_ACCENT);
        commands.entity(pip).insert(HealthPip(i));
        commands.entity(root).add_child(pip);
    }
}

#[allow(clippy::type_complexity)]
fn update_health_hud(
    time: Res<Time>,
    paused: Res<Paused>,
    session: Res<Session>,
    mut hud: Single<&mut Visibility, With<HealthHud>>,
    mut pips: Query<
        (
            &HealthPip,
            &mut BackgroundColor,
            &mut BorderColor,
            &mut UiTransform,
            &mut Visibility,
        ),
        Without<HealthHud>,
    >,
    mut last_petals: Local<Option<u8>>,
    mut heal_flash: Local<f32>,
) {
    let dt = time.delta_secs().min(0.05);
    let hide = paused.0 || session.run.phase != RunPhase::Playing;
    **hud = if hide {
        Visibility::Hidden
    } else {
        Visibility::Visible
    };
    let player = &session.game.player;
    if let Some(prev) = *last_petals
        && player.petals > prev
    {
        *heal_flash = 0.75;
    }
    *last_petals = Some(player.petals);
    *heal_flash = (*heal_flash - dt).max(0.0);
    if hide {
        return;
    }
    let pulse = 0.5 + 0.5 * (time.elapsed_secs() * 7.0).sin();
    let low = player.petals == 1;
    let heal_t = (*heal_flash / 0.75).clamp(0.0, 1.0);
    let heal_gold = Color::srgb(0.45, 1.0, 0.72).mix(&Color::srgb(1.0, 0.90, 0.45), heal_t);
    for (pip, mut bg, mut border, mut xform, mut vis) in &mut pips {
        if pip.0 >= player.max_petals as usize {
            *vis = Visibility::Hidden;
            continue;
        }
        *vis = Visibility::Inherited;
        if (pip.0 as u8) < player.petals {
            let is_newest = (pip.0 as u8) == player.petals - 1;
            let color = if heal_t > 0.01 && is_newest {
                Color::srgba_u8(0x2E, 0xE6, 0xD6, 0xDC).mix(&heal_gold, heal_t)
            } else if heal_t > 0.01 {
                Color::srgba_u8(0x2E, 0xE6, 0xD6, 0xDC)
                    .mix(&Color::srgb(0.58, 1.0, 0.80), heal_t * 0.5)
            } else if low {
                Color::srgba(1.0, 0.34, 0.38, 0.72 + pulse * 0.26)
            } else {
                Color::srgba_u8(0x2E, 0xE6, 0xD6, 0xDC)
            };
            bg.0 = color;
            *border = BorderColor::all(if heal_t > 0.01 && is_newest {
                Color::srgb(1.0, 0.94, 0.55)
            } else {
                TEXT_IVORY.with_alpha(0.92)
            });
            let pop = if heal_t > 0.01 && is_newest {
                1.0 + heal_t * heal_t * 0.65
            } else if heal_t > 0.01 {
                1.0 + heal_t * 0.18
            } else {
                1.0
            };
            xform.scale = Vec2::splat(pop);
        } else {
            bg.0 = Color::srgba_u8(0x14, 0x16, 0x22, 0x38);
            *border = BorderColor::all(TEXT_MUTED.with_alpha(0.45));
            xform.scale = Vec2::ONE;
        }
    }
}

fn spawn_clip_hud(mut commands: Commands, fonts: Res<UiFonts>) {
    let root = commands
        .spawn((
            ClipHud,
            GlobalZIndex(2),
            Node {
                position_type: PositionType::Absolute,
                bottom: px(16),
                left: percent(0),
                width: percent(100),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(7),
                ..default()
            },
        ))
        .id();

    let name = commands
        .spawn((
            ClipName,
            Text::new("KINETIC"),
            TextFont {
                font: fonts.ui.clone().into(),
                font_size: FontSize::Px(15.0),
                ..default()
            },
            LetterSpacing::Px(3.0),
            TextColor(TEXT_IVORY.with_alpha(0.88)),
            TextShadow {
                offset: Vec2::new(0.0, 1.5),
                color: Color::srgba_u8(0x10, 0x12, 0x1C, 0xCC),
            },
        ))
        .id();

    let (mut node, background, border) = plate(UiRect::axes(px(24), px(4)));
    node.align_items = AlignItems::Center;
    node.justify_content = JustifyContent::Center;
    node.column_gap = px(20);
    node.height = px(52);
    let row = commands.spawn((node, background, border)).id();

    for i in 0..sim::tuning::shell::MAX_CLIP {
        let slot = commands
            .spawn((
                ClipSlot(i),
                Node {
                    width: px(22),
                    height: px(22),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    border: UiRect::all(px(1.5)),
                    border_radius: BorderRadius::all(px(3)),
                    ..default()
                },
                BackgroundColor(Color::srgba_u8(0x14, 0x16, 0x22, 0x80)),
                BorderColor::all(TEXT_IVORY.with_alpha(0.55)),
                UiTransform::from_rotation(Rot2::radians(std::f32::consts::FRAC_PI_4)),
            ))
            .id();
        let core = commands
            .spawn((
                ClipCore(i),
                Node {
                    width: px(12),
                    height: px(12),
                    border_radius: BorderRadius::all(px(2)),
                    ..default()
                },
                BackgroundColor(TEXT_ACCENT),
            ))
            .id();
        commands.entity(slot).add_child(core);
        commands.entity(row).add_child(slot);
    }

    commands.entity(root).add_children(&[name, row]);
}

#[allow(clippy::type_complexity)]
fn update_clip_hud(
    paused: Res<Paused>,
    session: Res<Session>,
    content: Res<GameContent>,
    mut hud: Single<&mut Visibility, With<ClipHud>>,
    mut label: Single<(&mut Text, &mut TextColor), With<ClipName>>,
    mut slots: Query<
        (&ClipSlot, &mut Node, &mut BackgroundColor, &mut BorderColor),
        (Without<ClipHud>, Without<ClipCore>),
    >,
    mut cores: Query<
        (&ClipCore, &mut Node, &mut BackgroundColor),
        (Without<ClipHud>, Without<ClipSlot>),
    >,
) {
    let hide = paused.0 || session.run.phase != RunPhase::Playing;
    **hud = if hide {
        Visibility::Hidden
    } else {
        Visibility::Visible
    };
    if hide {
        return;
    }
    let game = &session.game;
    let next = game.up_next();
    let (title_text, title_color) = if let Some(idx) = next {
        let kit = &game.kits[idx];
        let shell_name = content
            .0
            .shell_def(&kit.id)
            .map(|d| d.name.to_uppercase())
            .unwrap_or_else(|| "SHELL".into());
        let col = if game.shells[idx].supercharged {
            Color::srgb_u8(0xFF, 0xD1, 0x66)
        } else {
            TEXT_IVORY.with_alpha(0.92)
        };
        (shell_name, col)
    } else {
        ("RECALL".into(), Color::srgb_u8(0xFF, 0xD9, 0xC4))
    };
    if label.0.0 != title_text {
        label.0.0 = title_text;
    }
    label.1.0 = title_color;

    let count = game.shells.len();
    for (slot, mut node, mut bg, mut border) in &mut slots {
        // Unused slots leave the layout altogether, so the row stays centred.
        if slot.0 >= count {
            node.display = Display::None;
            continue;
        }
        node.display = Display::Flex;
        let shell = &game.shells[slot.0];
        let is_next = next == Some(slot.0);
        let ready = matches!(
            shell.state,
            sim::shell::ShellState::Idle | sim::shell::ShellState::Caught
        );
        let size = if is_next { 30.0 } else { 20.0 };
        node.width = px(size);
        node.height = px(size);
        node.border = UiRect::all(px(if is_next { 2.2 } else { 1.4 }));
        if shell.supercharged && ready {
            bg.0 = Color::srgba_u8(0x2E, 0x24, 0x10, 0xC8);
            *border = BorderColor::all(Color::srgb_u8(0xFF, 0xD1, 0x66));
        } else if is_next {
            bg.0 = Color::srgba_u8(0x14, 0x18, 0x26, 0xCC);
            *border = BorderColor::all(TEXT_IVORY.with_alpha(0.95));
        } else if ready {
            bg.0 = Color::srgba_u8(0x14, 0x16, 0x22, 0x92);
            *border = BorderColor::all(TEXT_IVORY.with_alpha(0.45));
        } else {
            bg.0 = Color::srgba_u8(0x14, 0x16, 0x22, 0x36);
            *border = BorderColor::all(TEXT_MUTED.with_alpha(0.35));
        }
    }
    for (core, mut node, mut bg) in &mut cores {
        if core.0 >= count {
            continue;
        }
        let shell = &game.shells[core.0];
        let kit = &game.kits[core.0];
        let is_next = next == Some(core.0);
        let ready = matches!(
            shell.state,
            sim::shell::ShellState::Idle | sim::shell::ShellState::Caught
        );
        let base = if shell.supercharged && ready {
            Color::srgb_u8(0xFF, 0xD1, 0x66)
        } else {
            kit.color
                .map(|[r, g, b]| Color::srgb_u8(r, g, b))
                .unwrap_or(TEXT_ACCENT)
        };
        let core_size = if is_next {
            20.0
        } else if ready {
            12.0
        } else {
            6.0
        };
        node.width = px(core_size);
        node.height = px(core_size);
        bg.0 = if ready {
            base.with_alpha(if is_next { 1.0 } else { 0.85 })
        } else {
            base.with_alpha(0.28)
        };
    }
}

fn spawn_boot_curtain(mut commands: Commands) {
    // Under the title, so the name is there from the first frame.
    commands.spawn((
        BootCurtain,
        GlobalZIndex(9),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
        BackgroundColor(BOOT_DUSK),
    ));
}

fn lift_boot_curtain(
    mut commands: Commands,
    time: Res<Time<Real>>,
    curtain: Query<(Entity, &mut BackgroundColor), With<BootCurtain>>,
) {
    for (entity, mut color) in curtain {
        let gone = (time.elapsed_secs() - BOOT_HOLD_SECS) / BOOT_FADE_SECS;
        if gone >= 1.0 {
            commands.entity(entity).despawn();
        } else {
            color.0 = BOOT_DUSK.with_alpha(1.0 - gone.max(0.0));
        }
    }
}

fn spawn_lost_scrim(mut commands: Commands) {
    commands.spawn((
        LostFadeScrim,
        GlobalZIndex(5),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
        BackgroundColor(Color::srgba_u8(0x16, 0x18, 0x24, 0x00)),
        Visibility::Hidden,
    ));
}

/// One line of the title screen or a heading.
fn label(
    commands: &mut Commands,
    text: &str,
    font: &Handle<Font>,
    size: f32,
    spacing: f32,
    color: Color,
) -> Entity {
    commands
        .spawn((
            Text::new(text),
            TextFont {
                font: font.clone().into(),
                font_size: FontSize::Px(size),
                ..default()
            },
            LetterSpacing::Px(spacing),
            TextColor(color),
            TextShadow {
                offset: Vec2::new(0.0, size * 0.06 + 1.0),
                color: Color::srgba_u8(0x0C, 0x0A, 0x18, 0xD8),
            },
        ))
        .id()
}

fn spawn_title_overlay(mut commands: Commands, fonts: Res<UiFonts>) {
    // Night falls over the top and bottom of the screen, leaving the court lit between.
    let dusk = |alpha| Color::srgba_u8(0x10, 0x0B, 0x1E, alpha);
    let root = commands
        .spawn((
            TitleOverlay,
            GlobalZIndex(10),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                padding: UiRect::axes(px(0), px(46)),
                ..default()
            },
            BackgroundGradient::from(LinearGradient::to_bottom(vec![
                ColorStop::percent(dusk(0xF4), 0.0),
                ColorStop::percent(dusk(0xB0), 30.0),
                ColorStop::percent(dusk(0x10), 48.0),
                ColorStop::percent(dusk(0x20), 66.0),
                ColorStop::percent(dusk(0xF0), 100.0),
            ])),
            Visibility::Hidden,
        ))
        .id();

    let header = commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: px(4),
            ..default()
        })
        .id();
    let gems = commands
        .spawn(Node {
            align_items: AlignItems::Center,
            column_gap: px(20),
            margin: UiRect::bottom(px(10)),
            ..default()
        })
        .id();
    let row = [
        gem(&mut commands, 11.0, TEXT_ACCENT),
        gem(&mut commands, 17.0, Color::srgb_u8(0xFF, 0xD1, 0x66)),
        gem(&mut commands, 11.0, Color::srgb_u8(0xFF, 0x7B, 0x54)),
    ];
    commands.entity(gems).add_children(&row);
    let title = label(
        &mut commands,
        "LIVE SHELLS",
        &fonts.display,
        96.0,
        10.0,
        TEXT_IVORY,
    );
    let sub = label(
        &mut commands,
        "&  R E C A L L",
        &fonts.display,
        27.0,
        3.0,
        TEXT_BRASS,
    );
    commands.entity(header).add_children(&[gems, title, sub]);

    let footer = commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: px(22),
            ..default()
        })
        .id();
    let prompt = label(
        &mut commands,
        "PRESS ANY KEY",
        &fonts.ui,
        21.0,
        6.0,
        TEXT_IVORY,
    );
    commands.entity(prompt).insert(TitlePrompt);
    let keys = commands
        .spawn(Node {
            align_items: AlignItems::Center,
            column_gap: px(26),
            ..default()
        })
        .id();
    for (key, does) in [
        ("WASD", "skate"),
        ("MOUSE", "aim"),
        ("LEFT CLICK", "fire"),
        ("HOLD RIGHT", "recall"),
        ("SPACE", "dash"),
    ] {
        let pair = commands
            .spawn(Node {
                align_items: AlignItems::Center,
                column_gap: px(8),
                ..default()
            })
            .id();
        let key = label(&mut commands, key, &fonts.ui, 13.0, 1.0, TEXT_ACCENT);
        let does = label(&mut commands, does, &fonts.ui, 13.0, 0.0, TEXT_MUTED);
        commands.entity(pair).add_children(&[key, does]);
        commands.entity(keys).add_child(pair);
    }
    commands.entity(footer).add_children(&[prompt, keys]);
    commands.entity(root).add_children(&[header, footer]);
}

fn spawn_death_overlay(mut commands: Commands, fonts: Res<UiFonts>) {
    let root = commands
        .spawn((
            DeathOverlay,
            GlobalZIndex(12),
            Node {
                position_type: PositionType::Absolute,
                top: percent(0),
                left: percent(0),
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: px(12),
                ..default()
            },
            Visibility::Hidden,
        ))
        .id();

    let title = commands
        .spawn((
            Text::new("FALLEN"),
            LetterSpacing::Px(12.0),
            TextFont {
                font: fonts.display.clone().into(),
                font_size: FontSize::Px(72.0),
                ..default()
            },
            TextColor(Color::srgba_u8(0xFA, 0xF7, 0xF0, 0xF0)),
        ))
        .id();
    let rule = commands
        .spawn((
            Node {
                width: px(96),
                height: px(1),
                ..default()
            },
            BackgroundColor(Color::srgba(0.95, 0.34, 0.38, 0.78)),
        ))
        .id();
    let stats = commands
        .spawn((
            DeathStats,
            Text::new(""),
            TextFont {
                font: fonts.ui.clone().into(),
                font_size: FontSize::Px(18.0),
                ..default()
            },
            TextColor(TEXT_MUTED),
        ))
        .id();
    let prompt = commands
        .spawn((
            DeathPrompt,
            Text::new("PRESS ANY KEY"),
            TextFont {
                font: fonts.ui.clone().into(),
                font_size: FontSize::Px(16.0),
                ..default()
            },
            LetterSpacing::Px(5.0),
            TextColor(TEXT_IVORY.with_alpha(0.0)),
        ))
        .id();
    commands
        .entity(root)
        .add_children(&[title, rule, stats, prompt]);
}

#[allow(clippy::too_many_arguments)]
fn handle_title_and_death_input(
    time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    pads: Query<&Gamepad>,
    content: Res<GameContent>,
    mut session: ResMut<Session>,
    mut title_vis: Single<&mut Visibility, With<TitleOverlay>>,
    mut title_prompt: Single<&mut TextColor, With<TitlePrompt>>,
    mut death_vis: Single<&mut Visibility, (With<DeathOverlay>, Without<TitleOverlay>)>,
    mut death_stats: Single<&mut Text, With<DeathStats>>,
    mut death_prompt: Single<&mut TextColor, (With<DeathPrompt>, Without<TitlePrompt>)>,
) {
    let any_pressed = keys.get_just_pressed().next().is_some()
        || mouse.get_just_pressed().next().is_some()
        || pads
            .iter()
            .any(|p| p.digital().get_just_pressed().next().is_some());
    let pulse = 0.45 + 0.45 * (time.elapsed_secs() * 3.1).sin();

    match session.run.phase {
        RunPhase::Title { .. } => {
            **title_vis = Visibility::Visible;
            **death_vis = Visibility::Hidden;
            title_prompt.0 = TEXT_IVORY.with_alpha(0.45 + pulse * 0.6);
            if any_pressed {
                session.run.phase = RunPhase::Launching { timer: 0.0 };
                **title_vis = Visibility::Hidden;
            }
        }
        RunPhase::Dying { timer } => {
            **title_vis = Visibility::Hidden;
            **death_vis = Visibility::Visible;
            let stats = format!(
                "{}   ·   BEST {}",
                format_score(session.game.score),
                format_score(session.run.best_score.max(session.game.score)),
            );
            if death_stats.0 != stats {
                death_stats.0 = stats;
            }
            if timer >= DEATH_LOCKOUT_SECS {
                death_prompt.0 = TEXT_IVORY.with_alpha(pulse);
                if any_pressed {
                    session.reset_run(&content.0);
                    **death_vis = Visibility::Hidden;
                }
            } else {
                death_prompt.0 = TEXT_IVORY.with_alpha(0.0);
            }
        }
        _ => {
            **title_vis = Visibility::Hidden;
            **death_vis = Visibility::Hidden;
        }
    }
}

fn update_lost_scrim(
    session: Res<Session>,
    mut scrim: Single<(&mut BackgroundColor, &mut Visibility), With<LostFadeScrim>>,
) {
    let fade = (session.run.lost_fade / RESET_FADE_SECS).clamp(0.0, 1.0);
    if fade <= 0.001 {
        *scrim.1 = Visibility::Hidden;
        return;
    }
    let alpha = fade * fade * (3.0 - 2.0 * fade);
    *scrim.1 = Visibility::Visible;
    // Slate-crimson veil keeps the shattered shockwave faintly glowing underneath.
    scrim.0.0 = Color::srgba(0.11, 0.06, 0.10, alpha * 0.80);
}

fn shake_index(scale: f32) -> usize {
    if scale >= 0.75 {
        0
    } else if scale >= 0.2 {
        1
    } else {
        2
    }
}

fn row_value(row: MenuRow, mix: &AudioMix, pixel_mode: &PixelMode, shake: &Shake) -> String {
    match row {
        MenuRow::Master => format!("{}%", (mix.master * 100.0).round() as u32),
        MenuRow::Ambient => format!("{}%", (mix.ambient * 100.0).round() as u32),
        MenuRow::Sfx => format!("{}%", (mix.sfx * 100.0).round() as u32),
        MenuRow::PixelMode => on_off(pixel_mode.enabled),
        MenuRow::Retro => on_off(pixel_mode.retro),
        MenuRow::Video => "›".into(),
        MenuRow::Screenshake => SHAKE_LEVELS[shake_index(shake.scale)].1.into(),
        // The frame cap shows in its own box.
        MenuRow::Resume | MenuRow::FrameCap | MenuRow::Restart | MenuRow::Quit | MenuRow::Back => {
            String::new()
        }
    }
}

fn on_off(on: bool) -> String {
    if on { "On" } else { "Off" }.into()
}

fn cap_text(cap: FrameCap) -> String {
    cap.0.map_or_else(String::new, |fps| fps.to_string())
}

/// What was typed, as a cap. Anything but a number above zero turns it off.
fn parse_cap(text: &str) -> FrameCap {
    FrameCap(text.parse().ok())
}

/// The next cap up or down from `cap`, which need not be one of the steps.
fn step_cap(cap: FrameCap, dir: i8) -> FrameCap {
    let now = cap.0.map_or(u32::MAX, |fps| fps.get());
    let next = if dir > 0 {
        CAP_STEPS.iter().find(|&&step| step > now)
    } else {
        CAP_STEPS.iter().rev().find(|&&step| step < now)
    };
    let wrapped = CAP_STEPS[if dir > 0 { 0 } else { CAP_STEPS.len() - 1 }];
    let next = next.copied().unwrap_or(wrapped);
    parse_cap(&if next == u32::MAX {
        String::new()
    } else {
        next.to_string()
    })
}

fn step_volume(value: &mut f32, dir: i8) {
    let snapped = (*value / VOLUME_STEP).round() * VOLUME_STEP;
    *value = (snapped + f32::from(dir) * VOLUME_STEP).clamp(0.0, 1.0);
    // Avoid `-0.0` or lingering float dust.
    if *value < 0.001 {
        *value = 0.0;
    } else if *value > 0.999 {
        *value = 1.0;
    }
}

fn cycle_shake(shake: &mut Shake, dir: i8) {
    let cur = shake_index(shake.scale) as i32;
    let next = (cur + i32::from(dir)).rem_euclid(SHAKE_LEVELS.len() as i32) as usize;
    shake.scale = SHAKE_LEVELS[next].0;
}

fn apply_adjust(
    row: MenuRow,
    dir: i8,
    mix: &mut AudioMix,
    pixel_mode: &mut PixelMode,
    shake: &mut Shake,
) {
    match row {
        MenuRow::Master => step_volume(&mut mix.master, dir),
        MenuRow::Ambient => step_volume(&mut mix.ambient, dir),
        MenuRow::Sfx => step_volume(&mut mix.sfx, dir),
        MenuRow::PixelMode => pixel_mode.toggle_pixel(),
        MenuRow::Retro => pixel_mode.toggle_retro(),
        MenuRow::Screenshake => cycle_shake(shake, dir),
        MenuRow::Resume
        | MenuRow::Video
        | MenuRow::FrameCap
        | MenuRow::Restart
        | MenuRow::Quit
        | MenuRow::Back => {}
    }
}

/// The text box for the frame cap: digits only, and typing replaces what was there.
fn spawn_cap_box(commands: &mut Commands, cap: FrameCap, fonts: &UiFonts) -> Entity {
    let font = TextFont {
        font: fonts.ui.clone().into(),
        font_size: FontSize::Px(17.5),
        ..default()
    };
    let frame = commands
        .spawn((
            CapFrame,
            Node {
                padding: UiRect::axes(px(8), px(0)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(3)),
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba_u8(0x0E, 0x10, 0x1A, 0xD0)),
            BorderColor::all(PANEL_BORDER),
        ))
        .id();
    let text = commands
        .spawn((
            CapBox,
            TextInput,
            EditableText {
                max_characters: Some(CAP_DIGITS),
                visible_width: Some(CAP_DIGITS as f32),
                ..EditableText::new(cap_text(cap))
            },
            EditableTextFilter::new(|c| c.is_ascii_digit()),
            SelectAllOnFocus,
            // What lets a click focus it.
            TabIndex(0),
            font.clone(),
            TextColor(TEXT_BRASS),
            TextCursorStyle {
                color: TEXT_ACCENT,
                selection_color: TEXT_ACCENT.with_alpha(0.3),
                ..default()
            },
        ))
        .observe(
            |key: On<FocusedInput<KeyboardInput>>, mut menu: ResMut<MenuState>| {
                let pressed = key.input.state.is_pressed() && !key.input.repeat;
                if pressed && key.input.logical_key == Key::Enter {
                    menu.submitted = true;
                }
            },
        )
        .id();
    let hint = commands
        .spawn((
            CapHint,
            Text::new("Off"),
            font,
            TextColor(TEXT_MUTED),
            Node {
                position_type: PositionType::Absolute,
                left: px(8),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .id();
    commands.entity(frame).add_children(&[text, hint]);
    frame
}

fn resume_game(
    paused: &mut Paused,
    time: &mut Time<Virtual>,
    commands: &mut Commands,
    overlay: &Query<Entity, With<Overlay>>,
) {
    paused.0 = false;
    time.unpause();
    for entity in overlay {
        commands.entity(entity).despawn();
    }
}

fn spawn_overlay(
    commands: &mut Commands,
    menu: &MenuState,
    mix: &AudioMix,
    pixel_mode: &PixelMode,
    shake: &Shake,
    cap: FrameCap,
    session: &Session,
    fonts: &UiFonts,
) {
    let root = commands
        .spawn((
            Overlay,
            GlobalZIndex(20),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(SCRIM_BG),
        ))
        .id();

    let panel = commands
        .spawn((
            Node {
                width: px(396),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(px(28)),
                row_gap: px(6),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(10)),
                ..default()
            },
            BackgroundColor(PANEL_BG),
            BorderColor::all(PANEL_BORDER),
        ))
        .id();
    commands.entity(root).add_child(panel);

    let title = commands
        .spawn((
            Text::new(menu.page.heading()),
            TextFont {
                font: fonts.display.clone().into(),
                font_size: FontSize::Px(30.0),
                ..default()
            },
            TextColor(TEXT_IVORY),
            Node {
                margin: UiRect::bottom(px(8)),
                ..default()
            },
        ))
        .id();
    commands.entity(panel).add_child(title);

    let divider = commands
        .spawn((
            Node {
                width: percent(100),
                height: px(1),
                margin: UiRect::bottom(px(10)),
                ..default()
            },
            BackgroundColor(PANEL_BORDER),
        ))
        .id();
    commands.entity(panel).add_child(divider);

    for (idx, row) in menu.page.rows().iter().copied().enumerate() {
        let focused = idx == menu.focus;
        let btn = commands
            .spawn((
                RowButton(idx),
                Node {
                    width: percent(100),
                    padding: UiRect::axes(px(14), px(8)),
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    border: UiRect::left(px(3)),
                    border_radius: BorderRadius::all(px(4)),
                    ..default()
                },
                BackgroundColor(if focused { ROW_FOCUS_BG } else { ROW_IDLE_BG }),
                BorderColor::all(if focused {
                    ROW_FOCUS_BORDER
                } else {
                    Color::NONE
                }),
            ))
            .observe(move |_: On<PointerOver>, mut menu: ResMut<MenuState>| {
                menu.focus = idx;
            })
            .observe(move |_: On<PointerClick>, mut menu: ResMut<MenuState>| {
                menu.focus = idx;
                menu.clicked = Some(idx);
            })
            .id();

        let label = commands
            .spawn((
                RowLabel(idx),
                Text::new(row.title()),
                TextFont {
                    font: fonts.ui.clone().into(),
                    font_size: FontSize::Px(19.0),
                    ..default()
                },
                TextColor(if focused { TEXT_IVORY } else { TEXT_MUTED }),
            ))
            .id();

        if row == MenuRow::FrameCap {
            let cap_box = spawn_cap_box(commands, cap, fonts);
            commands.entity(btn).add_children(&[label, cap_box]);
            commands.entity(panel).add_child(btn);
            continue;
        }

        let value = commands
            .spawn((
                RowValue(idx),
                Text::new(row_value(row, mix, pixel_mode, shake)),
                TextFont {
                    font: fonts.ui.clone().into(),
                    font_size: FontSize::Px(17.5),
                    ..default()
                },
                TextColor(if focused { TEXT_ACCENT } else { TEXT_BRASS }),
            ))
            .id();

        commands.entity(btn).add_children(&[label, value]);
        commands.entity(panel).add_child(btn);
    }

    let footer_divider = commands
        .spawn((
            Node {
                width: percent(100),
                height: px(1),
                margin: UiRect::new(px(0), px(0), px(12), px(8)),
                ..default()
            },
            BackgroundColor(Color::srgba_u8(0xC9, 0xA4, 0x5C, 0x33)),
        ))
        .id();
    commands.entity(panel).add_child(footer_divider);

    let footer = commands
        .spawn((
            FooterText,
            Text::new(footer_line(session)),
            TextFont {
                font: fonts.ui.clone().into(),
                font_size: FontSize::Px(13.5),
                ..default()
            },
            TextColor(TEXT_MUTED),
        ))
        .id();
    commands.entity(panel).add_child(footer);
}

#[allow(clippy::too_many_arguments)]
fn toggle(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    mix: Res<AudioMix>,
    pixel_mode: Res<PixelMode>,
    shake: Res<Shake>,
    cap: Res<FrameCap>,
    session: Res<Session>,
    fonts: Res<UiFonts>,
    staged: Option<Res<StagedMenu>>,
    mut menu: ResMut<MenuState>,
    mut paused: ResMut<Paused>,
    mut time: ResMut<Time<Virtual>>,
    mut intent: ResMut<Intent>,
    mut commands: Commands,
    overlay: Query<Entity, With<Overlay>>,
) {
    // Escape in the frame cap box only leaves the box.
    let escape = keys.just_pressed(KeyCode::Escape) && menu.draft.is_none();
    let start = pads.iter().any(|p| p.just_pressed(GamepadButton::Start));
    let cancel = paused.0 && pads.iter().any(|p| p.just_pressed(GamepadButton::East));
    let pressed = escape || start || staged.is_some();
    // Nothing pressed while paused may leak into the game.
    if paused.0 || pressed {
        intent.0 = default();
    }
    if !pressed && !cancel {
        return;
    }
    if paused.0 {
        // Escape and B step back a page; Start closes from anywhere.
        if !start && menu.page == MenuPage::Video {
            menu.turn_to(MenuPage::Main, MenuRow::Video);
        } else if escape || start || cancel {
            resume_game(&mut paused, &mut time, &mut commands, &overlay);
        }
        return;
    }
    if session.run.phase != RunPhase::Playing {
        return;
    }
    paused.0 = true;
    menu.page = staged.as_ref().map_or_else(MenuPage::default, |s| s.0);
    if staged.is_some() {
        commands.remove_resource::<StagedMenu>();
    }
    menu.focus = 0;
    menu.clicked = None;
    menu.redraw = false;
    menu.stick_y_held = 0;
    menu.stick_x_held = 0;
    menu.stick_timer_y = 0.0;
    menu.stick_timer_x = 0.0;
    menu.draft = None;
    menu.submitted = false;
    time.pause();
    spawn_overlay(
        &mut commands,
        &menu,
        &mix,
        &pixel_mode,
        &shake,
        *cap,
        &session,
        &fonts,
    );
}

/// Builds the panel again after the menu has turned to another page.
#[allow(clippy::too_many_arguments)]
fn redraw_menu(
    paused: Res<Paused>,
    mix: Res<AudioMix>,
    pixel_mode: Res<PixelMode>,
    shake: Res<Shake>,
    cap: Res<FrameCap>,
    session: Res<Session>,
    fonts: Res<UiFonts>,
    mut menu: ResMut<MenuState>,
    mut commands: Commands,
    overlay: Query<Entity, With<Overlay>>,
) {
    if !menu.redraw || !paused.0 {
        return;
    }
    menu.redraw = false;
    for entity in &overlay {
        commands.entity(entity).despawn();
    }
    spawn_overlay(
        &mut commands,
        &menu,
        &mix,
        &pixel_mode,
        &shake,
        *cap,
        &session,
        &fonts,
    );
}

fn stick_step(value: f32, held: &mut i8, timer: &mut f32, dt: f32) -> i8 {
    let dir = if value >= STICK_NAV_THRESHOLD {
        1
    } else if value <= -STICK_NAV_THRESHOLD {
        -1
    } else {
        0
    };
    if dir == 0 {
        *held = 0;
        *timer = 0.0;
        return 0;
    }
    if dir != *held {
        *held = dir;
        *timer = STICK_REPEAT_INITIAL;
        return dir;
    }
    *timer -= dt;
    if *timer <= 0.0 {
        *timer = STICK_REPEAT_FAST;
        return dir;
    }
    0
}

#[derive(SystemParam)]
struct MenuSettings<'w> {
    mix: ResMut<'w, AudioMix>,
    pixel_mode: ResMut<'w, PixelMode>,
    shake: ResMut<'w, Shake>,
    cap: ResMut<'w, FrameCap>,
}

#[allow(clippy::too_many_arguments)]
fn navigate(
    real: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    content: Res<GameContent>,
    mut menu: ResMut<MenuState>,
    mut paused: ResMut<Paused>,
    mut time: ResMut<Time<Virtual>>,
    mut settings: MenuSettings,
    mut focus: ResMut<InputFocus>,
    cap_box: Query<Entity, With<CapBox>>,
    mut session: ResMut<Session>,
    mut sandbox: ResMut<Sandbox>,
    mut exit: MessageWriter<AppExit>,
    mut commands: Commands,
    overlay: Query<Entity, With<Overlay>>,
) {
    if !paused.0 {
        return;
    }
    let dt = real.delta_secs().min(0.05);

    // The frame cap box has the keyboard while it is being typed in.
    let typing = menu.draft.is_some();
    let key = |code| !typing && keys.just_pressed(code);

    let dpad_up = key(KeyCode::ArrowUp)
        || key(KeyCode::KeyW)
        || pads.iter().any(|p| p.just_pressed(GamepadButton::DPadUp));
    let dpad_down = key(KeyCode::ArrowDown)
        || key(KeyCode::KeyS)
        || pads.iter().any(|p| p.just_pressed(GamepadButton::DPadDown));
    let dpad_left = key(KeyCode::ArrowLeft)
        || key(KeyCode::KeyA)
        || pads.iter().any(|p| p.just_pressed(GamepadButton::DPadLeft));
    let dpad_right = key(KeyCode::ArrowRight)
        || key(KeyCode::KeyD)
        || pads
            .iter()
            .any(|p| p.just_pressed(GamepadButton::DPadRight));

    let stick_y = pads
        .iter()
        .map(|p| p.left_stick().y)
        .find(|v| v.abs() >= STICK_NAV_THRESHOLD)
        .unwrap_or(0.0);
    let stick_x = pads
        .iter()
        .map(|p| p.left_stick().x)
        .find(|v| v.abs() >= STICK_NAV_THRESHOLD)
        .unwrap_or(0.0);

    // Note: Bevy's left stick Y is positive UP, so invert to match row indices (0 = top).
    let state = &mut *menu;
    let sy = stick_step(
        -stick_y,
        &mut state.stick_y_held,
        &mut state.stick_timer_y,
        dt,
    );
    let sx = stick_step(
        stick_x,
        &mut state.stick_x_held,
        &mut state.stick_timer_x,
        dt,
    );

    let move_y = i8::from(dpad_down) - i8::from(dpad_up) + sy;
    let move_x = i8::from(dpad_right) - i8::from(dpad_left) + sx;
    let pad_confirm = pads.iter().any(|p| p.just_pressed(GamepadButton::South));
    // A pad has nothing to type with: using it leaves the box, keeping what was typed.
    if typing && (move_y != 0 || move_x != 0 || pad_confirm) {
        focus.clear();
        return;
    }
    // Toggle may have turned the page this frame; its rows are not up yet.
    if state.redraw {
        return;
    }
    let rows = state.page.rows();
    if move_y != 0 {
        let len = rows.len() as i32;
        state.focus = (state.focus as i32 + i32::from(move_y)).rem_euclid(len) as usize;
    }

    let row = rows[state.focus];
    if move_x != 0 {
        if row == MenuRow::FrameCap {
            *settings.cap = step_cap(*settings.cap, move_x.signum());
        } else {
            apply_adjust(
                row,
                move_x.signum(),
                &mut settings.mix,
                &mut settings.pixel_mode,
                &mut settings.shake,
            );
        }
    }

    let clicked = state.clicked.take().map(|idx| rows[idx]);
    let confirm = key(KeyCode::Enter) || key(KeyCode::Space) || pad_confirm;
    if let Some(target) = clicked.or(confirm.then_some(row)) {
        activate_row(
            target,
            state,
            &mut paused,
            &mut time,
            &mut settings.pixel_mode,
            &mut settings.shake,
            &mut focus,
            &cap_box,
            &mut session,
            &mut sandbox,
            &content,
            &mut exit,
            &mut commands,
            &overlay,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn activate_row(
    row: MenuRow,
    menu: &mut MenuState,
    paused: &mut Paused,
    time: &mut Time<Virtual>,
    pixel_mode: &mut PixelMode,
    shake: &mut Shake,
    focus: &mut ResMut<InputFocus>,
    cap_box: &Query<Entity, With<CapBox>>,
    session: &mut Session,
    sandbox: &mut Sandbox,
    content: &GameContent,
    exit: &mut MessageWriter<AppExit>,
    commands: &mut Commands,
    overlay: &Query<Entity, With<Overlay>>,
) {
    match row {
        MenuRow::Resume => resume_game(paused, time, commands, overlay),
        MenuRow::PixelMode => pixel_mode.toggle_pixel(),
        MenuRow::Retro => pixel_mode.toggle_retro(),
        MenuRow::Video => menu.turn_to(MenuPage::Video, MenuRow::PixelMode),
        MenuRow::Back => menu.turn_to(MenuPage::Main, MenuRow::Video),
        MenuRow::Screenshake => cycle_shake(shake, 1),
        MenuRow::FrameCap => {
            if let Ok(id) = cap_box.single()
                && focus.get() != Some(id)
            {
                focus.set(id, FocusCause::Navigated);
            }
        }
        MenuRow::Restart => {
            sandbox.active = false;
            session.reset_run(&content.0);
            resume_game(paused, time, commands, overlay);
        }
        MenuRow::Quit => {
            exit.write(AppExit::Success);
        }
        MenuRow::Master | MenuRow::Ambient | MenuRow::Sfx => {}
    }
}

fn quick_shortcuts(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    paused: Res<Paused>,
    menu: Res<MenuState>,
    mut pixel_mode: ResMut<PixelMode>,
    mut exit: MessageWriter<AppExit>,
) {
    if !paused.0 {
        return;
    }
    let key = |code| menu.draft.is_none() && keys.just_pressed(code);
    if key(KeyCode::KeyP) || pads.iter().any(|p| p.just_pressed(GamepadButton::North)) {
        pixel_mode.toggle_pixel();
    }
    if key(KeyCode::KeyQ) || pads.iter().any(|p| p.just_pressed(GamepadButton::Select)) {
        exit.write(AppExit::Success);
    }
}

#[allow(clippy::type_complexity)]
fn sync_overlay(
    paused: Res<Paused>,
    menu: Res<MenuState>,
    mix: Res<AudioMix>,
    pixel_mode: Res<PixelMode>,
    shake: Res<Shake>,
    session: Res<Session>,
    mut buttons: Query<(&RowButton, &mut BackgroundColor, &mut BorderColor)>,
    mut labels: Query<(&RowLabel, &mut TextColor)>,
    mut values: Query<(&RowValue, &mut Text, &mut TextColor), Without<RowLabel>>,
    mut footer: Query<&mut Text, (With<FooterText>, Without<RowValue>)>,
) {
    if !paused.0 {
        return;
    }
    for (btn, mut bg, mut border) in &mut buttons {
        let focused = btn.0 == menu.focus;
        bg.0 = if focused { ROW_FOCUS_BG } else { ROW_IDLE_BG };
        *border = BorderColor::all(if focused {
            ROW_FOCUS_BORDER
        } else {
            Color::NONE
        });
    }
    for (label, mut color) in &mut labels {
        color.0 = if label.0 == menu.focus {
            TEXT_IVORY
        } else {
            TEXT_MUTED
        };
    }
    for (val, mut text, mut color) in &mut values {
        let Some(&row) = menu.page.rows().get(val.0) else {
            continue;
        };
        let next = row_value(row, &mix, &pixel_mode, &shake);
        if text.0 != next {
            text.0 = next;
        }
        color.0 = if val.0 == menu.focus {
            TEXT_ACCENT
        } else {
            TEXT_BRASS
        };
    }
    for mut line in &mut footer {
        let next = footer_line(&session);
        if line.0 != next {
            line.0 = next;
        }
    }
}

/// Shows the cap in its box, leaving alone whatever is being typed there.
fn sync_cap_box(
    menu: Res<MenuState>,
    focus: Res<InputFocus>,
    cap: Res<FrameCap>,
    mut boxes: Query<(Entity, &mut EditableText), With<CapBox>>,
    mut frames: Query<&mut BorderColor, With<CapFrame>>,
    mut hints: Query<&mut Visibility, With<CapHint>>,
) {
    let Ok((id, mut text)) = boxes.single_mut() else {
        return;
    };
    let focused = focus.get() == Some(id);
    let wanted = cap_text(*cap);
    if !focused && menu.draft.is_none() && text.value() != wanted.as_str() {
        text.editor_mut().set_text(&wanted);
    }
    for mut border in &mut frames {
        border.set_if_neq(BorderColor::all(if focused {
            ROW_FOCUS_BORDER
        } else {
            PANEL_BORDER
        }));
    }
    for mut hint in &mut hints {
        hint.set_if_neq(if !focused && text.value() == "" {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

/// Takes what was typed in the frame cap box once the typing is over: on Enter, on a click or
/// pad press elsewhere, or as the menu closes. Escape leaves the cap as it was. Runs after
/// the frame's keystrokes have reached the box.
fn commit_cap(
    keys: Res<ButtonInput<KeyCode>>,
    boxes: Query<(Entity, &EditableText), With<CapBox>>,
    mut focus: ResMut<InputFocus>,
    mut menu: ResMut<MenuState>,
    mut cap: ResMut<FrameCap>,
) {
    let submitted = std::mem::take(&mut menu.submitted);
    let typed = match boxes.iter().find(|(id, _)| focus.get() == Some(*id)) {
        Some((_, text)) if submitted => {
            focus.clear();
            menu.draft = None;
            Some(text.value().to_string())
        }
        Some((_, text)) => {
            menu.draft = Some(text.value().to_string());
            None
        }
        None => {
            let escaped = keys.just_pressed(KeyCode::Escape);
            menu.draft.take().filter(|_| !escaped)
        }
    };
    if let Some(typed) = typed {
        cap.set_if_neq(parse_cap(&typed));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_steps_clamp_and_snap_cleanly() {
        let mut vol = 0.85;
        step_volume(&mut vol, 1);
        assert!((vol - 0.90).abs() < 1e-4);
        step_volume(&mut vol, 1);
        step_volume(&mut vol, 1);
        assert_eq!(vol, 1.0);

        let mut low = 0.02;
        step_volume(&mut low, -1);
        assert_eq!(low, 0.0);
    }

    #[test]
    fn screenshake_cycles_all_three_levels() {
        let mut shake = Shake::default();
        assert_eq!(shake_index(shake.scale), 0);
        cycle_shake(&mut shake, 1);
        assert_eq!(shake.scale, 0.45);
        cycle_shake(&mut shake, 1);
        assert_eq!(shake.scale, 0.0);
        cycle_shake(&mut shake, 1);
        assert_eq!(shake.scale, 1.0);
        cycle_shake(&mut shake, -1);
        assert_eq!(shake.scale, 0.0);
    }

    #[test]
    fn score_formats_with_commas() {
        assert_eq!(format_score(0), "0");
        assert_eq!(format_score(950), "950");
        assert_eq!(format_score(1_250), "1,250");
        assert_eq!(format_score(12_345_678), "12,345,678");
    }

    #[test]
    fn stick_repeat_fires_immediately_then_repeats() {
        let mut held = 0;
        let mut timer = 0.0;
        assert_eq!(stick_step(0.8, &mut held, &mut timer, 0.016), 1);
        assert_eq!(stick_step(0.8, &mut held, &mut timer, 0.10), 0);
        assert_eq!(stick_step(0.8, &mut held, &mut timer, 0.30), 1);
        assert_eq!(stick_step(0.0, &mut held, &mut timer, 0.016), 0);
        assert_eq!(held, 0);
    }

    fn rows_shown(app: &mut App) -> usize {
        app.world_mut()
            .query::<&RowButton>()
            .iter(app.world())
            .count()
    }

    #[test]
    fn video_options_open_from_the_menu_and_escape_steps_back_out() {
        let (mut app, window, _) = cap_input_app(None);
        let tap = |app: &mut App, code, logical| key_tap(app, window, code, logical, None);
        // Down from Resume to Video Options.
        for _ in 0..4 {
            tap(&mut app, KeyCode::ArrowDown, Key::ArrowDown);
        }
        tap(&mut app, KeyCode::Enter, Key::Enter);
        assert_eq!(app.world().resource::<MenuState>().page, MenuPage::Video);
        assert_eq!(rows_shown(&mut app), MenuPage::Video.rows().len());

        // Pixel Mode, then 8-Bit Mode below it, which takes its place.
        tap(&mut app, KeyCode::Enter, Key::Enter);
        assert!(app.world().resource::<PixelMode>().enabled);
        tap(&mut app, KeyCode::ArrowDown, Key::ArrowDown);
        tap(&mut app, KeyCode::Enter, Key::Enter);
        let mode = app.world().resource::<PixelMode>();
        assert!(mode.retro && !mode.enabled);

        tap(&mut app, KeyCode::Escape, Key::Escape);
        let menu = app.world().resource::<MenuState>();
        assert_eq!(menu.page, MenuPage::Main);
        assert_eq!(menu.page.rows()[menu.focus], MenuRow::Video);
        assert_eq!(rows_shown(&mut app), MenuPage::Main.rows().len());
        assert!(app.world().resource::<Paused>().0);

        tap(&mut app, KeyCode::Escape, Key::Escape);
        assert!(!app.world().resource::<Paused>().0);
    }

    #[test]
    fn cap_parsing_and_stepping_cover_custom_values_and_wrapping() {
        use std::num::NonZeroU32;
        let cap = |fps| FrameCap(NonZeroU32::new(fps));

        assert_eq!(parse_cap(""), FrameCap(None));
        assert_eq!(parse_cap("0"), FrameCap(None));
        assert_eq!(parse_cap("000"), FrameCap(None));
        assert_eq!(parse_cap("abc"), FrameCap(None));
        assert_eq!(parse_cap("0120"), cap(120));
        assert_eq!(parse_cap("999999"), cap(999_999));

        assert_eq!(step_cap(cap(137), 1), cap(144));
        assert_eq!(step_cap(cap(137), -1), cap(120));
        assert_eq!(step_cap(cap(360), 1), FrameCap(None));
        assert_eq!(step_cap(FrameCap(None), 1), cap(30));
        assert_eq!(step_cap(cap(30), -1), FrameCap(None));
        assert_eq!(step_cap(FrameCap(None), -1), cap(360));
    }

    fn cap_input_app(initial: Option<u32>) -> (App, Entity, Entity) {
        use bevy::input::InputPlugin;
        use bevy::input_focus::{InputDispatchPlugin, InputFocusPlugin};
        use bevy::text::TextPlugin;
        use bevy::ui_widgets::TextInputPlugin;

        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            WindowPlugin {
                primary_window: None,
                exit_condition: bevy::window::ExitCondition::DontExit,
                ..default()
            },
            InputPlugin,
            InputFocusPlugin,
            InputDispatchPlugin,
            TextPlugin,
            bevy::picking::DefaultPickingPlugins,
            bevy::ui::UiPlugin,
            TextInputPlugin,
        ))
        .init_asset::<Image>()
        .init_asset::<TextureAtlasLayout>();
        let mut fonts = app.world_mut().resource_mut::<Assets<Font>>();
        let ui = fonts.add(Font::from_bytes(
            include_bytes!("../../assets/fonts/NotoSans-Medium.ttf").to_vec(),
        ));
        let ui_fonts = UiFonts {
            display: ui.clone(),
            ui,
        };
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/content");
        let catalog = sim::registry::Catalog::load(&root).expect("shipped content loads");
        let shape = catalog
            .content
            .shapes
            .iter()
            .find(|s| s.id == crate::session::DEFAULT_SHAPE)
            .expect("default shape");
        let session = Session::new(shape, &catalog, crate::session::FIXED_SEED);
        let content = GameContent(catalog);
        let window = app
            .world_mut()
            .spawn((Window::default(), PrimaryWindow))
            .id();
        let initial_cap = FrameCap(initial.and_then(std::num::NonZeroU32::new));
        app.insert_resource(ui_fonts)
            .insert_resource(content)
            .insert_resource(session)
            .insert_resource(initial_cap)
            .init_resource::<Paused>()
            .init_resource::<MenuState>()
            .init_resource::<AudioMix>()
            .init_resource::<PixelMode>()
            .init_resource::<Shake>()
            .init_resource::<Sandbox>()
            .init_resource::<Intent>()
            .add_systems(
                Update,
                (
                    toggle,
                    navigate,
                    quick_shortcuts,
                    redraw_menu,
                    sync_overlay,
                    sync_cap_box,
                )
                    .chain(),
            )
            .add_systems(PostUpdate, commit_cap.after(EditableTextSystems));

        // Pause and attach the box so the full pause-menu path runs.
        app.world_mut().resource_mut::<Paused>().0 = true;
        let overlay = app.world_mut().spawn(Overlay).id();
        let fonts_clone = app.world().resource::<UiFonts>().clone();
        let frame_id = {
            let mut cmd = app.world_mut().commands();
            let frame = spawn_cap_box(&mut cmd, initial_cap, &fonts_clone);
            cmd.entity(overlay).add_child(frame);
            frame
        };
        app.update();
        let input_id = app
            .world_mut()
            .query_filtered::<Entity, With<CapBox>>()
            .iter(app.world())
            .find(|e| {
                app.world()
                    .get::<ChildOf>(*e)
                    .is_some_and(|c| c.parent() == frame_id)
            })
            .unwrap();
        (app, window, input_id)
    }

    fn key_tap(app: &mut App, window: Entity, code: KeyCode, logical: Key, text: Option<&str>) {
        use bevy::input::ButtonState;
        use bevy::input::keyboard::KeyboardInput;
        app.world_mut().write_message(KeyboardInput {
            key_code: code,
            logical_key: logical.clone(),
            state: ButtonState::Pressed,
            text: text.map(Into::into),
            repeat: false,
            window,
        });
        app.update();
        app.world_mut().write_message(KeyboardInput {
            key_code: code,
            logical_key: logical,
            state: ButtonState::Released,
            text: None,
            repeat: false,
            window,
        });
        app.update();
    }

    #[test]
    fn typing_digits_and_enter_commits_cap_and_blocks_menu_shortcuts() {
        let (mut app, window, input) = cap_input_app(None);
        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(input, FocusCause::Navigated);
        app.update();

        let pixel_before = app.world().resource::<PixelMode>().enabled;
        // Letters should be filtered out and not toggle pixel mode or quit.
        key_tap(
            &mut app,
            window,
            KeyCode::KeyP,
            Key::Character("p".into()),
            Some("p"),
        );
        key_tap(
            &mut app,
            window,
            KeyCode::KeyQ,
            Key::Character("q".into()),
            Some("q"),
        );
        assert_eq!(app.world().resource::<PixelMode>().enabled, pixel_before);
        assert!(app.world().resource::<Paused>().0);

        for (code, ch) in [
            (KeyCode::Digit1, "1"),
            (KeyCode::Digit3, "3"),
            (KeyCode::Digit7, "7"),
        ] {
            key_tap(&mut app, window, code, Key::Character(ch.into()), Some(ch));
        }
        assert_eq!(app.world().resource::<FrameCap>().0, None);

        key_tap(&mut app, window, KeyCode::Enter, Key::Enter, None);
        assert_eq!(
            app.world().resource::<FrameCap>().0,
            std::num::NonZeroU32::new(137)
        );
        assert_eq!(app.world().resource::<InputFocus>().get(), None);
        assert!(app.world().resource::<Paused>().0);
    }

    #[test]
    fn escape_cancels_draft_without_closing_menu_or_changing_cap() {
        let (mut app, window, input) = cap_input_app(Some(180));
        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(input, FocusCause::Navigated);
        app.update();

        key_tap(
            &mut app,
            window,
            KeyCode::Digit9,
            Key::Character("9".into()),
            Some("9"),
        );
        key_tap(&mut app, window, KeyCode::Escape, Key::Escape, None);

        assert_eq!(
            app.world().resource::<FrameCap>().0,
            std::num::NonZeroU32::new(180)
        );
        assert_eq!(app.world().resource::<InputFocus>().get(), None);
        assert!(app.world().resource::<Paused>().0);
        assert_eq!(
            app.world().get::<EditableText>(input).unwrap().value(),
            "180"
        );
    }

    #[test]
    fn losing_focus_without_escape_commits_typed_cap() {
        let (mut app, window, input) = cap_input_app(Some(60));
        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(input, FocusCause::Navigated);
        app.update();

        for (code, ch) in [
            (KeyCode::Digit2, "2"),
            (KeyCode::Digit4, "4"),
            (KeyCode::Digit0, "0"),
        ] {
            key_tap(&mut app, window, code, Key::Character(ch.into()), Some(ch));
        }
        app.world_mut().resource_mut::<InputFocus>().clear();
        app.update();

        assert_eq!(
            app.world().resource::<FrameCap>().0,
            std::num::NonZeroU32::new(240)
        );
    }
}
