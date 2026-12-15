use lernbau_core::scoring::{
    points_for_answer, streak_multiplier, LevelStats, Progress, LEVEL_UP_BONUS, MAX_LEVEL,
    POINTS_PER_CORRECT, UNLOCK_MIN_ANSWERS, UNLOCK_PERCENT,
};

#[test]
fn multiplier_steps_are_one_one_and_a_half_and_two() {
    assert_eq!(streak_multiplier(0), 1.0);
    assert_eq!(streak_multiplier(1), 1.0);
    assert_eq!(streak_multiplier(2), 1.0);
    assert_eq!(streak_multiplier(3), 1.5);
    assert_eq!(streak_multiplier(4), 1.5);
    assert_eq!(streak_multiplier(5), 2.0);
    assert_eq!(streak_multiplier(12), 2.0);
}

#[test]
fn points_are_ten_with_multiplier() {
    assert_eq!(POINTS_PER_CORRECT, 10);
    assert_eq!(points_for_answer(1), 10);
    assert_eq!(points_for_answer(2), 10);
    assert_eq!(points_for_answer(3), 15);
    assert_eq!(points_for_answer(4), 15);
    assert_eq!(points_for_answer(5), 20);
    assert_eq!(points_for_answer(50), 20);
}

#[test]
fn four_correct_answers_unlock_the_next_level_with_bonus() {
    let mut progress = Progress::default();
    assert_eq!(progress.unlocked, 1);
    let mut total = 0;
    for _ in 0..4 {
        let score = progress.record(1, true);
        total += score.total();
    }
    assert_eq!(progress.points, total);
    assert_eq!(total, 10 + 10 + 15 + 15);
    assert_eq!(
        progress.level_up_bonuses, 0,
        "bei 100 Prozent im vierten Versuch"
    );
}

#[test]
fn eighty_percent_in_level_one_unlocks_level_two_once() {
    let mut progress = Progress::default();
    for _ in 0..4 {
        progress.record(1, true);
    }
    assert_eq!(
        progress.levels[0],
        LevelStats {
            correct: 4,
            answered: 4
        }
    );
    assert_eq!(
        progress.unlocked, 1,
        "vier richtige Aufgaben sind zu wenige"
    );
    progress.record(1, false);
    assert_eq!(
        progress.levels[0],
        LevelStats {
            correct: 4,
            answered: 5
        }
    );
    assert_eq!(progress.unlocked, 2);
}

#[test]
fn a_single_correct_answer_never_unlocks_a_level() {
    let mut progress = Progress::default();
    let score = progress.record(1, true);
    assert_eq!(score.unlocked_level, None);
    assert_eq!(progress.unlocked, 1);
    assert_eq!(UNLOCK_MIN_ANSWERS, 5);
}

#[test]
fn below_eighty_percent_does_not_unlock() {
    let mut progress = Progress::default();
    for _ in 0..42 {
        progress.record(1, true);
        progress.record(1, false);
    }
    let stats = progress.levels[0];
    assert_eq!(stats.answered, 84);
    assert_eq!(stats.correct, 42);
    assert_eq!(stats.percent(), 50);
    assert!(u32::from(stats.percent()) < UNLOCK_PERCENT);
    assert!(!stats.reached_unlock());
    assert!(!stats.unlock_ready());
    assert_eq!(progress.unlocked, 1);
}

#[test]
fn unlock_needs_eighty_percent_after_at_least_five_answers() {
    let ratio_only = LevelStats {
        correct: 79,
        answered: 100,
    };
    assert!(!ratio_only.reached_unlock());
    assert!(!ratio_only.unlock_ready());
    let eighty = LevelStats {
        correct: 4,
        answered: 5,
    };
    assert!(eighty.reached_unlock());
    assert!(eighty.unlock_ready());
    let too_few = LevelStats {
        correct: 2,
        answered: 2,
    };
    assert!(too_few.reached_unlock());
    assert!(
        !too_few.unlock_ready(),
        "zu wenige Antworten für 80 Prozent"
    );
}

#[test]
fn exactly_eighty_percent_unlocks_and_pays_the_bonus_once() {
    let mut progress = Progress::default();
    for _ in 0..4 {
        progress.record(1, true);
    }
    let mut bonus_count = 0;
    for _ in 0..20 {
        let score = progress.record(1, true);
        bonus_count += score.level_up_bonus;
    }
    assert_eq!(progress.levels[0].percent(), 100);
    assert_eq!(progress.unlocked, 2);
    assert_eq!(progress.level_up_bonuses, 1);
    assert_eq!(bonus_count, LEVEL_UP_BONUS);
}

#[test]
fn bonus_is_paid_at_the_moment_the_threshold_is_reached() {
    let mut progress = Progress::default();
    for _ in 0..4 {
        progress.record(1, true);
    }
    let score = progress.record(1, false);
    assert_eq!(score.level_up_bonus, LEVEL_UP_BONUS);
    assert_eq!(score.unlocked_level, Some(2));
    assert_eq!(progress.points, 10 + 10 + 15 + 15 + LEVEL_UP_BONUS);
}

#[test]
fn level_three_is_the_last_level() {
    let mut progress = Progress {
        unlocked: MAX_LEVEL,
        ..Progress::default()
    };
    for _ in 0..10 {
        let score = progress.record(MAX_LEVEL, true);
        assert_eq!(score.unlocked_level, None, "Level 4 darf nicht entstehen");
    }
    assert_eq!(progress.unlocked, MAX_LEVEL);
}

#[test]
fn wrong_answers_reset_the_streak_but_keep_points() {
    let mut progress = Progress::default();
    progress.record(1, true);
    progress.record(1, true);
    progress.record(1, true);
    let before = progress.points;
    let score = progress.record(1, false);
    assert_eq!(score.points, 0);
    assert_eq!(progress.points, before);
    assert_eq!(progress.streak, 0);
    assert_eq!(progress.best_streak, 3);
    assert_eq!(progress.levels[0].answered, 4);
    assert_eq!(progress.levels[0].correct, 3);
}

#[test]
fn levels_are_tracked_separately_and_global_percent_is_capped() {
    let mut progress = Progress::default();
    progress.record(1, true);
    progress.record(2, false);
    assert_eq!(
        progress.levels[0],
        LevelStats {
            correct: 1,
            answered: 1
        }
    );
    assert_eq!(
        progress.levels[1],
        LevelStats {
            correct: 0,
            answered: 1
        }
    );
    assert_eq!(progress.level_percent(1), 100);
    assert_eq!(progress.level_percent(2), 0);
    assert_eq!(progress.global_percent(3, 6), 50);
    assert_eq!(progress.global_percent(0, 0), 0);
    assert!(progress.is_unlocked(1));
    assert!(!progress.is_unlocked(2));
}
