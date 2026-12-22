//! The narrator: very old, slightly tired, and back in the courtyard again. These lines only
//! ever sit beside the text that says what happened or what to do, never in its place.

use sim::modes::ChallengeSeal;

const FELL_EARLY: &[&str] = &[
    "That was the doormat.",
    "We don't have to tell anyone about that one.",
    "A warm-up. Obviously.",
    "Four thousand years of experience, everybody.",
];
const FELL: &[&str] = &[
    "Immortal. Not invincible. There's a difference.",
    "See you in the courtyard.",
    "I built that. I built the thing that did that.",
    "It's fine. I had nothing planned this century.",
    "The floor and I are old friends.",
    "Right. From the top.",
    "Skill issue, as the ancients say. I am the ancients.",
    "Have you tried not getting hit?",
    "Death is temporary. The mess is forever.",
    "I used to have people for this.",
];
const FELL_TO_BOSS: &[&str] = &[
    "Their performance review will reflect this.",
    "In my defence, I designed them to be good at it.",
    "And I gave them a reference.",
    "You'd think they'd remember who hired them.",
];
const WON: &[&str] = &[
    "Spotless. Give it a week.",
    "I'd like to thank me.",
    "And nobody was even watching.",
    "Same time tomorrow?",
];
const BOSS: &[&str] = &[
    "FORMER EMPLOYEE",
    "DISPUTED TERMINATION",
    "STILL ON THE PAYROLL",
    "DOES NOT TAKE FEEDBACK",
];
const CLEARED: &[&str] = &[
    "CHAMBER CLEARED",
    "TIDY ENOUGH",
    "CHAMBER CLEARED",
    "GOOD AS OLD",
    "CHAMBER CLEARED",
    "THAT'LL DO",
];

/// The same line for the same moment, so that it can be asked for every frame.
fn pick(lines: &'static [&'static str], moment: u64) -> &'static str {
    let mixed = (moment ^ (moment >> 31)).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 33;
    lines[(mixed % lines.len() as u64) as usize]
}

/// `depth` counts chambers from zero.
pub fn fell(depth: u32, boss: bool, moment: u64) -> &'static str {
    let lines = if boss {
        FELL_TO_BOSS
    } else if depth < 2 {
        FELL_EARLY
    } else {
        FELL
    };
    pick(lines, moment)
}

pub fn won(moment: u64) -> &'static str {
    pick(WON, moment)
}

pub fn boss(moment: u64) -> &'static str {
    pick(BOSS, moment)
}

pub fn cleared(moment: u64) -> &'static str {
    pick(CLEARED, moment)
}

pub fn seal(seal: ChallengeSeal) -> &'static str {
    match seal {
        ChallengeSeal::HazardDamage => "The building was up to code when I built it.",
        ChallengeSeal::PerfectCatch => "Close enough is not enough.",
        ChallengeSeal::MoreBullets => "They found the good cupboard.",
        ChallengeSeal::ExtraChargers => "Who keeps letting them in?",
        ChallengeSeal::FastAttacks => "Someone gave the statues coffee.",
        ChallengeSeal::EnemySpeed => "They heard there was a deadline.",
        ChallengeSeal::PureKinetic => "Back in my day we had one shell, and it was round.",
        ChallengeSeal::OneShell => "Try not to lose it.",
        ChallengeSeal::GlassPetal => "Please do not touch the exhibit.",
        ChallengeSeal::AllRisk => "I should have cut staff centuries ago.",
        ChallengeSeal::RicochetOnly => "Shooting straight is for the young.",
        ChallengeSeal::LockedLoadout => "Dance with the one that brought you.",
        ChallengeSeal::BowlingAlley => "The boulders were my idea. Sorry.",
        ChallengeSeal::Conductive => "Wear rubber sandals.",
        ChallengeSeal::GameSpeed => "I have eternity, but you seem busy.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_keeps_its_line_and_different_moments_vary() {
        assert_eq!(fell(9, false, 77), fell(9, false, 77));
        let seen: std::collections::BTreeSet<_> = (0..200).map(|m| fell(9, false, m)).collect();
        assert_eq!(seen.len(), FELL.len());
    }
}
