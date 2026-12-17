use std::io::{self, IsTerminal, Write};
use std::time::Duration;

use arena_engine::{Direction, Game, MAP_SIZE, MAX_TURNS, Pos, Replay, Shot, Tank, Turn};

/// Clears the screen and moves the cursor to the top left.
const CLEAR_SCREEN: &str = "\x1b[2J\x1b[H";

/// Counts shots and hits of both players.
pub fn count_shots(replay: &Replay) -> [(usize, usize); 2] {
    let mut game = Game::new(replay.seed);
    let mut counts = [(0, 0); 2];
    for turn in &replay.turns {
        for (count, shot) in counts.iter_mut().zip(game.step(turn.actions)) {
            if let Some(shot) = shot {
                count.0 += 1;
                count.1 += usize::from(shot.hit);
            }
        }
    }
    counts
}

/// Draws every turn. In a terminal, the turns replace each other like an animation;
/// otherwise they are written one after another.
pub fn show(
    out: &mut impl Write,
    replay: &Replay,
    names: &[String; 2],
    delay: Duration,
) -> io::Result<()> {
    let animate = io::stdout().is_terminal();
    let mut game = Game::new(replay.seed);
    for turn in &replay.turns {
        let shots = game.step(turn.actions);
        if animate {
            write!(out, "{CLEAR_SCREEN}")?;
        }
        writeln!(out, "{}", frame(&game, turn, shots, names))?;
        out.flush()?;
        if animate {
            std::thread::sleep(delay);
        }
    }
    Ok(())
}

/// Draws the situation after `turn`.
fn frame(game: &Game, turn: &Turn, shots: [Option<Shot>; 2], names: &[String; 2]) -> String {
    let tanks = game.tanks();
    let mut text = format!("Turn {}/{MAX_TURNS}\n", game.turns_played());
    let border = format!("+{}+\n", "-".repeat(2 * usize::from(MAP_SIZE)));
    text += &border;
    for y in 0..MAP_SIZE {
        text += "|";
        for x in 0..MAP_SIZE {
            text += &tile(game, tanks, shots, Pos { x, y });
        }
        text += "|\n";
    }
    text += &border;

    let letters = ["A", "B"];
    for player in 0..2 {
        let tank = tanks[player];
        let hit = match shots[player] {
            Some(shot) if shot.hit => " - hit!",
            _ => "",
        };
        text += &format!(
            "{} {}  health {}  {:?}{hit}\n",
            letters[player], names[player], tank.health, turn.actions[player]
        );
    }
    for player in 0..2 {
        for line in turn.logs[player].lines() {
            text += &format!("{}> {line}\n", letters[player]);
        }
    }
    text
}

/// Draws one tile. It is two characters wide, which makes the map look roughly square.
fn tile(game: &Game, tanks: [Tank; 2], shots: [Option<Shot>; 2], pos: Pos) -> String {
    for (letter, tank) in ["A", "B"].iter().zip(tanks) {
        if tank.pos == pos {
            let arrow = match tank.direction {
                Direction::North => '^',
                Direction::East => '>',
                Direction::South => 'v',
                Direction::West => '<',
            };
            return match tank.health {
                0 => format!("{letter}x"),
                _ => format!("{letter}{arrow}"),
            };
        }
    }
    let is_crossed = |(tank, shot): (Tank, Option<Shot>)| {
        shot.is_some_and(|shot| is_between(pos, tank.pos, shot.end))
    };
    if game.map().is_wall(pos) {
        "##".to_owned()
    } else if tanks.into_iter().zip(shots).any(is_crossed) {
        " *".to_owned()
    } else {
        " .".to_owned()
    }
}

/// Whether `pos` lies on the horizontal or vertical line from `a` to `b`.
fn is_between(pos: Pos, a: Pos, b: Pos) -> bool {
    let in_range = |value, a: u8, b: u8| (a.min(b)..=a.max(b)).contains(&value);
    in_range(pos.x, a.x, b.x) && in_range(pos.y, a.y, b.y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use arena_engine::Action;

    #[test]
    fn frame_shows_tanks_shots_and_logs() {
        let mut game = Game::new(1);
        let turn = Turn {
            actions: [Action::Fire, Action::TurnLeft],
            logs: ["first\nsecond\n".to_owned(), String::new()],
        };
        let shots = game.step(turn.actions);
        let names = ["one".to_owned(), "two".to_owned()];
        let text = frame(&game, &turn, shots, &names);
        let lines: Vec<_> = text.lines().collect();

        assert_eq!(lines[0], "Turn 1/500");
        let map = &lines[2..34];
        assert!(map.iter().all(|line| line.len() == 66));
        // Tank A starts at (3, 3) facing east and has fired in that direction.
        assert_eq!(&map[3][7..11], "A> *");
        // Tank B starts at (28, 28) and has turned from west to south.
        assert_eq!(&map[28][57..59], "Bv");
        assert!(map.iter().any(|line| line.contains("##")));
        assert_eq!(
            lines[35..],
            [
                "A one  health 3  Fire",
                "B two  health 3  TurnLeft",
                "A> first",
                "A> second",
            ]
        );
    }
}
