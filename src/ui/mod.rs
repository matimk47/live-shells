//! Minimal controller-navigable Pause overlay, `Y` Clip/Loadout UI, and soft death-reset fade scrim.
//! Per SPEC.md §7, these are the only overlays allowed in the game.

mod board;
mod gallery;
mod hub_ui;
pub(crate) use hub_ui::{SEALS_PAGES, stage_seals_page};
mod kit;
mod loadout;
mod plates;
mod stats;
mod tricks;

pub use loadout::LoadoutOpen;

use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input_focus::tab_navigation::TabIndex;
use bevy::input_focus::{FocusCause, FocusedInput, InputFocus};
use bevy::picking::events::{PointerClick, PointerOver};
use bevy::prelude::*;
use bevy::text::{
    EditableText, EditableTextFilter, EditableTextSystems, LetterSpacing, TextCursorStyle,
};
use bevy::ui::widget::NodeImageMode;
use bevy::ui_widgets::{SelectAllOnFocus, TextInput};
use bevy::window::PrimaryWindow;
use kit::{
    Art, GEM_CORAL, GEM_GOLD, GEM_ROSE, GEM_SOCKET, GEM_TEAL, Kit, Legend, Seal, Slab, SlabMaterial,
};

use crate::GameContent;
use crate::audio::AudioMix;
use crate::camera::PixelMode;
use crate::frame_cap::FrameCap;
use crate::input::InputDevice;
use crate::player::ShellStyle;
use crate::profiles::ProfileStore;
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
/// A petal still held.
const PETAL: Color = Color::srgb_u8(0xF6, 0xE3, 0xBF);
const PIP_SIZE: f32 = 25.0;
/// How long a seal takes to settle after a perfect catch.
const CHARGE_POP_SECS: f32 = 0.35;
/// Seal sizes in the clip: the one a shot would fire, one in hand, and one out in the world.
const CLIP_NEXT: f32 = 50.0;
const CLIP_READY: f32 = 38.0;
const CLIP_OUT: f32 = 32.0;
const STICK_NAV_THRESHOLD: f32 = 0.55;
const STICK_REPEAT_INITIAL: f32 = 0.34;
const STICK_REPEAT_FAST: f32 = 0.14;
/// Digits the frame cap box takes.
const CAP_DIGITS: usize = 6;
/// Max characters allowed in a player nickname.
const NICK_CHARS: usize = 16;
/// The caps that left and right step through, for a pad with nothing to type with. The last
/// stands for no cap.
const CAP_STEPS: [u32; 10] = [30, 60, 90, 120, 144, 165, 180, 240, 360, u32::MAX];

/// Discrete screenshake levels mapped onto `Shake::scale`.
const SHAKE_LEVELS: [(f32, &str); 3] = [(1.0, "On"), (0.45, "Reduced"), (0.0, "Off")];

// The game's own colours: dusk violet, sunlit sandstone, brass and crystal. The stone itself is
// cut in `kit`; these are what is written on it.
pub(super) const SCRIM_BG: Color = Color::srgba_u8(0x14, 0x0C, 0x0B, 0xC4);
pub(super) const TEXT_IVORY: Color = Color::srgb_u8(0xFB, 0xF0, 0xDC);
pub(super) const TEXT_MUTED: Color = Color::srgb_u8(0xC9, 0xB4, 0x9C);
pub(super) const TEXT_ACCENT: Color = Color::srgb_u8(0x2E, 0xE6, 0xD6);
pub(super) const TEXT_BRASS: Color = Color::srgb_u8(0xEC, 0xC4, 0x86);
/// Lettering carved into sandstone.
pub(super) const TEXT_DARK: Color = Color::srgb_u8(0x2E, 0x1D, 0x18);
/// The block letters' edge and the shadow under large lettering.
const LETTER_EDGE: Color = Color::srgb_u8(0x3A, 0x1C, 0x18);

#[derive(Resource, Default)]
pub struct Paused(pub bool);

/// A full-screen panel, opened from a courtyard station or from the pause menu.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Panel {
    #[default]
    None,
    Board,
    Seals,
    Achievements,
}

/// Figtree (OFL), embedded: semibold for names, headings and numbers, medium for sentences and
/// keys. Both have `·` and `×`.
#[derive(Resource, Clone)]
pub(super) struct UiFonts {
    display: Handle<Font>,
    pub(super) ui: Handle<Font>,
}

fn load_fonts(mut commands: Commands, mut fonts: ResMut<Assets<Font>>) {
    let display = fonts.add(Font::from_bytes(
        include_bytes!("../../assets/fonts/Figtree-SemiBold.ttf").to_vec(),
    ));
    let ui = fonts.add(Font::from_bytes(
        include_bytes!("../../assets/fonts/Figtree-Medium.ttf").to_vec(),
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
    Profile,
    Achievements,
    Stats,
    StatsTab(stats::Tab),
    Leaderboard,
    Hub,
    Restart,
    Quit,
    PixelMode,
    Retro,
    Screenshake,
    AimGuide,
    ShellStyle,
    ShellSpeed,
    Reload,
    FrameCap,
    ActiveProfile,
    Nickname,
    RandomName,
    CloakColor,
    Apparel(crate::wardrobe::Slot),
    ShaderFinish,
    NewProfile,
    DeleteProfile,
    Back,
}

impl MenuRow {
    fn title(self) -> &'static str {
        match self {
            Self::Resume => "Resume",
            Self::Master => "Volume",
            Self::Ambient => "Music Volume",
            Self::Sfx => "Effects Volume",
            Self::Video => "Video Options",
            Self::Profile => "Profile",
            Self::Achievements => "Achievements",
            Self::Stats => "Stats",
            Self::StatsTab(tab) => tab.title(),
            Self::Leaderboard => "Leaderboard",
            Self::Hub => "Back to Courtyard",
            Self::Restart => "Restart Run",
            Self::Quit => "Quit",
            Self::PixelMode => "Pixelated Look",
            Self::Retro => "8-Bit Mode",
            Self::Screenshake => "Screen Shake",
            Self::AimGuide => "Aim Guide",
            Self::ShellStyle => "Shell Style",
            Self::ShellSpeed => "Shell Speed",
            Self::Reload => "Reload",
            Self::FrameCap => "FPS Limit",
            Self::ActiveProfile => "Switch Profile",
            Self::Nickname => "Nickname",
            Self::RandomName => "Random Name",
            Self::Apparel(slot) => slot.label(),
            Self::CloakColor => "Cloak Color",
            Self::ShaderFinish => "Cloak Finish",
            Self::NewProfile => "New Profile",
            Self::DeleteProfile => "Delete Profile",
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
    Profile,
    Stats,
}

impl MenuPage {
    fn rows(self) -> &'static [MenuRow] {
        use MenuRow::*;
        match self {
            Self::Main => &[
                Resume,
                Master,
                Ambient,
                Sfx,
                Video,
                Profile,
                Achievements,
                Stats,
                Leaderboard,
                Hub,
                Restart,
                Quit,
            ],
            Self::Video => &[
                PixelMode,
                Retro,
                Screenshake,
                AimGuide,
                ShellStyle,
                ShellSpeed,
                Reload,
                FrameCap,
                Back,
            ],
            Self::Stats => &[
                StatsTab(stats::Tab::Lifetime),
                StatsTab(stats::Tab::Bests),
                StatsTab(stats::Tab::Run),
                Back,
            ],
            Self::Profile => &[
                ActiveProfile,
                Nickname,
                RandomName,
                Apparel(crate::wardrobe::Slot::Head),
                Apparel(crate::wardrobe::Slot::Shoulders),
                Apparel(crate::wardrobe::Slot::Skates),
                CloakColor,
                ShaderFinish,
                NewProfile,
                DeleteProfile,
                Back,
            ],
        }
    }

    fn heading(self) -> &'static str {
        match self {
            Self::Main => "PAUSED",
            Self::Video => "VIDEO",
            Self::Profile => "PROFILE",
            Self::Stats => "STATS",
        }
    }
    fn parent_row(self) -> MenuRow {
        match self {
            Self::Main => MenuRow::Resume,
            Self::Profile => MenuRow::Profile,
            Self::Video => MenuRow::Video,
            Self::Stats => MenuRow::Stats,
        }
    }
}

/// Demo only: open the pause menu at this page as soon as play starts, for screenshots.
#[derive(Resource)]
pub struct StagedMenu(pub MenuPage);

#[derive(Resource, Clone, Copy, Debug)]
pub(crate) enum StagedStatsTab {
    Bests,
    Current,
}

#[derive(Resource, Default)]
struct MenuState {
    page: MenuPage,
    /// True when opened directly from the world (e.g. Profile Mirror) rather than from Pause.
    standalone: bool,
    mirror_turn: f32,
    focus: usize,
    stats: stats::View,
    clicked: Option<usize>,
    /// The panel has to be built again, for another page.
    redraw: bool,
    /// Opened this frame: the press that did it is not also a choice inside.
    just_opened: bool,
    /// E opens the mirror as well as turning it, so it turns nothing until it is let go.
    opened_with_e: bool,
    stick_y_held: i8,
    stick_x_held: i8,
    stick_timer_y: f32,
    stick_timer_x: f32,
    /// What the frame cap box held at the end of the last frame, while it is being typed in.
    draft: Option<String>,
    /// Enter was pressed in the box.
    submitted: bool,
}

#[derive(SystemParam)]
pub(crate) struct Mirror<'w> {
    paused: Res<'w, Paused>,
    menu: Res<'w, MenuState>,
}

impl Mirror<'_> {
    pub fn turn(&self) -> f32 {
        self.menu.mirror_turn
    }

    pub fn open(&self, session: &Session) -> bool {
        self.paused.0 && self.menu.preview(session)
    }
}

impl MenuState {
    fn preview(&self, session: &Session) -> bool {
        self.page == MenuPage::Profile && session.in_hub()
    }

    fn row_slab(&self, idx: usize) -> Slab {
        if idx == self.focus {
            Slab::Lit
        } else if self.page.rows().get(idx) == Some(&MenuRow::StatsTab(self.stats.tab)) {
            Slab::Earned
        } else {
            Slab::Tile
        }
    }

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
struct RowMarker(usize);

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
struct NickBox;

#[derive(Component)]
struct NickFrame;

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
struct TrinketHud;

#[derive(Component)]
struct TrinketGem;

#[derive(Component)]
struct TrinketName;

#[derive(Resource, Default)]
struct TrinketCache(Option<String>);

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
struct ClipIcon(usize);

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
struct BannerGem;

#[derive(Component)]
struct TitleOverlay;

#[derive(Component)]
struct TitlePrompt;

#[derive(Component)]
struct TitleKey(usize);

#[derive(Component)]
struct DeathOverlay;

#[derive(Component)]
struct DeathTitle;

#[derive(Component)]
struct DeathRule;

#[derive(Component)]
struct DeathGem;

#[derive(Component)]
struct DeathQuip;

#[derive(Component)]
struct DeathStats;

#[derive(Component)]
struct DeathPrompt;

pub fn plugin(app: &mut App) {
    app.init_resource::<Paused>()
        .init_resource::<Panel>()
        .init_resource::<MenuState>()
        .init_resource::<TrinketCache>()
        .add_plugins((
            kit::plugin,
            loadout::plugin,
            hub_ui::plugin,
            board::plugin,
            gallery::plugin,
            plates::plugin,
            tricks::plugin,
        ))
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
                spawn_trinket_hud,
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
                update_trinket_hud,
                toggle,
                navigate,
                quick_shortcuts,
                redraw_menu,
                sync_overlay,
                sync_cap_box,
            )
                .chain(),
        )
        .add_systems(Update, sync_nick_box.after(sync_overlay))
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
        BackgroundColor(Color::srgba_u8(0x16, 0x0E, 0x0C, 0xFC)),
        BorderColor::all(Color::srgb_u8(0xC4, 0x9E, 0x5A)),
        Visibility::Hidden,
    ));
}

fn spawn_chamber_banner(mut commands: Commands, fonts: Res<UiFonts>, mut art: Art) {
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
            LetterSpacing::Px(3.0),
            TextColor(TEXT_IVORY.with_alpha(0.0)),
            TextShadow {
                offset: Vec2::new(0.0, 3.0),
                color: LETTER_EDGE.with_alpha(0.0),
            },
        ))
        .id();

    // A brass rule parted by a gem.
    let rule = commands
        .spawn(Node {
            align_items: AlignItems::Center,
            column_gap: px(10),
            ..default()
        })
        .id();
    let gem = art.gem(&mut commands, GEM_TEAL, 10.0);
    commands.entity(gem).insert(BannerGem);
    let line = |commands: &mut Commands| {
        commands
            .spawn((
                BannerRule,
                Node {
                    width: px(64),
                    height: px(2),
                    ..default()
                },
                BackgroundColor(TEXT_BRASS.with_alpha(0.0)),
            ))
            .id()
    };
    let (left, right) = (line(&mut commands), line(&mut commands));
    commands.entity(rule).add_children(&[left, gem, right]);

    let sub = commands
        .spawn((
            BannerSub,
            Text::new(""),
            TextFont {
                font: fonts.display.clone().into(),
                font_size: FontSize::Px(15.0),
                ..default()
            },
            TextColor(TEXT_IVORY.with_alpha(0.0)),
            TextShadow {
                offset: Vec2::new(0.0, 2.0),
                color: LETTER_EDGE.with_alpha(0.0),
            },
        ))
        .id();

    commands.entity(root).add_children(&[title, rule, sub]);
}

#[allow(clippy::type_complexity)]
fn update_transition_and_banner(
    session: Res<Session>,
    mut curtain: Single<(&mut Node, &mut Visibility), With<TransitionCurtain>>,
    mut banner: Single<&mut Visibility, (With<ChamberBanner>, Without<TransitionCurtain>)>,
    mut title: Single<(&mut Text, &mut TextColor, &mut TextShadow), With<BannerTitle>>,
    mut sub: Single<
        (&mut Text, &mut TextColor, &mut TextShadow),
        (With<BannerSub>, Without<BannerTitle>),
    >,
    mut rules: Query<&mut BackgroundColor, With<BannerRule>>,
    mut gem: Single<&mut UiTransform, With<BannerGem>>,
) {
    // Hades-style horizontal gold-trimmed dark sanctuary curtain sweep.
    match session.run.transition {
        // Courtyard doors close with an iris instead, drawn by `plates`.
        TransitionPhase::None
        | TransitionPhase::GateIn { .. }
        | TransitionPhase::GateOut { .. } => {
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
    title.1.0 = TEXT_IVORY.with_alpha(alpha);
    title.2.color = LETTER_EDGE.with_alpha(alpha * 0.85);
    sub.1.0 = TEXT_IVORY.with_alpha(alpha);
    sub.2.color = LETTER_EDGE.with_alpha(alpha);
    for mut rule in &mut rules {
        rule.0 = TEXT_BRASS.with_alpha(alpha * 0.8);
    }
    gem.scale = Vec2::splat(alpha);
}

/// A score multiplier as it is written: 115 is "×1.15".
fn format_multiplier(percent: u32) -> String {
    format!("×{}.{:02}", percent / 100, percent % 100)
}

pub(super) fn format_score(n: u64) -> String {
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

fn spawn_score_hud(mut commands: Commands, fonts: Res<UiFonts>, kit: Res<Kit>) {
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
                font_size: FontSize::Px(26.0),
                ..default()
            },
            TextColor(TEXT_IVORY),
        ))
        .id();

    let cleared = commands
        .spawn((
            ClearedBadge,
            Node {
                padding: Slab::Lit.pad(10.0, 1.0),
                ..default()
            },
            kit.slab(Slab::Lit),
            UiTransform::IDENTITY,
            Visibility::Hidden,
        ))
        .with_child((
            Text::new("CLEARED"),
            TextFont {
                font: fonts.display.clone().into(),
                font_size: FontSize::Px(13.0),
                ..default()
            },
            LetterSpacing::Px(2.0),
            TextColor(TEXT_DARK),
        ))
        .id();

    let backing = commands
        .spawn((
            Node {
                padding: Slab::Chip.pad(16.0, 0.0),
                min_width: px(72),
                justify_content: JustifyContent::Center,
                ..default()
            },
            kit.slab(Slab::Chip),
        ))
        .id();
    commands.entity(backing).add_child(score);
    commands.entity(root).add_children(&[backing, cleared]);
}

fn spawn_combo_hud(mut commands: Commands, fonts: Res<UiFonts>, kit: Res<Kit>) {
    let root = commands
        .spawn((
            ComboHud,
            GlobalZIndex(2),
            Node {
                position_type: PositionType::Absolute,
                top: px(18),
                left: percent(0),
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            },
            Visibility::Hidden,
        ))
        .id();
    let tag = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                padding: Slab::Chip.pad(12.0, 1.0).with_bottom(px(7)),
                row_gap: px(1),
                ..default()
            },
            kit.slab(Slab::Chip),
        ))
        .id();
    commands.entity(root).add_child(tag);

    let combo_label = commands
        .spawn((
            ComboText,
            Text::new("×2"),
            TextFont {
                font: fonts.display.clone().into(),
                font_size: FontSize::Px(26.0),
                ..default()
            },
            TextColor(TEXT_ACCENT),
        ))
        .id();

    // A channel cut in stone, drained as the combo runs out.
    let bar_bg = commands
        .spawn((
            Node {
                width: px(120),
                height: px(10),
                padding: UiRect::all(px(3)),
                ..default()
            },
            kit.slab(Slab::Well),
        ))
        .id();

    let bar_fill = commands
        .spawn((
            ComboBarFill,
            Node {
                width: percent(100),
                height: percent(100),
                ..default()
            },
            BackgroundColor(TEXT_ACCENT),
        ))
        .id();

    commands.entity(bar_bg).add_child(bar_fill);
    commands.entity(tag).add_children(&[combo_label, bar_bg]);
}

#[allow(clippy::type_complexity)]
fn update_score_hud(
    time: Res<Time>,
    paused: Res<Paused>,
    session: Res<Session>,
    mut hud: Single<&mut Visibility, With<ScoreHud>>,
    mut score_text: Single<(&mut Text, &mut TextColor), With<ScoreNumber>>,
    mut cleared_badge: Single<
        (&mut Visibility, &mut UiTransform),
        (With<ClearedBadge>, Without<ScoreHud>),
    >,
) {
    let hide = paused.0 || session.run.phase != RunPhase::Playing || session.in_hub();
    hud.set_if_neq(if hide {
        Visibility::Hidden
    } else {
        Visibility::Visible
    });
    if hide {
        return;
    }

    let game = &session.game;
    let formatted = format_score(game.score);
    if score_text.0.0 != formatted {
        score_text.0.0 = formatted;
    }
    // Turns brass for a moment on a gain.
    let pop = (1.0 - game.last_score_age / 0.28).clamp(0.0, 1.0);
    let wanted_color = TEXT_IVORY.mix(&TEXT_BRASS, pop);
    if score_text.1.0 != wanted_color {
        score_text.1.0 = wanted_color;
    }

    if game.world.cleared {
        cleared_badge.0.set_if_neq(Visibility::Inherited);
        let scale = Vec2::splat(1.0 + 0.04 * (time.elapsed_secs() * 4.2).sin());
        if cleared_badge.1.scale != scale {
            cleared_badge.1.scale = scale;
        }
    } else {
        cleared_badge.0.set_if_neq(Visibility::Hidden);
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
    let hide = paused.0 || session.run.phase != RunPhase::Playing || session.in_hub();
    let game = &session.game;
    let timer_alive = game.tunables.combo_decay_secs.is_none() || game.combo_timer > 0.0;
    if hide || game.combo < 2 || !timer_alive {
        combo_hud.set_if_neq(Visibility::Hidden);
        return;
    }
    combo_hud.set_if_neq(Visibility::Visible);
    let label = format!("×{}", game.combo);
    if combo_text.0.0 != label {
        combo_text.0.0 = label;
    }
    let heat = ((game.combo.saturating_sub(2)) as f32 / 10.0).clamp(0.0, 1.0);
    let accent = TEXT_ACCENT.mix(&Color::srgb(1.0, 0.70, 0.26), heat);
    if combo_text.1.0 != accent {
        combo_text.1.0 = accent;
    }
    let frac = match game.tunables.combo_decay_secs {
        Some(window) if window > 0.0 => (game.combo_timer / window).clamp(0.0, 1.0) * 100.0,
        _ => 100.0,
    };
    let width = percent(frac);
    if bar_fill.0.width != width {
        bar_fill.0.width = width;
    }
    if bar_fill.1.0 != accent {
        bar_fill.1.0 = accent;
    }
}

fn spawn_health_hud(mut commands: Commands, art: Art) {
    let root = commands
        .spawn((
            HealthHud,
            GlobalZIndex(2),
            Node {
                position_type: PositionType::Absolute,
                top: px(18),
                left: px(22),
                padding: Slab::Chip.pad(14.0, 7.0),
                align_items: AlignItems::Center,
                column_gap: px(9),
                ..default()
            },
            art.slab(Slab::Chip),
        ))
        .id();

    for i in 0..3 {
        let pip = commands
            .spawn((
                HealthPip(i),
                UiTransform::IDENTITY,
                Node {
                    width: px(PIP_SIZE),
                    height: px(PIP_SIZE),
                    ..default()
                },
                ImageNode::new(art.kit.icon("petal")).with_color(PETAL),
            ))
            .id();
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
            &mut ImageNode,
            &mut UiTransform,
            &mut Visibility,
        ),
        Without<HealthHud>,
    >,
    mut last_petals: Local<Option<u8>>,
    mut heal_flash: Local<f32>,
) {
    let dt = time.delta_secs().min(0.05);
    let hide = paused.0 || session.run.phase != RunPhase::Playing || session.in_hub();
    hud.set_if_neq(if hide {
        Visibility::Hidden
    } else {
        Visibility::Visible
    });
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
    for (pip, mut image, mut xform, mut vis) in &mut pips {
        if pip.0 >= player.max_petals as usize {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        }
        vis.set_if_neq(Visibility::Inherited);
        let held = (pip.0 as u8) < player.petals;
        // A petal just grown back is gold and swells; the last one left is red and beats.
        let newest = held && heal_t > 0.01 && (pip.0 as u8) == player.petals - 1;
        let (color, scale) = if !held {
            (GEM_SOCKET, 1.0)
        } else if newest {
            (GEM_GOLD, 1.0 + heal_t * heal_t * 0.65)
        } else if low {
            (GEM_ROSE, 1.0 + pulse * 0.16)
        } else {
            (PETAL, 1.0 + heal_t * 0.18)
        };
        if image.color != color {
            image.color = color;
        }
        let s = Vec2::splat(scale);
        if xform.scale != s {
            xform.scale = s;
        }
    }
}

fn spawn_clip_hud(mut commands: Commands, fonts: Res<UiFonts>, mut art: Art) {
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
                row_gap: px(5),
                ..default()
            },
        ))
        .id();

    let name = commands
        .spawn((
            ClipName,
            Text::new("KINETIC"),
            TextFont {
                font: fonts.display.clone().into(),
                font_size: FontSize::Px(15.0),
                ..default()
            },
            LetterSpacing::Px(2.0),
            TextColor(TEXT_IVORY),
            TextShadow {
                offset: Vec2::new(0.0, 2.0),
                color: LETTER_EDGE,
            },
        ))
        .id();

    let row = commands
        .spawn((Node {
            height: px(58),
            align_items: AlignItems::Center,
            column_gap: px(5),
            ..default()
        },))
        .id();

    for i in 0..sim::tuning::shell::MAX_CLIP {
        // A fixed seat for each, so that the row holds still as the seals change size.
        let seat = commands
            .spawn((
                ClipSlot(i),
                Node {
                    width: px(CLIP_NEXT),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
            ))
            .id();
        let material =
            art.kit
                .own_seal(&mut art.materials, GEM_TEAL, CLIP_READY, Seal::Ready, false);
        let gem = commands
            .spawn((
                ClipCore(i),
                kit::seal_node(CLIP_READY, false),
                UiTransform::IDENTITY,
                material,
            ))
            .with_child((
                ClipIcon(i),
                kit::seal_icon(false),
                ImageNode::new(art.kit.icon("kinetic_standard")),
            ))
            .id();
        commands.entity(seat).add_child(gem);
        commands.entity(row).add_child(seat);
    }

    commands.entity(root).add_children(&[name, row]);
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_clip_hud(
    time: Res<Time>,
    paused: Res<Paused>,
    panel: Res<Panel>,
    session: Res<Session>,
    content: Res<GameContent>,
    mut art: Art,
    mut hud: Single<&mut Visibility, With<ClipHud>>,
    mut label: Single<(&mut Text, &mut TextColor), With<ClipName>>,
    mut seats: Query<(&ClipSlot, &mut Node), (Without<ClipHud>, Without<ClipCore>)>,
    mut gems: Query<
        (
            &ClipCore,
            &mut Node,
            &mut UiTransform,
            &MaterialNode<SlabMaterial>,
        ),
        (Without<ClipHud>, Without<ClipSlot>, Without<ClipIcon>),
    >,
    mut icons: Query<(&ClipIcon, &mut Node, &mut ImageNode), (Without<ClipHud>, Without<ClipSlot>)>,
    // Whether each slot was charged, and how much of the swell since it became so is left.
    mut pops: Local<[(bool, f32); sim::tuning::shell::MAX_CLIP]>,
) {
    let hide = paused.0 || *panel != Panel::None || session.run.phase != RunPhase::Playing;
    hud.set_if_neq(if hide {
        Visibility::Hidden
    } else {
        Visibility::Visible
    });
    if hide {
        return;
    }
    let game = &session.game;
    let next = game.up_next();
    let (raw_name, title_color) = if let Some(idx) = next.filter(|_| game.reload.is_none()) {
        let kit = &game.kits[idx];
        let shell_name = content
            .0
            .shell_def(&kit.id)
            .map_or("SHELL", |d| d.name.as_str());
        let col = if game.shells[idx].supercharged {
            GEM_GOLD
        } else {
            TEXT_IVORY
        };
        (shell_name, col)
    } else {
        let word = match (game.tunables.gunplay, game.reload) {
            (true, Some(_)) => "RELOADING",
            (true, None) => "RELOAD",
            _ => "RECALL",
        };
        (word, Color::srgb_u8(0xFF, 0xD9, 0xC4))
    };
    if !label.0.0.eq_ignore_ascii_case(raw_name) {
        label.0.0 = raw_name.to_uppercase();
    }
    if label.1.0 != title_color {
        label.1.0 = title_color;
    }

    let count = game.shells.len();
    for (seat, mut node) in &mut seats {
        // Unused seats leave the layout altogether, so the row stays centred.
        let wanted = if seat.0 < count {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != wanted {
            node.display = wanted;
        }
    }
    let look = |slot: usize| {
        let ready = matches!(
            game.shells[slot].state,
            sim::shell::ShellState::Idle | sim::shell::ShellState::Caught
        );
        let color = game.kits[slot]
            .color
            .map_or(GEM_TEAL, |[r, g, b]| Color::srgb_u8(r, g, b));
        // Out in the world it is dim, but still says which shell it is.
        let (size, state) = if next == Some(slot) {
            (CLIP_NEXT, Seal::Next)
        } else if ready {
            (CLIP_READY, Seal::Ready)
        } else {
            (CLIP_OUT, Seal::Out)
        };
        (size, state, color, ready && game.shells[slot].supercharged)
    };
    for (slot, mut node, mut image) in &mut icons {
        if slot.0 >= count {
            continue;
        }
        let (_, state, color, charged) = look(slot.0);
        let shape = kit::seal_icon(charged);
        if node.width != shape.width {
            *node = shape;
        }
        let drawing = art.kit.icon(&game.kits[slot.0].id);
        if image.image != drawing {
            image.image = drawing;
        }
        let ink = kit::icon_ink(color, state);
        if image.color != ink {
            image.color = ink;
        }
    }
    for (slot, mut node, mut xform, material) in &mut gems {
        if slot.0 >= count {
            continue;
        }
        let (size, state, color, charged) = look(slot.0);
        let shape = kit::seal_node(size, charged);
        if node.width != shape.width {
            node.width = shape.width;
            node.height = shape.height;
        }
        let (was, left) = &mut pops[slot.0];
        *left = if charged && !*was {
            1.0
        } else {
            (*left - time.delta_secs() / CHARGE_POP_SECS).max(0.0)
        };
        *was = charged;
        let scale = Vec2::splat(1.0 + 0.5 * *left * *left);
        if xform.scale != scale {
            xform.scale = scale;
        }
        art.kit
            .reseal(&mut art.materials, material, color, size, state, charged);
    }
}

const TRINKET_GEM_SIZE: f32 = 20.0;

fn spawn_trinket_hud(mut commands: Commands, fonts: Res<UiFonts>, mut art: Art) {
    let root = commands
        .spawn((
            TrinketHud,
            GlobalZIndex(2),
            Node {
                position_type: PositionType::Absolute,
                bottom: px(16),
                left: px(22),
                height: px(46),
                padding: Slab::Chip.pad(12.0, 3.0),
                align_items: AlignItems::Center,
                column_gap: px(9),
                ..default()
            },
            art.slab(Slab::Chip),
        ))
        .id();

    let material = art
        .kit
        .own_gem(&mut art.materials, GEM_SOCKET, TRINKET_GEM_SIZE, false);
    let gem = commands
        .spawn((TrinketGem, kit::gem_node(TRINKET_GEM_SIZE), material))
        .id();
    let name = commands
        .spawn((
            TrinketName,
            Text::new(""),
            TextFont {
                font: fonts.display.clone().into(),
                font_size: FontSize::Px(13.0),
                ..default()
            },
            LetterSpacing::Px(1.6),
            TextColor(TEXT_IVORY),
            TextShadow {
                offset: Vec2::new(0.0, 2.0),
                color: LETTER_EDGE,
            },
            Node {
                display: Display::None,
                ..default()
            },
        ))
        .id();

    commands.entity(root).add_children(&[gem, name]);
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_trinket_hud(
    paused: Res<Paused>,
    panel: Res<Panel>,
    session: Res<Session>,
    content: Res<GameContent>,
    mut cache: ResMut<TrinketCache>,
    mut art: Art,
    mut hud: Single<&mut Visibility, With<TrinketHud>>,
    gem: Single<&MaterialNode<SlabMaterial>, With<TrinketGem>>,
    mut label: Single<(&mut Text, &mut Node), With<TrinketName>>,
) {
    let hide = paused.0 || *panel != Panel::None || session.run.phase != RunPhase::Playing;
    hud.set_if_neq(if hide {
        Visibility::Hidden
    } else {
        Visibility::Visible
    });
    if hide {
        return;
    }

    let held = session.game.mods.first().map(|k| k.id.as_ref());
    if cache.0.as_deref() == held {
        return;
    }
    cache.0 = held.map(str::to_owned);

    match held {
        Some(id) => {
            let def = content.0.mod_def(id);
            let name = def.map_or(id, |d| d.name.as_str()).to_uppercase();
            let color = def
                .and_then(|d| d.color.as_deref())
                .and_then(sim::content::parse_hex)
                .map_or(GEM_GOLD, |[r, g, b]| Color::srgb_u8(r, g, b));
            label.0.0 = name;
            label.1.display = Display::Flex;
            art.kit
                .repaint(&mut art.materials, &gem, color, TRINKET_GEM_SIZE, true);
        }
        None => {
            label.0.0.clear();
            label.1.display = Display::None;
            art.kit.repaint(
                &mut art.materials,
                &gem,
                GEM_SOCKET,
                TRINKET_GEM_SIZE,
                false,
            );
        }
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
        BackgroundColor(Color::srgba_u8(0x16, 0x0E, 0x0C, 0x00)),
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

fn dusk_gradient_texture(stops: &[(f32, f32)], rgb: [u8; 3]) -> Image {
    const H: usize = 64;
    let mut data = Vec::with_capacity(H * 4);
    for y in 0..H {
        let t = y as f32 / (H - 1) as f32;
        let alpha = if t <= stops[0].0 {
            stops[0].1
        } else {
            stops
                .windows(2)
                .find(|w| t <= w[1].0)
                .map_or(stops[stops.len() - 1].1, |w| {
                    let f = ((t - w[0].0) / (w[1].0 - w[0].0).max(1e-5)).clamp(0.0, 1.0);
                    w[0].1 + (w[1].1 - w[0].1) * f
                })
        };
        data.extend([
            rgb[0],
            rgb[1],
            rgb[2],
            alpha.round().clamp(0.0, 255.0) as u8,
        ]);
    }
    Image::new(
        bevy::render::render_resource::Extent3d {
            width: 1,
            height: H as u32,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        data,
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::default(),
    )
}

fn title_dusk_texture() -> Image {
    dusk_gradient_texture(
        &[
            (0.0, 0xF4 as f32),
            (0.30, 0xB0 as f32),
            (0.48, 0x10 as f32),
            (0.66, 0x20 as f32),
            (1.0, 0xF0 as f32),
        ],
        [0x14, 0x0C, 0x0B],
    )
}

fn death_dusk_texture() -> Image {
    dusk_gradient_texture(
        &[
            (0.18, 0x00 as f32),
            (0.40, 0xC8 as f32),
            (0.62, 0xC8 as f32),
            (0.82, 0x00 as f32),
        ],
        [0x14, 0x0C, 0x0B],
    )
}

fn spawn_title_overlay(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    mut art: Art,
    mut images: ResMut<Assets<Image>>,
) {
    // Night falls over the top and bottom of the screen, leaving the court lit between.
    // A 1×64 gradient texture avoids running a full-screen 5-stop UI gradient shader every frame.
    let dusk_tex = images.add(title_dusk_texture());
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
            Visibility::Hidden,
        ))
        .id();
    let backdrop = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: percent(100),
                height: percent(100),
                ..default()
            },
            ZIndex(-1),
            ImageNode {
                image: dusk_tex,
                image_mode: NodeImageMode::Stretch,
                ..default()
            },
        ))
        .id();
    commands.entity(root).add_child(backdrop);

    let header = commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: px(6),
            ..default()
        })
        .id();
    let gems = commands
        .spawn(Node {
            align_items: AlignItems::Center,
            column_gap: px(16),
            margin: UiRect::bottom(px(8)),
            ..default()
        })
        .id();
    let row = [
        art.gem(&mut commands, GEM_TEAL, 18.0),
        art.gem(&mut commands, GEM_GOLD, 28.0),
        art.gem(&mut commands, GEM_CORAL, 18.0),
    ];
    commands.entity(gems).add_children(&row);
    let title = label(
        &mut commands,
        "LIVE SHELLS",
        &fonts.display,
        86.0,
        6.0,
        TEXT_IVORY,
    );
    // Block letters: a deep edge under each, like the court's own stonework.
    commands.entity(title).insert(TextShadow {
        offset: Vec2::new(0.0, 7.0),
        color: LETTER_EDGE,
    });
    let sub = label(
        &mut commands,
        "& RECALL",
        &fonts.display,
        30.0,
        10.0,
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
        &fonts.display,
        21.0,
        5.0,
        TEXT_IVORY,
    );
    commands.entity(prompt).insert(TitlePrompt);
    let keys = commands
        .spawn(Node {
            align_items: AlignItems::Center,
            column_gap: px(20),
            ..default()
        })
        .id();
    for (i, (key, does)) in title_keybinds(InputDevice::Kbm).into_iter().enumerate() {
        let pair = commands
            .spawn(Node {
                align_items: AlignItems::Center,
                column_gap: px(7),
                ..default()
            })
            .id();
        let (cap, text) = kit::keycap(&mut commands, &art.kit, &fonts, key, 12.0);
        commands.entity(text).insert(TitleKey(i));
        let does = label(&mut commands, does, &fonts.ui, 13.0, 0.0, TEXT_MUTED);
        commands.entity(pair).add_children(&[cap, does]);
        commands.entity(keys).add_child(pair);
    }
    commands.entity(footer).add_children(&[prompt, keys]);
    commands.entity(root).add_children(&[header, footer]);
}

fn title_keybinds(device: InputDevice) -> [(&'static str, &'static str); 7] {
    match device {
        InputDevice::Gamepad => [
            ("L-STICK", "move"),
            ("R-STICK", "aim"),
            ("RT", "shoot"),
            ("HOLD LT", "recall"),
            ("A", "dash"),
            ("LB / RB", "switch shell"),
            ("Y", "your shells"),
        ],
        InputDevice::Kbm => [
            ("WASD", "move"),
            ("MOUSE", "aim"),
            ("LEFT CLICK", "shoot"),
            ("HOLD RIGHT", "recall"),
            ("SPACE", "dash"),
            ("Q / E", "switch shell"),
            ("TAB", "your shells"),
        ],
    }
}

fn title_prompt_text(device: InputDevice) -> &'static str {
    match device {
        InputDevice::Gamepad => "PRESS ANY BUTTON",
        InputDevice::Kbm => "PRESS ANY KEY",
    }
}

fn death_prompt_text(device: InputDevice) -> &'static str {
    match device {
        InputDevice::Gamepad => "A  Try again · B  Back to courtyard",
        InputDevice::Kbm => "ENTER  Try again · ESC  Back to courtyard",
    }
}

fn spawn_death_overlay(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    mut art: Art,
    mut images: ResMut<Assets<Image>>,
) {
    let dusk_tex = images.add(death_dusk_texture());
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
                row_gap: px(14),
                ..default()
            },
            // A band of dusk behind the words, leaving the court to be seen around them.
            ImageNode {
                image: dusk_tex,
                image_mode: NodeImageMode::Stretch,
                ..default()
            },
            Visibility::Hidden,
        ))
        .id();

    let title = commands
        .spawn((
            DeathTitle,
            Text::new("YOU FELL"),
            LetterSpacing::Px(8.0),
            TextFont {
                font: fonts.display.clone().into(),
                font_size: FontSize::Px(70.0),
                ..default()
            },
            TextColor(TEXT_IVORY),
            TextShadow {
                offset: Vec2::new(0.0, 6.0),
                color: LETTER_EDGE,
            },
        ))
        .id();
    let rule = commands
        .spawn(Node {
            align_items: AlignItems::Center,
            column_gap: px(14),
            ..default()
        })
        .id();
    let gem = art.gem(&mut commands, GEM_ROSE, 18.0);
    commands.entity(gem).insert(DeathGem);
    let line = |commands: &mut Commands| {
        commands
            .spawn((
                DeathRule,
                Node {
                    width: px(96),
                    height: px(2),
                    ..default()
                },
                BackgroundColor(Color::NONE),
            ))
            .id()
    };
    let (left, right) = (line(&mut commands), line(&mut commands));
    commands.entity(rule).add_children(&[left, gem, right]);
    let quip = commands
        .spawn((
            DeathQuip,
            Text::new(""),
            TextFont {
                font: fonts.ui.clone().into(),
                font_size: FontSize::Px(20.0),
                ..default()
            },
            TextColor(TEXT_IVORY.with_alpha(0.85)),
        ))
        .id();
    let stats = commands
        .spawn((
            DeathStats,
            Text::new(""),
            TextFont {
                font: fonts.display.clone().into(),
                font_size: FontSize::Px(19.0),
                ..default()
            },
            TextColor(TEXT_BRASS),
        ))
        .id();
    let prompt = kit::legend(
        &mut commands,
        &art.kit,
        &fonts,
        death_prompt_text(InputDevice::Kbm),
    );
    commands
        .entity(prompt)
        .insert((DeathPrompt, Visibility::Hidden));
    commands
        .entity(root)
        .add_children(&[title, rule, quip, stats, prompt]);
}

#[derive(SystemParam)]
struct EndOverlayText<'w, 's> {
    death_vis: Single<'w, 's, &'static mut Visibility, (With<DeathOverlay>, Without<TitleOverlay>)>,
    death_title: Single<
        'w,
        's,
        (&'static mut Text, &'static mut TextColor),
        (
            With<DeathTitle>,
            Without<TitlePrompt>,
            Without<TitleKey>,
            Without<DeathStats>,
            Without<DeathPrompt>,
        ),
    >,
    death_rules: Query<'w, 's, &'static mut BackgroundColor, With<DeathRule>>,
    death_gem: Single<'w, 's, &'static mut MaterialNode<SlabMaterial>, With<DeathGem>>,
    death_stats: Single<
        'w,
        's,
        &'static mut Text,
        (
            With<DeathStats>,
            Without<TitlePrompt>,
            Without<TitleKey>,
            Without<DeathTitle>,
            Without<DeathPrompt>,
        ),
    >,
    death_quip: Single<
        'w,
        's,
        &'static mut Text,
        (
            With<DeathQuip>,
            Without<TitlePrompt>,
            Without<TitleKey>,
            Without<DeathTitle>,
            Without<DeathStats>,
        ),
    >,
    death_prompt: Single<
        'w,
        's,
        (Entity, &'static mut Legend, &'static mut Visibility),
        (
            With<DeathPrompt>,
            Without<DeathOverlay>,
            Without<TitleOverlay>,
        ),
    >,
    commands: Commands<'w, 's>,
    art: Art<'w>,
    fonts: Res<'w, UiFonts>,
}

impl EndOverlayText<'_, '_> {
    /// The colour of the gem and its two rules.
    fn mark(&mut self, gem: Color, rule: Color) {
        let wanted = self.art.gem_material(gem, 18.0);
        if self.death_gem.0 != wanted.0 {
            **self.death_gem = wanted;
        }
        for mut line in &mut self.death_rules {
            line.0 = rule;
        }
    }

    fn say(&mut self, line: &str) {
        if self.death_quip.0 != line {
            self.death_quip.0 = line.into();
        }
    }

    /// The keys, once they are listened to.
    fn prompt(&mut self, device: InputDevice, ready: bool) {
        let (row, legend, visibility) = &mut *self.death_prompt;
        kit::set_legend(
            &mut self.commands,
            &self.art.kit,
            &self.fonts,
            *row,
            legend,
            death_prompt_text(device),
        );
        visibility.set_if_neq(if ready {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn handle_title_and_death_input(
    time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    pads: Query<&Gamepad>,
    device: Res<InputDevice>,
    content: Res<GameContent>,
    mut session: ResMut<Session>,
    mut title_vis: Single<&mut Visibility, With<TitleOverlay>>,
    mut title_prompt: Single<(&mut Text, &mut TextColor), With<TitlePrompt>>,
    mut title_keys: Query<
        (&TitleKey, &mut Text),
        (
            Without<TitlePrompt>,
            Without<DeathTitle>,
            Without<DeathStats>,
            Without<DeathPrompt>,
        ),
    >,
    mut end: EndOverlayText,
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
            **end.death_vis = Visibility::Hidden;
            let wanted = title_prompt_text(*device);
            if title_prompt.0.0 != wanted {
                title_prompt.0.0 = wanted.into();
            }
            let binds = title_keybinds(*device);
            for (tk, mut text) in &mut title_keys {
                if let Some(&(k, _)) = binds.get(tk.0)
                    && text.0 != k
                {
                    text.0 = k.into();
                }
            }
            title_prompt.1.0 = TEXT_IVORY.with_alpha(0.45 + pulse * 0.6);
            if any_pressed {
                if session.in_hub() {
                    session.run.phase = RunPhase::Playing;
                } else {
                    session.run.phase = RunPhase::Launching { timer: 0.0 };
                }
                **title_vis = Visibility::Hidden;
            }
        }
        RunPhase::Dying { timer } => {
            **title_vis = Visibility::Hidden;
            **end.death_vis = Visibility::Visible;
            if end.death_title.0.0 != "YOU FELL" {
                end.death_title.0.0 = "YOU FELL".into();
            }
            end.death_title.1.0 = TEXT_IVORY;
            end.mark(GEM_ROSE, Color::srgb_u8(0xC4, 0x4A, 0x66));
            // The score tells one fall in this chamber from the next.
            let moment = session.moment() ^ session.game.score;
            end.say(crate::quips::fell(
                session.run.depth,
                session.run.is_warden,
                moment,
            ));
            let stats = format!(
                "SCORE {}   ·   BEST {}",
                format_score(session.game.score),
                format_score(session.run.best_score.max(session.game.score)),
            );
            if end.death_stats.0 != stats {
                end.death_stats.0 = stats;
            }
            end.prompt(*device, timer >= DEATH_LOCKOUT_SECS);
            if timer >= DEATH_LOCKOUT_SECS {
                let to_hub = keys.just_pressed(KeyCode::Escape)
                    || pads.iter().any(|p| {
                        p.just_pressed(GamepadButton::East) || p.just_pressed(GamepadButton::Select)
                    });
                if to_hub {
                    session.enter_hub(&content.0);
                    **end.death_vis = Visibility::Hidden;
                } else if any_pressed {
                    session.reset_run(&content.0);
                    **end.death_vis = Visibility::Hidden;
                }
            }
        }
        RunPhase::Victory { timer } => {
            **title_vis = Visibility::Hidden;
            **end.death_vis = Visibility::Visible;
            if end.death_title.0.0 != "VICTORY" {
                end.death_title.0.0 = "VICTORY".into();
            }
            end.death_title.1.0 = TEXT_BRASS;
            end.mark(GEM_GOLD, TEXT_BRASS);
            end.say(crate::quips::won(session.moment() ^ session.game.score));
            let secs = session.run.run_time.round() as u32;
            let seals = session.run.rules.seals;
            let seal_part = if seals.is_empty() {
                String::new()
            } else {
                format!(
                    "   ·   {}   ·   {} {}",
                    seals.label(),
                    sim::modes::BURDEN_LABEL,
                    seals.burden()
                )
            };
            let stats = format!(
                "{}   ·   SCORE {}   ·   TIME {:02}:{:02}   ·   TIMES HIT {}{}",
                session.run.rules.mode.short_label(),
                format_score(session.game.score),
                secs / 60,
                secs % 60,
                session.run.damage_taken,
                seal_part,
            );
            if end.death_stats.0 != stats {
                end.death_stats.0 = stats;
            }
            end.prompt(*device, timer >= DEATH_LOCKOUT_SECS);
            if timer >= DEATH_LOCKOUT_SECS {
                let to_hub = keys.just_pressed(KeyCode::Escape)
                    || pads.iter().any(|p| {
                        p.just_pressed(GamepadButton::East) || p.just_pressed(GamepadButton::Select)
                    });
                if to_hub {
                    session.enter_hub(&content.0);
                    **end.death_vis = Visibility::Hidden;
                } else if any_pressed {
                    session.reset_run(&content.0);
                    **end.death_vis = Visibility::Hidden;
                }
            }
        }
        _ => {
            **title_vis = Visibility::Hidden;
            **end.death_vis = Visibility::Hidden;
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

fn row_value(
    row: MenuRow,
    mix: &AudioMix,
    pixel_mode: &PixelMode,
    shake: &Shake,
    play: &crate::player::PlaySettings,
    profiles: &ProfileStore,
    live_run: bool,
) -> String {
    match row {
        MenuRow::ActiveProfile | MenuRow::NewProfile | MenuRow::DeleteProfile if live_run => {
            "In Courtyard".into()
        }
        MenuRow::Master => format!("{}%", (mix.master * 100.0).round() as u32),
        MenuRow::Ambient => format!("{}%", (mix.ambient * 100.0).round() as u32),
        MenuRow::Sfx => format!("{}%", (mix.sfx * 100.0).round() as u32),
        MenuRow::PixelMode => on_off(pixel_mode.enabled),
        MenuRow::Retro => on_off(pixel_mode.retro),
        MenuRow::AimGuide => {
            if play.bank_preview {
                "Bank Preview".into()
            } else {
                "Short Dashes".into()
            }
        }
        MenuRow::ShellStyle => play.style.label().into(),
        MenuRow::Reload => match (play.style, play.fresh_shells) {
            (ShellStyle::Gunplay, true) => "New Shells",
            (ShellStyle::Gunplay, false) => "Shells Return",
            _ => "—",
        }
        .into(),
        MenuRow::ShellSpeed => format!("{:.0}%", play.speed() * 100.0),
        MenuRow::Video
        | MenuRow::Profile
        | MenuRow::Achievements
        | MenuRow::Stats
        | MenuRow::Leaderboard => "›".into(),
        MenuRow::Screenshake => SHAKE_LEVELS[shake_index(shake.scale)].1.into(),
        MenuRow::ActiveProfile => format!(
            "{} ({}/{})",
            profiles.active().nickname,
            profiles
                .profiles
                .iter()
                .position(|p| p.id == profiles.index.active)
                .map_or(1, |i| i + 1),
            profiles.profiles.len()
        ),
        MenuRow::Apparel(slot) => profiles.active().outfit.0[slot as usize].name().into(),
        MenuRow::CloakColor => profiles.cloak_color_name().into(),
        MenuRow::ShaderFinish => profiles.active().finish.label().into(),
        MenuRow::DeleteProfile => {
            if profiles.profiles.len() > 1 {
                "›".into()
            } else {
                "-".into()
            }
        }
        // Frame cap and nickname render in their own editable boxes.
        MenuRow::Resume
        | MenuRow::Hub
        | MenuRow::FrameCap
        | MenuRow::Nickname
        | MenuRow::RandomName
        | MenuRow::NewProfile
        | MenuRow::Restart
        | MenuRow::Quit
        | MenuRow::StatsTab(_)
        | MenuRow::Back => String::new(),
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

fn switch_reload(play: &mut crate::player::PlaySettings) {
    if play.style == ShellStyle::Gunplay {
        play.fresh_shells = !play.fresh_shells;
    }
}

/// The other styles have one speed.
fn step_shell_speed(play: &mut crate::player::PlaySettings, dir: i8) {
    if play.style == ShellStyle::UpClose {
        play.step_speed(dir);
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
    play: &mut crate::player::PlaySettings,
) {
    match row {
        MenuRow::Master => step_volume(&mut mix.master, dir),
        MenuRow::Ambient => step_volume(&mut mix.ambient, dir),
        MenuRow::Sfx => step_volume(&mut mix.sfx, dir),
        MenuRow::PixelMode => pixel_mode.toggle_pixel(),
        MenuRow::Retro => pixel_mode.toggle_retro(),
        MenuRow::AimGuide => play.bank_preview = !play.bank_preview,
        MenuRow::ShellStyle => play.style = play.style.step(dir),
        MenuRow::ShellSpeed => step_shell_speed(play, dir),
        MenuRow::Reload => switch_reload(play),
        MenuRow::Screenshake => cycle_shake(shake, dir),
        MenuRow::Resume
        | MenuRow::Video
        | MenuRow::Profile
        | MenuRow::Achievements
        | MenuRow::Stats
        | MenuRow::StatsTab(_)
        | MenuRow::Leaderboard
        | MenuRow::Hub
        | MenuRow::FrameCap
        | MenuRow::ActiveProfile
        | MenuRow::Nickname
        | MenuRow::RandomName
        | MenuRow::Apparel(_)
        | MenuRow::CloakColor
        | MenuRow::ShaderFinish
        | MenuRow::NewProfile
        | MenuRow::DeleteProfile
        | MenuRow::Restart
        | MenuRow::Quit
        | MenuRow::Back => {}
    }
}

/// The text box for the frame cap: digits only, and typing replaces what was there.
fn spawn_cap_box(commands: &mut Commands, cap: FrameCap, fonts: &UiFonts, kit: &Kit) -> Entity {
    let font = TextFont {
        font: fonts.ui.clone().into(),
        font_size: FontSize::Px(16.0),
        ..default()
    };
    let frame = commands
        .spawn((
            CapFrame,
            Node {
                padding: UiRect::axes(px(10), px(0)),
                align_items: AlignItems::Center,
                ..default()
            },
            kit.slab(Slab::Well),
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
                left: px(10),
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

fn spawn_nick_box(commands: &mut Commands, nickname: &str, fonts: &UiFonts, kit: &Kit) -> Entity {
    let font = TextFont {
        font: fonts.ui.clone().into(),
        font_size: FontSize::Px(16.0),
        ..default()
    };
    let frame = commands
        .spawn((
            NickFrame,
            Node {
                padding: UiRect::axes(px(10), px(0)),
                align_items: AlignItems::Center,
                ..default()
            },
            kit.slab(Slab::Well),
        ))
        .id();
    let text = commands
        .spawn((
            NickBox,
            TextInput,
            EditableText {
                max_characters: Some(NICK_CHARS),
                visible_width: Some(14.0),
                ..EditableText::new(nickname)
            },
            EditableTextFilter::new(|c| {
                c.is_ascii_alphanumeric() || c == ' ' || c == '-' || c == '_'
            }),
            SelectAllOnFocus,
            TabIndex(0),
            font,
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
    commands.entity(frame).add_child(text);
    frame
}

#[allow(clippy::too_many_arguments)]
fn spawn_overlay(
    commands: &mut Commands,
    menu: &MenuState,
    mix: &AudioMix,
    pixel_mode: &PixelMode,
    shake: &Shake,
    play: &crate::player::PlaySettings,
    cap: FrameCap,
    profiles: &ProfileStore,
    session: &Session,
    fonts: &UiFonts,
    art: &mut Art,
) {
    let preview = menu.preview(session);
    let root = commands
        .spawn((
            Overlay,
            GlobalZIndex(20),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                justify_content: if preview {
                    JustifyContent::FlexEnd
                } else {
                    JustifyContent::Center
                },
                padding: if preview {
                    UiRect::right(percent(3))
                } else {
                    default()
                },
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(if preview { Color::NONE } else { SCRIM_BG }),
        ))
        .id();

    if menu.page == MenuPage::Stats {
        stats::spawn(
            commands,
            root,
            menu,
            profiles.active(),
            session,
            fonts,
            &art.kit,
        );
        return;
    }

    let panel = commands
        .spawn((
            Node {
                width: px(400),
                max_width: if preview { percent(55) } else { percent(100) },
                flex_direction: FlexDirection::Column,
                padding: Slab::Panel.pad(24.0, 18.0).with_top(px(32)),
                row_gap: px(3),
                ..default()
            },
            art.slab(Slab::Panel),
        ))
        .id();
    commands.entity(root).add_child(panel);

    for (idx, row) in menu.page.rows().iter().copied().enumerate() {
        let focused = idx == menu.focus;
        let slab = menu.row_slab(idx);
        let btn = commands
            .spawn((
                RowButton(idx),
                Node {
                    width: percent(100),
                    padding: slab.pad(18.0, 3.0),
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                },
                art.slab(slab),
            ))
            .observe(
                move |_: On<PointerOver>, device: Res<InputDevice>, mut menu: ResMut<MenuState>| {
                    // A hidden pointer resting under the menu is not a choice.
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
        commands.entity(panel).add_child(btn);

        let label_text = if row == MenuRow::Back && menu.standalone {
            "Close"
        } else {
            row.title()
        };
        let label = commands
            .spawn((
                RowLabel(idx),
                Text::new(label_text),
                TextFont {
                    font: fonts.display.clone().into(),
                    font_size: FontSize::Px(17.0),
                    ..default()
                },
                TextColor(if focused { TEXT_DARK } else { TEXT_IVORY }),
            ))
            .id();
        commands.entity(btn).add_child(label);

        // A gem at each end of the row in hand.
        for right in [false, true] {
            let holder = commands
                .spawn((
                    RowMarker(idx),
                    Node {
                        position_type: PositionType::Absolute,
                        top: px(0),
                        bottom: px(0),
                        left: if right { auto() } else { px(-6) },
                        right: if right { px(-6) } else { auto() },
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    if focused {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    },
                ))
                .id();
            let gem = art.gem(commands, GEM_TEAL, 11.0);
            commands.entity(holder).add_child(gem);
            commands.entity(btn).add_child(holder);
        }

        let value = match row {
            MenuRow::FrameCap => spawn_cap_box(commands, cap, fonts, &art.kit),
            MenuRow::Nickname => {
                spawn_nick_box(commands, &profiles.active().nickname, fonts, &art.kit)
            }
            _ => commands
                .spawn((
                    RowValue(idx),
                    Text::new(row_value(
                        row,
                        mix,
                        pixel_mode,
                        shake,
                        play,
                        profiles,
                        session.live_run(),
                    )),
                    TextFont {
                        font: fonts.ui.clone().into(),
                        font_size: FontSize::Px(15.5),
                        ..default()
                    },
                    TextColor(if focused { TEXT_DARK } else { TEXT_BRASS }),
                ))
                .id(),
        };
        commands.entity(btn).add_child(value);
    }

    if menu.page == MenuPage::Profile {
        let footer = kit::text(commands, &fonts.ui, "", 12.5, TEXT_MUTED);
        commands.entity(footer).insert((
            FooterText,
            TextLayout::justify(Justify::Center),
            Node {
                margin: UiRect::top(px(8)),
                ..default()
            },
        ));
        commands.entity(panel).add_child(footer);
    }
    // Last, so that it is drawn over the rows it sits above.
    kit::heading(
        commands,
        &art.kit,
        fonts,
        panel,
        if preview {
            "PROFILE MIRROR"
        } else {
            menu.page.heading()
        },
        26.0,
    );
}

#[derive(SystemParam)]
struct ToggleSettings<'w> {
    mix: Res<'w, AudioMix>,
    pixel_mode: Res<'w, PixelMode>,
    shake: Res<'w, Shake>,
    play: Res<'w, crate::player::PlaySettings>,
    cap: Res<'w, FrameCap>,
    profiles: Res<'w, ProfileStore>,
    panel: Res<'w, Panel>,
    stats_tab: Option<Res<'w, StagedStatsTab>>,
}

#[allow(clippy::too_many_arguments)]
fn toggle(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    settings: ToggleSettings,
    session: Res<Session>,
    fonts: Res<UiFonts>,
    staged: Option<Res<StagedMenu>>,
    loadout: Res<LoadoutOpen>,
    mut menu: ResMut<MenuState>,
    mut paused: ResMut<Paused>,
    mut time: ResMut<Time<Virtual>>,
    mut intent: ResMut<Intent>,
    mut commands: Commands,
    overlay: Query<Entity, With<Overlay>>,
    mut panel_was_up: Local<bool>,
    mut art: Art,
) {
    // The press that closes a panel is the panel's, whichever of the two runs first.
    let panel_up = *settings.panel != Panel::None;
    let was_up = std::mem::replace(&mut *panel_was_up, panel_up);
    if loadout.0 || panel_up || was_up {
        return;
    }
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
        // When opened from the Pause menu, Escape and B step back to Main.
        // When opened directly (e.g. Profile Mirror or any standalone StagedMenu), Escape, B,
        // and Start all close straight back into the game.
        if !menu.standalone && !start && menu.page != MenuPage::Main {
            let target = menu.page.parent_row();
            menu.turn_to(MenuPage::Main, target);
        } else if escape || start || cancel {
            resume_game(&mut paused, &mut time, &mut commands, &overlay);
        }
        return;
    }
    if session.run.phase != RunPhase::Playing {
        return;
    }
    paused.0 = true;
    menu.standalone = staged.is_some();
    menu.page = staged.as_ref().map_or_else(MenuPage::default, |s| s.0);
    menu.stats = stats::View::default();
    if let Some(tab) = settings.stats_tab.as_deref() {
        menu.stats.select(match tab {
            StagedStatsTab::Bests => stats::Tab::Bests,
            StagedStatsTab::Current => stats::Tab::Run,
        });
        commands.remove_resource::<StagedStatsTab>();
    }
    if staged.is_some() {
        commands.remove_resource::<StagedMenu>();
    }
    menu.mirror_turn = 0.;
    let rows = menu.page.rows();
    menu.focus = if menu.preview(&session) {
        rows.iter()
            .position(|row| matches!(row, MenuRow::Apparel(_)))
            .unwrap_or(0)
    } else if menu.page == MenuPage::Stats {
        rows.iter()
            .position(|row| matches!(row, MenuRow::StatsTab(tab) if *tab == menu.stats.tab))
            .unwrap_or(0)
    } else {
        0
    };
    menu.clicked = None;
    menu.redraw = false;
    menu.just_opened = true;
    menu.opened_with_e = keys.pressed(KeyCode::KeyE);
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
        &settings.mix,
        &settings.pixel_mode,
        &settings.shake,
        &settings.play,
        *settings.cap,
        &settings.profiles,
        &session,
        &fonts,
        &mut art,
    );
}

/// Builds the panel again after the menu has turned to another page.
#[allow(clippy::too_many_arguments)]
fn redraw_menu(
    paused: Res<Paused>,
    mix: Res<AudioMix>,
    pixel_mode: Res<PixelMode>,
    shake: Res<Shake>,
    play: Res<crate::player::PlaySettings>,
    cap: Res<FrameCap>,
    profiles: Res<ProfileStore>,
    session: Res<Session>,
    fonts: Res<UiFonts>,
    mut menu: ResMut<MenuState>,
    mut commands: Commands,
    overlay: Query<Entity, With<Overlay>>,
    mut art: Art,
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
        &play,
        *cap,
        &profiles,
        &session,
        &fonts,
        &mut art,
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
struct MenuSettings<'w, 's> {
    mix: ResMut<'w, AudioMix>,
    pixel_mode: ResMut<'w, PixelMode>,
    shake: ResMut<'w, Shake>,
    play: ResMut<'w, crate::player::PlaySettings>,
    cap: ResMut<'w, FrameCap>,
    profiles: ResMut<'w, ProfileStore>,
    focus: ResMut<'w, InputFocus>,
    cap_box: Query<'w, 's, Entity, With<CapBox>>,
    nick_box: Query<'w, 's, Entity, With<NickBox>>,
}

#[allow(clippy::too_many_arguments)]
fn navigate(
    real: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    content: Res<GameContent>,
    loadout: Res<LoadoutOpen>,
    mut menu: ResMut<MenuState>,
    mut paused: ResMut<Paused>,
    mut time: ResMut<Time<Virtual>>,
    mut panel: ResMut<Panel>,
    mut settings: MenuSettings,
    mut session: ResMut<Session>,
    mut sandbox: ResMut<Sandbox>,
    mut exit: MessageWriter<AppExit>,
    mut commands: Commands,
    overlay: Query<Entity, With<Overlay>>,
) {
    if !paused.0 || loadout.0 || *panel != Panel::None {
        return;
    }
    if std::mem::take(&mut menu.just_opened) {
        return;
    }
    let dt = real.delta_secs().min(0.05);

    // The frame cap box has the keyboard while it is being typed in.
    let typing = menu.draft.is_some();
    if !typing && menu.preview(&session) {
        let left = keys.pressed(KeyCode::KeyQ)
            || pads
                .iter()
                .any(|pad| pad.pressed(GamepadButton::LeftTrigger));
        menu.opened_with_e &= keys.pressed(KeyCode::KeyE);
        let right = (keys.pressed(KeyCode::KeyE) && !menu.opened_with_e)
            || pads
                .iter()
                .any(|pad| pad.pressed(GamepadButton::RightTrigger));
        menu.mirror_turn += (f32::from(right) - f32::from(left)) * dt * 2.8;
    }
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
        settings.focus.clear();
        return;
    }
    // Toggle may have turned the page this frame; its rows are not up yet.
    if state.redraw {
        return;
    }
    let rows = state.page.rows();
    let mut focus_step = move_y;
    if state.page == MenuPage::Stats {
        focus_step = move_x;
        let page_step = move_y.signum() + std::mem::take(&mut state.stats.clicked_page);
        if state
            .stats
            .step(page_step, settings.profiles.active(), &session)
        {
            state.redraw = true;
        }
    }
    if focus_step != 0 {
        let len = rows.len() as i32;
        state.focus = (state.focus as i32 + i32::from(focus_step)).rem_euclid(len) as usize;
    }

    let row = rows[state.focus];
    if move_x != 0 && state.page != MenuPage::Stats {
        let dir = move_x.signum();
        match row {
            MenuRow::FrameCap => *settings.cap = step_cap(*settings.cap, dir),
            MenuRow::ActiveProfile if !session.live_run() => {
                settings.profiles.switch_by_delta(dir as isize);
            }
            MenuRow::Apparel(slot) => settings.profiles.cycle_apparel(slot, dir as isize),
            MenuRow::CloakColor => settings.profiles.cycle_cloak_color(dir as isize),
            MenuRow::ShaderFinish => settings.profiles.cycle_finish(dir as isize),
            _ => apply_adjust(
                row,
                dir,
                &mut settings.mix,
                &mut settings.pixel_mode,
                &mut settings.shake,
                &mut settings.play,
            ),
        }
    }

    let clicked = state.clicked.take().map(|idx| rows[idx]);
    let confirm = key(KeyCode::Enter) || key(KeyCode::Space) || pad_confirm;
    match clicked.or(confirm.then_some(row)) {
        // Panels open over the menu, which is still there when they close.
        Some(MenuRow::Achievements) => *panel = Panel::Achievements,
        Some(MenuRow::Leaderboard) => *panel = Panel::Board,
        _ => {}
    }
    if let Some(target) = clicked.or(confirm.then_some(row)) {
        activate_row(
            target,
            state,
            &mut paused,
            &mut time,
            &mut settings.pixel_mode,
            &mut settings.shake,
            &mut settings.play,
            &mut settings.profiles,
            &mut settings.focus,
            &settings.cap_box,
            &settings.nick_box,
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
    play: &mut crate::player::PlaySettings,
    profiles: &mut ProfileStore,
    focus: &mut ResMut<InputFocus>,
    cap_box: &Query<Entity, With<CapBox>>,
    nick_box: &Query<Entity, With<NickBox>>,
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
        MenuRow::AimGuide => play.bank_preview = !play.bank_preview,
        MenuRow::ShellStyle => play.style = play.style.step(1),
        MenuRow::Reload => switch_reload(play),
        MenuRow::Video => menu.turn_to(MenuPage::Video, MenuRow::PixelMode),
        MenuRow::Profile => menu.turn_to(MenuPage::Profile, MenuRow::ActiveProfile),
        MenuRow::Stats => {
            menu.stats = stats::View::default();
            menu.turn_to(MenuPage::Stats, MenuRow::StatsTab(stats::Tab::Lifetime));
        }
        MenuRow::StatsTab(tab) => {
            menu.redraw = menu.stats.select(tab) || menu.redraw;
        }
        MenuRow::Back => {
            if menu.standalone {
                resume_game(paused, time, commands, overlay);
            } else {
                menu.turn_to(MenuPage::Main, menu.page.parent_row());
            }
        }
        MenuRow::Screenshake => cycle_shake(shake, 1),
        MenuRow::FrameCap => {
            if let Ok(id) = cap_box.single()
                && focus.get() != Some(id)
            {
                focus.set(id, FocusCause::Navigated);
            }
        }
        MenuRow::Nickname => {
            if let Ok(id) = nick_box.single()
                && focus.get() != Some(id)
            {
                focus.set(id, FocusCause::Navigated);
            }
        }
        MenuRow::ActiveProfile | MenuRow::NewProfile | MenuRow::DeleteProfile
            if session.live_run() => {}
        MenuRow::ActiveProfile => profiles.switch_by_delta(1),
        MenuRow::RandomName => profiles.random_nickname(),
        MenuRow::Apparel(slot) => profiles.cycle_apparel(slot, 1),
        MenuRow::CloakColor => profiles.cycle_cloak_color(1),
        MenuRow::ShaderFinish => profiles.cycle_finish(1),
        MenuRow::NewProfile => profiles.create_profile(None),
        MenuRow::DeleteProfile => {
            profiles.delete_active();
        }
        MenuRow::Hub => {
            sandbox.active = false;
            session.enter_hub(&content.0);
            resume_game(paused, time, commands, overlay);
        }
        MenuRow::Restart => {
            sandbox.active = false;
            session.reset_run(&content.0);
            resume_game(paused, time, commands, overlay);
        }
        MenuRow::Quit => {
            exit.write(AppExit::Success);
        }
        MenuRow::Master
        | MenuRow::Ambient
        | MenuRow::Sfx
        | MenuRow::ShellSpeed
        | MenuRow::Achievements
        | MenuRow::Leaderboard => {}
    }
}

fn quick_shortcuts(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    paused: Res<Paused>,
    loadout: Res<LoadoutOpen>,
    panel: Res<Panel>,
    menu: Res<MenuState>,
    mut pixel_mode: ResMut<PixelMode>,
    mut exit: MessageWriter<AppExit>,
) {
    if !paused.0 || loadout.0 || *panel != Panel::None {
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

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn sync_overlay(
    paused: Res<Paused>,
    loadout: Res<LoadoutOpen>,
    menu: Res<MenuState>,
    settings: ToggleSettings,
    session: Res<Session>,
    kit: Res<Kit>,
    mut buttons: Query<(&RowButton, &mut MaterialNode<SlabMaterial>)>,
    mut markers: Query<(&RowMarker, &mut Visibility)>,
    mut labels: Query<(&RowLabel, &mut TextColor)>,
    mut values: Query<(&RowValue, &mut Text, &mut TextColor), Without<RowLabel>>,
    mut footer: Query<&mut Text, (With<FooterText>, Without<RowValue>)>,
) {
    if !paused.0 || loadout.0 {
        return;
    }
    for (btn, mut slab) in &mut buttons {
        let wanted = kit.slab(menu.row_slab(btn.0));
        if slab.0 != wanted.0 {
            *slab = wanted;
        }
    }
    for (marker, mut visibility) in &mut markers {
        visibility.set_if_neq(if marker.0 == menu.focus {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for (label, mut color) in &mut labels {
        color.0 = if label.0 == menu.focus {
            TEXT_DARK
        } else {
            TEXT_IVORY
        };
    }
    for (val, mut text, mut color) in &mut values {
        let Some(&row) = menu.page.rows().get(val.0) else {
            continue;
        };
        let next = row_value(
            row,
            &settings.mix,
            &settings.pixel_mode,
            &settings.shake,
            &settings.play,
            &settings.profiles,
            session.live_run(),
        );
        if text.0 != next {
            text.0 = next;
        }
        color.0 = if val.0 == menu.focus {
            TEXT_DARK
        } else {
            TEXT_BRASS
        };
    }
    for mut line in &mut footer {
        let profile = settings.profiles.active();
        let mut next = match menu.page.rows().get(menu.focus) {
            Some(MenuRow::Apparel(slot)) => slot.hints(profile),
            Some(MenuRow::CloakColor) => crate::wardrobe::cloak_hints(profile),
            Some(MenuRow::ShaderFinish) => crate::wardrobe::finish_hints(profile),
            Some(MenuRow::ShellStyle) => {
                match settings.play.style {
                    ShellStyle::Classic => "The game as it was. Runs count for the leaderboards.",
                    ShellStyle::UpClose => "On trial: the same rules, with slower shells, nearer foes and heavier hits.\nTakes full effect in the next room. Stays off the leaderboards.",
                    ShellStyle::Gunplay => "On trial: six shells, a roll through bullets, and foes that shoot. Recall reloads;\npress it again as the rings meet for a charged clip. Stays off the leaderboards.",
                }
                .into()
            }
            Some(MenuRow::ShellSpeed) if settings.play.style != ShellStyle::UpClose => {
                "Only Up Close lets you change this.".into()
            }
            Some(MenuRow::Reload) if settings.play.style != ShellStyle::Gunplay => {
                "Only Roll & Reload has this.".into()
            }
            Some(MenuRow::Reload) => {
                "Shells Return: spent shells fly back and cut through what is in the way.\nNew Shells: they stay where they fell, and new ones are loaded by hand.".into()
            }
            Some(MenuRow::ShellSpeed) => "How fast shells fly, next to Classic.".into(),
            _ if menu.preview(&session) => "Choose a look · Changes save automatically".into(),
            _ => String::new(),
        };
        // Why a name is not the one asked for matters more than the standing line.
        if menu.page == MenuPage::Profile
            && let Some(notice) = &settings.profiles.notice
        {
            next.clone_from(notice);
        }
        if menu.preview(&session) {
            next.push_str("\nQ / E  or  LB / RB   ·   Rotate");
        }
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
    kit: Res<Kit>,
    mut boxes: Query<(Entity, &mut EditableText), With<CapBox>>,
    mut frames: Query<&mut MaterialNode<SlabMaterial>, With<CapFrame>>,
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
    for mut frame in &mut frames {
        light_well(&kit, &mut frame, focused);
    }
    for mut hint in &mut hints {
        hint.set_if_neq(if !focused && text.value() == "" {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

/// Shows the active profile nickname in its box while leaving active typing alone.
fn sync_nick_box(
    menu: Res<MenuState>,
    focus: Res<InputFocus>,
    profiles: Res<ProfileStore>,
    kit: Res<Kit>,
    mut boxes: Query<(Entity, &mut EditableText), With<NickBox>>,
    mut frames: Query<&mut MaterialNode<SlabMaterial>, With<NickFrame>>,
) {
    let Ok((id, mut text)) = boxes.single_mut() else {
        return;
    };
    let focused = focus.get() == Some(id);
    let wanted = &profiles.active().nickname;
    if !focused && menu.draft.is_none() && text.value() != wanted.as_str() {
        text.editor_mut().set_text(wanted);
    }
    for mut frame in &mut frames {
        light_well(&kit, &mut frame, focused);
    }
}

/// A text box's well is edged in crystal while it has the keyboard.
fn light_well(kit: &Kit, frame: &mut Mut<MaterialNode<SlabMaterial>>, focused: bool) {
    let wanted = kit.slab(if focused { Slab::WellOn } else { Slab::Well });
    if frame.0 != wanted.0 {
        **frame = wanted;
    }
}

/// Takes what was typed in the frame cap or nickname box once typing ends. Escape cancels.
/// Runs after the frame's keystrokes have reached the box.
fn commit_cap(
    keys: Res<ButtonInput<KeyCode>>,
    caps: Query<(Entity, &EditableText), With<CapBox>>,
    nicks: Query<(Entity, &EditableText), (With<NickBox>, Without<CapBox>)>,
    mut focus: ResMut<InputFocus>,
    mut menu: ResMut<MenuState>,
    mut cap: ResMut<FrameCap>,
    mut profiles: ResMut<ProfileStore>,
) {
    let submitted = std::mem::take(&mut menu.submitted);
    let escaped = keys.just_pressed(KeyCode::Escape);
    if !caps.is_empty() {
        let typed = match caps.iter().find(|(id, _)| focus.get() == Some(*id)) {
            Some((_, text)) if submitted => {
                focus.clear();
                menu.draft = None;
                Some(text.value().to_string())
            }
            Some((_, text)) => {
                menu.draft = Some(text.value().to_string());
                None
            }
            None => menu.draft.take().filter(|_| !escaped),
        };
        if let Some(typed) = typed {
            cap.set_if_neq(parse_cap(&typed));
        }
    } else if !nicks.is_empty() {
        let typed = match nicks.iter().find(|(id, _)| focus.get() == Some(*id)) {
            Some((_, text)) if submitted => {
                focus.clear();
                menu.draft = None;
                Some(text.value().to_string())
            }
            Some((_, text)) => {
                menu.draft = Some(text.value().to_string());
                None
            }
            None => menu.draft.take().filter(|_| !escaped),
        };
        if let Some(typed) = typed {
            profiles.set_nickname(&typed);
        }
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
    fn stats_opens_from_pause_and_shows_profile_and_run_data() {
        use crate::achievements::Stat;

        let (mut app, window, _) = cap_input_app(None);
        app.insert_resource(ProfileStore::memory());
        let profile = app
            .world_mut()
            .resource_mut::<ProfileStore>()
            .into_inner()
            .active_mut();
        profile.add_stat(Stat::RunsStarted, 1379);
        profile.raise_stat(Stat::LongestTrickChain, 17);
        app.world_mut().resource_mut::<Session>().game.score = 12345;
        let tap = |app: &mut App, code, logical| key_tap(app, window, code, logical, None);
        let text_shown = |app: &mut App, expected: &str| {
            app.world_mut()
                .query::<&Text>()
                .iter(app.world())
                .any(|t| t.0 == expected)
        };
        let stats_index = MenuPage::Main
            .rows()
            .iter()
            .position(|row| *row == MenuRow::Stats)
            .unwrap();
        for _ in 0..stats_index {
            tap(&mut app, KeyCode::ArrowDown, Key::ArrowDown);
        }
        tap(&mut app, KeyCode::Enter, Key::Enter);
        assert_eq!(app.world().resource::<MenuState>().page, MenuPage::Stats);
        assert!(text_shown(&mut app, "1,379"));
        tap(&mut app, KeyCode::ArrowDown, Key::ArrowDown);
        assert!(text_shown(&mut app, "Wardens"));
        tap(&mut app, KeyCode::ArrowRight, Key::ArrowRight);
        tap(&mut app, KeyCode::Enter, Key::Enter);
        assert!(text_shown(&mut app, "Longest trick chain"));
        assert!(text_shown(&mut app, "17"));
        tap(&mut app, KeyCode::ArrowRight, Key::ArrowRight);
        tap(&mut app, KeyCode::Enter, Key::Enter);
        assert!(text_shown(&mut app, "12,345"));
        tap(&mut app, KeyCode::Escape, Key::Escape);
        let menu = app.world().resource::<MenuState>();
        assert_eq!(menu.page, MenuPage::Main);
        assert_eq!(menu.focus, stats_index);
        assert!(app.world().resource::<Paused>().0);
        assert!(
            app.world_mut()
                .query_filtered::<Entity, With<FooterText>>()
                .iter(app.world())
                .next()
                .is_none()
        );
    }

    #[test]
    fn staged_stats_opens_the_requested_tab() {
        for (stage, tab, focus) in [
            (StagedStatsTab::Bests, stats::Tab::Bests, 1),
            (StagedStatsTab::Current, stats::Tab::Run, 2),
        ] {
            let (mut app, _, _) = cap_input_app(None);
            app.world_mut().resource_mut::<Session>().run.phase = RunPhase::Playing;
            app.world_mut().resource_mut::<Paused>().0 = false;
            let overlay = app
                .world_mut()
                .query_filtered::<Entity, With<Overlay>>()
                .single(app.world())
                .unwrap();
            app.world_mut().despawn(overlay);
            app.insert_resource(StagedMenu(MenuPage::Stats));
            app.insert_resource(stage);
            app.update();

            let menu = app.world().resource::<MenuState>();
            assert_eq!(menu.stats.tab, tab);
            assert_eq!(menu.focus, focus);
            assert!(!app.world().contains_resource::<StagedStatsTab>());
        }
    }

    #[test]
    fn staged_stats_accepts_gamepad_and_pointer_navigation() {
        use bevy::camera::RenderTarget;
        use bevy::input::gamepad::{RawGamepadButtonChangedEvent, RawGamepadEvent};
        use bevy::picking::{
            backend::HitData,
            events::Pointer,
            pointer::{Location, PointerButton, PointerId},
        };

        let (mut app, window, _) = cap_input_app(None);
        app.world_mut().resource_mut::<Session>().run.phase = RunPhase::Playing;
        app.world_mut().resource_mut::<Paused>().0 = false;
        let overlay = app
            .world_mut()
            .query_filtered::<Entity, With<Overlay>>()
            .single(app.world())
            .unwrap();
        app.world_mut().despawn(overlay);
        app.insert_resource(StagedMenu(MenuPage::Stats));
        app.update();
        assert_eq!(app.world().resource::<MenuState>().page, MenuPage::Stats);
        let pad = app.world_mut().spawn(Gamepad::default()).id();
        let press = |app: &mut App, button| {
            app.world_mut().write_message(RawGamepadEvent::Button(
                RawGamepadButtonChangedEvent::new(pad, button, 1.0),
            ));
            app.update();
        };
        press(&mut app, GamepadButton::DPadRight);
        press(&mut app, GamepadButton::South);
        assert_eq!(
            app.world().resource::<MenuState>().stats.tab,
            stats::Tab::Bests
        );

        let back = app
            .world_mut()
            .query::<(Entity, &RowButton)>()
            .iter(app.world())
            .find(|(_, button)| MenuPage::Stats.rows()[button.0] == MenuRow::Back)
            .unwrap()
            .0;
        app.world_mut().trigger(PointerClick {
            entity: back,
            pointer: Pointer::new(
                PointerId::Mouse,
                Location {
                    target: RenderTarget::Window(bevy::window::WindowRef::Entity(window))
                        .normalize(Some(window))
                        .unwrap(),
                    position: Vec2::ZERO,
                },
            ),
            button: PointerButton::Primary,
            hit: HitData::new(window, 0.0, None, None),
            duration: std::time::Duration::ZERO,
            count: 1,
        });
        app.update();
        assert!(!app.world().resource::<Paused>().0);
    }

    #[test]
    fn only_the_mirror_keeps_the_skater_clock_running_while_paused() {
        use crate::player::{SkaterClock, tick_skater};
        let (mut app, _, _) = cap_input_app(None);
        let mut hub = Session::new_hub(&app.world().resource::<GameContent>().0).unwrap();
        hub.run.phase = RunPhase::Playing;
        let dt = std::time::Duration::from_millis(16);
        app.insert_resource(hub)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(dt))
            .init_resource::<Time<SkaterClock>>()
            .add_systems(PreUpdate, tick_skater);
        app.world_mut().resource_mut::<Time<Virtual>>().pause();
        app.update();
        assert!(
            app.world()
                .resource::<Time<SkaterClock>>()
                .delta()
                .is_zero()
        );
        app.world_mut()
            .resource_mut::<MenuState>()
            .turn_to(MenuPage::Profile, MenuRow::CloakColor);
        app.update();
        assert!(app.world().resource::<Time>().delta().is_zero());
        assert_eq!(app.world().resource::<Time<SkaterClock>>().delta(), dt);
    }

    #[test]
    fn mirror_cycles_each_slot_and_skips_locked_styles() {
        use crate::wardrobe::{Piece, Slot};
        let (mut app, window, _) = cap_input_app(None);
        let mut hub = Session::new_hub(&app.world().resource::<GameContent>().0).unwrap();
        hub.run.phase = RunPhase::Playing;
        app.insert_resource(hub)
            .insert_resource(ProfileStore::memory());
        app.world_mut()
            .resource_mut::<MenuState>()
            .turn_to(MenuPage::Profile, MenuRow::Apparel(Slot::Head));
        app.update();
        let tap = |app: &mut App, code, logical| key_tap(app, window, code, logical, None);
        let revision = app.world().resource::<ProfileStore>().revision;
        for _ in Slot::ALL {
            tap(&mut app, KeyCode::ArrowLeft, Key::ArrowLeft);
            tap(&mut app, KeyCode::ArrowDown, Key::ArrowDown);
        }
        // Color and finish follow the three apparel rows. None should rebuild the hub.
        tap(&mut app, KeyCode::ArrowRight, Key::ArrowRight);
        tap(&mut app, KeyCode::ArrowDown, Key::ArrowDown);
        tap(&mut app, KeyCode::ArrowRight, Key::ArrowRight);
        assert_eq!(app.world().resource::<ProfileStore>().revision, revision);
        let profile = app.world().resource::<ProfileStore>().active();
        assert_eq!(
            profile.outfit.0,
            [Piece::Sunhat, Piece::Guards, Piece::Blades]
        );
    }

    #[test]
    fn the_press_that_opens_the_mirror_chooses_nothing_inside_it() {
        use bevy::input::ButtonState;
        let (mut app, window, _) = cap_input_app(None);
        let mut hub = Session::new_hub(&app.world().resource::<GameContent>().0).unwrap();
        hub.run.phase = RunPhase::Playing;
        app.insert_resource(hub)
            .insert_resource(ProfileStore::memory());
        app.world_mut().resource_mut::<Paused>().0 = false;
        app.world_mut()
            .insert_resource(StagedMenu(MenuPage::Profile));
        let profiles = app.world().resource::<ProfileStore>().active().clone();
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::Enter,
            logical_key: Key::Enter,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window,
        });
        app.update();
        assert!(app.world().resource::<Paused>().0);
        assert_eq!(app.world().resource::<ProfileStore>().active(), &profiles);
    }

    #[test]
    fn standalone_menu_closes_straight_to_play_on_escape_and_back() {
        let (mut app, window, _) = cap_input_app(None);
        let tap = |app: &mut App, code, logical| key_tap(app, window, code, logical, None);

        // Start unpaused, then open Profile directly via StagedMenu (like the Hub mirror).
        app.world_mut().resource_mut::<Paused>().0 = false;
        let old: Vec<Entity> = app
            .world_mut()
            .query_filtered::<Entity, With<Overlay>>()
            .iter(app.world())
            .collect();
        for e in old {
            app.world_mut().entity_mut(e).despawn();
        }
        app.world_mut()
            .insert_resource(StagedMenu(MenuPage::Profile));
        app.update();
        assert!(app.world().resource::<Paused>().0);
        assert_eq!(app.world().resource::<MenuState>().page, MenuPage::Profile);
        assert!(app.world().resource::<MenuState>().standalone);

        // Escape closes straight out instead of returning to MenuPage::Main.
        tap(&mut app, KeyCode::Escape, Key::Escape);
        assert!(!app.world().resource::<Paused>().0);

        // Same for Back row on any standalone page (e.g. Video).
        app.world_mut().insert_resource(StagedMenu(MenuPage::Video));
        app.update();
        assert!(app.world().resource::<Paused>().0);
        let back_idx = MenuPage::Video
            .rows()
            .iter()
            .position(|&r| r == MenuRow::Back)
            .unwrap();
        app.world_mut().resource_mut::<MenuState>().focus = back_idx;
        tap(&mut app, KeyCode::Enter, Key::Enter);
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
            include_bytes!("../../assets/fonts/Figtree-Medium.ttf").to_vec(),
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
            .init_resource::<LoadoutOpen>()
            .init_resource::<Panel>()
            .init_resource::<InputDevice>()
            .init_resource::<MenuState>()
            .init_resource::<TrinketCache>()
            .init_resource::<AudioMix>()
            .init_resource::<PixelMode>()
            .init_resource::<crate::player::PlaySettings>()
            .init_resource::<Shake>()
            .init_resource::<Sandbox>()
            .init_resource::<Intent>()
            .insert_resource(ProfileStore::load())
            // The menu is cut from stone, which it can do without a renderer to show it.
            .init_resource::<Kit>()
            .init_resource::<Assets<SlabMaterial>>()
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
            let frame = spawn_cap_box(&mut cmd, initial_cap, &fonts_clone, &Kit::default());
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
