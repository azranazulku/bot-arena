//! Elo ratings.

/// The rating of a new bot.
pub const START: i32 = 1200;
/// The most a rating can change in one match.
pub const K: f64 = 32.0;

/// The result from the first player's point of view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Score {
    Win,
    Draw,
    Loss,
}

/// Returns how much the first player's rating changes. The second player's rating changes by
/// the same amount in the other direction, so the sum of all ratings stays the same.
pub fn change(first: i32, second: i32, score: Score) -> i32 {
    let difference = f64::from(second) - f64::from(first);
    let expected = 1.0 / (1.0 + 10f64.powf(difference / 400.0));
    let actual = match score {
        Score::Win => 1.0,
        Score::Draw => 0.5,
        Score::Loss => 0.0,
    };
    (K * (actual - expected)).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_players_exchange_half_of_k() {
        assert_eq!(change(1200, 1200, Score::Win), 16);
        assert_eq!(change(1200, 1200, Score::Draw), 0);
        assert_eq!(change(1200, 1200, Score::Loss), -16);
    }

    #[test]
    fn surprising_results_count_more() {
        // The stronger player is expected to score 10/11 at a difference of 400.
        assert_eq!(change(1600, 1200, Score::Win), 3);
        assert_eq!(change(1600, 1200, Score::Draw), -13);
        assert_eq!(change(1600, 1200, Score::Loss), -29);
        assert_eq!(change(1200, 1600, Score::Win), 29);
    }

    #[test]
    fn result_does_not_depend_on_the_order_of_the_players() {
        for (a, b) in [(1200, 1200), (1500, 1210), (900, 2400), (-50, 3000)] {
            assert_eq!(change(a, b, Score::Win), -change(b, a, Score::Loss));
            assert_eq!(change(a, b, Score::Draw), -change(b, a, Score::Draw));
        }
    }

    #[test]
    fn change_is_never_larger_than_k() {
        for score in [Score::Win, Score::Draw, Score::Loss] {
            assert!(change(i32::MIN, i32::MAX, score).abs() <= 32);
            assert!(change(i32::MAX, i32::MIN, score).abs() <= 32);
        }
    }
}
