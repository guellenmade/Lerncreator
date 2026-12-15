pub const POINTS_PER_CORRECT: u32 = 10;
pub const LEVEL_UP_BONUS: u32 = 50;
pub const MAX_LEVEL: u8 = 3;
pub const UNLOCK_PERCENT: u32 = 80;
pub const UNLOCK_MIN_ANSWERS: u32 = 5;

pub fn streak_multiplier(streak: u32) -> f64 {
    match streak {
        0..=2 => 1.0,
        3..=4 => 1.5,
        _ => 2.0,
    }
}

pub fn points_for_answer(streak_after: u32) -> u32 {
    (POINTS_PER_CORRECT as f64 * streak_multiplier(streak_after)).round() as u32
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LevelStats {
    pub correct: u32,
    pub answered: u32,
}

impl LevelStats {
    pub fn percent(&self) -> u8 {
        self.correct
            .saturating_mul(100)
            .checked_div(self.answered)
            .map(|percent| percent.min(100) as u8)
            .unwrap_or(0)
    }

    pub fn reached_unlock(&self) -> bool {
        self.answered > 0 && self.correct * 100 >= UNLOCK_PERCENT * self.answered
    }

    pub fn unlock_ready(&self) -> bool {
        self.answered >= UNLOCK_MIN_ANSWERS && self.reached_unlock()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnswerScore {
    pub points: u32,
    pub multiplier_percent: u32,
    pub level_up_bonus: u32,
    pub unlocked_level: Option<u8>,
}

impl AnswerScore {
    pub fn total(&self) -> u32 {
        self.points + self.level_up_bonus
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    pub levels: [LevelStats; MAX_LEVEL as usize],
    pub unlocked: u8,
    pub points: u32,
    pub streak: u32,
    pub best_streak: u32,
    pub level_up_bonuses: u32,
}

impl Default for Progress {
    fn default() -> Self {
        Self {
            levels: [LevelStats::default(); MAX_LEVEL as usize],
            unlocked: 1,
            points: 0,
            streak: 0,
            best_streak: 0,
            level_up_bonuses: 0,
        }
    }
}

impl Progress {
    pub fn record(&mut self, level: u8, correct: bool) -> AnswerScore {
        let level = level.clamp(1, MAX_LEVEL);
        let slot = &mut self.levels[(level - 1) as usize];
        slot.answered += 1;
        let mut points = 0;
        let mut multiplier_percent = 100;
        if correct {
            slot.correct += 1;
            self.streak += 1;
            self.best_streak = self.best_streak.max(self.streak);
            multiplier_percent = (streak_multiplier(self.streak) * 100.0).round() as u32;
            points = points_for_answer(self.streak);
            self.points += points;
        } else {
            self.streak = 0;
        }
        let mut level_up_bonus = 0;
        let mut unlocked_level = None;
        if level == self.unlocked && level < MAX_LEVEL && slot.unlock_ready() {
            self.unlocked = level + 1;
            unlocked_level = Some(level + 1);
            level_up_bonus = LEVEL_UP_BONUS;
            self.points += level_up_bonus;
            self.level_up_bonuses += 1;
        }
        AnswerScore {
            points,
            multiplier_percent,
            level_up_bonus,
            unlocked_level,
        }
    }

    pub fn level_percent(&self, level: u8) -> u8 {
        let level = level.clamp(1, MAX_LEVEL);
        self.levels[(level - 1) as usize].percent()
    }

    pub fn global_percent(&self, solved_cards: u32, total_cards: u32) -> u8 {
        solved_cards
            .saturating_mul(100)
            .checked_div(total_cards)
            .map(|percent| percent.min(100) as u8)
            .unwrap_or(0)
    }

    pub fn is_unlocked(&self, level: u8) -> bool {
        level >= 1 && level <= self.unlocked
    }
}
