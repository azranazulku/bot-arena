//! Chooses who plays the next ladder match.

/// Opponents are usually chosen among this many bots with the closest ratings.
const NEIGHBOURS: usize = 4;
/// One in this many matches is against any bot, so that everybody can meet everybody.
const ANYBODY: u64 = 5;

#[derive(Debug, Clone, Copy)]
pub struct Candidate {
    pub bot: i64,
    /// `None` for built-in bots.
    pub owner: Option<i64>,
    pub rating: i32,
    /// Matches played or waiting.
    pub games: i64,
    /// Whether it is time for this bot to play again.
    pub is_due: bool,
}

/// Returns the bots for the next match, in starting order, or `None` if no match is due.
///
/// The due bot with the fewest games plays. Two bots of the same user never meet, because
/// that user could decide who wins. `random` returns any number.
pub fn pair(candidates: &[Candidate], mut random: impl FnMut() -> u64) -> Option<(i64, i64)> {
    let mut pick = |count: usize| (random() % count.max(1) as u64) as usize;

    let can_play =
        |a: &Candidate, b: &Candidate| a.bot != b.bot && (a.owner != b.owner || a.owner.is_none());
    let due: Vec<_> = candidates
        .iter()
        .filter(|bot| bot.is_due && candidates.iter().any(|other| can_play(bot, other)))
        .collect();
    let fewest = due.iter().map(|bot| bot.games).min()?;
    let first: Vec<_> = due.into_iter().filter(|bot| bot.games == fewest).collect();
    let first = *first.get(pick(first.len()))?;

    let mut opponents: Vec<_> = candidates
        .iter()
        .filter(|bot| can_play(first, bot))
        .collect();
    opponents.sort_by_key(|bot| (bot.rating.abs_diff(first.rating), bot.bot));
    if pick(ANYBODY as usize) != 0 {
        opponents.truncate(NEIGHBOURS);
    }
    let second = *opponents.get(pick(opponents.len()))?;

    // Neither side has an advantage, but the order should not depend on who was chosen first.
    Some(if pick(2) == 0 {
        (first.bot, second.bot)
    } else {
        (second.bot, first.bot)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn bot(bot: i64, owner: Option<i64>, rating: i32, games: i64) -> Candidate {
        Candidate {
            bot,
            owner,
            rating,
            games,
            is_due: true,
        }
    }

    /// Counts how often each bot is the opponent of bot 1 in many matches.
    fn opponents(candidates: &[Candidate]) -> BTreeMap<i64, u32> {
        let mut state = 1u64;
        let mut random = || {
            // SplitMix64
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        let mut counts = BTreeMap::new();
        for _ in 0..5000 {
            let (a, b) = pair(candidates, &mut random).unwrap();
            assert!(a == 1 || b == 1);
            *counts.entry(a + b - 1).or_default() += 1;
        }
        counts
    }

    #[test]
    fn close_ratings_are_preferred_but_everybody_can_meet() {
        let mut candidates = vec![bot(1, Some(1), 1200, 0)];
        candidates.extend((2..=11).map(|id| bot(id, Some(id), 1200 + 50 * id as i32, 5)));
        let counts = opponents(&candidates);
        assert_eq!(counts.len(), 10, "{counts:?}");
        let close: u32 = (2..=5).map(|id| counts[&id]).sum();
        // 80 % directly, and 40 % of the remaining 20 % by chance.
        assert!((4200..4600).contains(&close), "{counts:?}");
    }

    #[test]
    fn bots_of_the_same_user_never_meet() {
        let candidates = [
            bot(1, Some(1), 1200, 0),
            bot(2, Some(1), 1200, 5),
            bot(3, Some(2), 2000, 5),
        ];
        assert_eq!(opponents(&candidates).into_keys().collect::<Vec<_>>(), [3]);
        assert_eq!(pair(&candidates[..2], || 0), None);
    }

    #[test]
    fn built_in_bots_play_each_other() {
        assert!(pair(&[bot(1, None, 0, 0), bot(2, None, 0, 0)], || 0).is_some());
    }

    #[test]
    fn nothing_happens_without_a_due_bot_or_an_opponent() {
        let mut candidates = [bot(1, None, 0, 0), bot(2, None, 0, 0)];
        assert_eq!(pair(&[], || 0), None);
        assert_eq!(pair(&candidates[..1], || 0), None);
        for candidate in &mut candidates {
            candidate.is_due = false;
        }
        assert_eq!(pair(&candidates, || 0), None);
    }
}
