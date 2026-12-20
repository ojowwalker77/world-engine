//! A small pixel font, written out here as rows of dots: no font files. Each glyph sits in a box
//! 5 dots wide and 9 tall: capitals and digits fill the top 7 rows, small letters stand 5 rows
//! high on the same line, and tails (g, j, p, q, y, commas) hang into the last 2 rows. Letters
//! are as wide as their dots, with one dot between them, so `i` and `l` stay narrow.

use std::sync::OnceLock;

/// Rows in a glyph box.
pub const ROWS: usize = 9;
/// Dots from one line of text to the next.
pub const LINE: i32 = 12;
/// Dots between words.
const SPACE: i32 = 3;

/// Glyphs as rows of `#` (dot) and `.` (none), top row first, rows split by spaces. Rows left
/// out at the bottom are empty.
const GLYPHS: &[(char, &str)] = &[
    ('A', ".###. #...# #...# ##### #...# #...# #...#"),
    ('B', "####. #...# #...# ####. #...# #...# ####."),
    ('C', ".###. #...# #.... #.... #.... #...# .###."),
    ('D', "####. #...# #...# #...# #...# #...# ####."),
    ('E', "##### #.... #.... ####. #.... #.... #####"),
    ('F', "##### #.... #.... ####. #.... #.... #...."),
    ('G', ".###. #...# #.... #.### #...# #...# .####"),
    ('H', "#...# #...# #...# ##### #...# #...# #...#"),
    ('I', "### .#. .#. .#. .#. .#. ###"),
    ('J', "..### ...#. ...#. ...#. ...#. #..#. .##.."),
    ('K', "#...# #..#. #.#.. ##... #.#.. #..#. #...#"),
    ('L', "#.... #.... #.... #.... #.... #.... #####"),
    ('M', "#...# ##.## #.#.# #.#.# #...# #...# #...#"),
    ('N', "#...# ##..# #.#.# #..## #...# #...# #...#"),
    ('O', ".###. #...# #...# #...# #...# #...# .###."),
    ('P', "####. #...# #...# ####. #.... #.... #...."),
    ('Q', ".###. #...# #...# #...# #.#.# #..#. .##.#"),
    ('R', "####. #...# #...# ####. #.#.. #..#. #...#"),
    ('S', ".###. #...# #.... .###. ....# #...# .###."),
    ('T', "##### ..#.. ..#.. ..#.. ..#.. ..#.. ..#.."),
    ('U', "#...# #...# #...# #...# #...# #...# .###."),
    ('V', "#...# #...# #...# #...# #...# .#.#. ..#.."),
    ('W', "#...# #...# #...# #.#.# #.#.# ##.## #...#"),
    ('X', "#...# #...# .#.#. ..#.. .#.#. #...# #...#"),
    ('Y', "#...# #...# .#.#. ..#.. ..#.. ..#.. ..#.."),
    ('Z', "##### ....# ...#. ..#.. .#... #.... #####"),
    ('a', "..... ..... .###. ....# .#### #...# .####"),
    ('b', "#.... #.... ####. #...# #...# #...# ####."),
    ('c', "..... ..... .###. #.... #.... #...# .###."),
    ('d', "....# ....# .#### #...# #...# #...# .####"),
    ('e', "..... ..... .###. #...# ##### #.... .###."),
    ('f', "..##. .#..# .#... ###.. .#... .#... .#..."),
    ('g', "..... ..... .#### #...# #...# #...# .#### ....# .###."),
    ('h', "#.... #.... #.##. ##..# #...# #...# #...#"),
    ('i', ".#. ... ##. .#. .#. .#. ###"),
    ('j', "...# .... ..## ...# ...# ...# ...# #..# .##."),
    ('k', "#.... #.... #..#. #.#.. ##... #.#.. #..#."),
    ('l', "##. .#. .#. .#. .#. .#. ###"),
    ('m', "..... ..... ##.#. #.#.# #.#.# #.#.# #...#"),
    ('n', "..... ..... #.##. ##..# #...# #...# #...#"),
    ('o', "..... ..... .###. #...# #...# #...# .###."),
    ('p', "..... ..... ####. #...# #...# #...# ####. #.... #...."),
    ('q', "..... ..... .#### #...# #...# #...# .#### ....# ....#"),
    ('r', "..... ..... #.##. ##..# #.... #.... #...."),
    ('s', "..... ..... .#### #.... .###. ....# ####."),
    ('t', ".#... .#... ###.. .#... .#... .#..# ..##."),
    ('u', "..... ..... #...# #...# #...# #..## .##.#"),
    ('v', "..... ..... #...# #...# #...# .#.#. ..#.."),
    ('w', "..... ..... #...# #...# #.#.# #.#.# .#.#."),
    ('x', "..... ..... #...# .#.#. ..#.. .#.#. #...#"),
    ('y', "..... ..... #...# #...# #...# #...# .#### ....# .###."),
    ('z', "..... ..... ##### ...#. ..#.. .#... #####"),
    ('0', ".###. #...# #..## #.#.# ##..# #...# .###."),
    ('1', "..#.. .##.. ..#.. ..#.. ..#.. ..#.. .###."),
    ('2', ".###. #...# ....# ...#. ..#.. .#... #####"),
    ('3', "##### ...#. ..#.. ...#. ....# #...# .###."),
    ('4', "...#. ..##. .#.#. #..#. ##### ...#. ...#."),
    ('5', "##### #.... ####. ....# ....# #...# .###."),
    ('6', "..##. .#... #.... ####. #...# #...# .###."),
    ('7', "##### ....# ...#. ..#.. .#... .#... .#..."),
    ('8', ".###. #...# #...# .###. #...# #...# .###."),
    ('9', ".###. #...# #...# .#### ....# ...#. .##.."),
    ('.', ". . . . . . #"),
    (',', ".. .. .. .. .. .# .# #."),
    (':', ". . . # . . #"),
    (';', ".. .. .. .# .. .. .# #."),
    ('!', "# # # # # . #"),
    ('?', ".###. #...# ....# ...#. ..#.. ..... ..#.."),
    ('\'', "# # #"),
    ('"', "#.# #.# #.#"),
    ('-', "... ... ... ... ###"),
    ('+', "... ... ... .#. ### .#."),
    ('=', "#### .... #### .... ...."),
    ('(', "..# .#. #.. #.. #.. #.. #.. .#. ..#"),
    (')', "#.. .#. ..# ..# ..# ..# ..# .#. #.."),
    ('/', "....# ...#. ...#. ..#.. .#... .#... #...."),
    ('%', "##..# ##.#. ...#. ..#.. .#... .#.## #..##"),
    ('&', ".##.. #..#. #.#.. .#... #.#.# #..#. .##.#"),
    ('·', ". . . . #"),
    ('°', ".#. #.# .#."),
    ('—', "...... ...... ...... ...... ######"),
];

/// One glyph: a bit per dot, bit 0 the leftmost, and how many dots wide it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glyph {
    pub rows: [u8; ROWS],
    pub width: u8,
}

impl Glyph {
    pub fn dot(&self, x: usize, y: usize) -> bool {
        y < ROWS && x < 8 && self.rows[y] >> x & 1 == 1
    }
}

fn parse(rows: &str) -> Glyph {
    let mut g = Glyph {
        rows: [0; ROWS],
        width: 0,
    };
    for (y, row) in rows.split(' ').enumerate().take(ROWS) {
        g.width = g.width.max(row.len() as u8);
        for (x, c) in row.bytes().enumerate() {
            if c == b'#' {
                g.rows[y] |= 1 << x;
            }
        }
    }
    g
}

fn table() -> &'static [(char, Glyph)] {
    static TABLE: OnceLock<Vec<(char, Glyph)>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut t: Vec<_> = GLYPHS.iter().map(|&(c, rows)| (c, parse(rows))).collect();
        t.sort_by_key(|(c, _)| *c);
        t
    })
}

/// The glyph for a letter; letters the font lacks come out as a question mark, and a space as
/// nothing.
pub fn glyph(c: char) -> Option<Glyph> {
    if c == ' ' {
        return None;
    }
    let t = table();
    let find = |c: char| t.binary_search_by_key(&c, |(k, _)| *k).ok().map(|i| t[i].1);
    find(c).or_else(|| find('?'))
}

/// How far the pen moves past a letter, in dots.
pub fn advance(c: char) -> i32 {
    match glyph(c) {
        None => SPACE,
        Some(g) => g.width as i32 + 1,
    }
}

/// The width of a line of text, in dots (without the gap after its last letter).
pub fn width(text: &str) -> i32 {
    let w: i32 = text.chars().map(advance).sum();
    if text.is_empty() { 0 } else { w - 1 }
}

/// Break text into lines no wider than `max` dots, between words.
pub fn wrap(text: &str, max: i32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let tried = if line.is_empty() {
            word.to_string()
        } else {
            format!("{line} {word}")
        };
        if width(&tried) <= max || line.is_empty() {
            line = tried;
        } else {
            lines.push(std::mem::replace(&mut line, word.to_string()));
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glyph_is_well_formed() {
        for &(c, rows) in GLYPHS {
            let parts: Vec<&str> = rows.split(' ').collect();
            assert!(parts.len() <= ROWS, "{c:?} has too many rows");
            let w = parts[0].len();
            assert!((1..=6).contains(&w), "{c:?} is {w} wide");
            for p in &parts {
                assert_eq!(p.len(), w, "{c:?} has uneven rows");
                assert!(p.bytes().all(|b| b == b'#' || b == b'.'), "{c:?}");
            }
            assert!(parse(rows).rows.iter().any(|&r| r != 0), "{c:?} is empty");
        }
        let mut seen: Vec<char> = GLYPHS.iter().map(|g| g.0).collect();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), GLYPHS.len(), "a letter is written twice");
    }

    #[test]
    fn every_plain_letter_and_digit_is_there() {
        for c in ('a'..='z').chain('A'..='Z').chain('0'..='9') {
            assert!(GLYPHS.iter().any(|g| g.0 == c), "{c} is missing");
        }
        assert_eq!(glyph('~'), glyph('?'));
        assert_eq!(glyph(' '), None);
    }

    #[test]
    fn small_letters_sit_on_the_line_and_tails_hang_below() {
        // Nothing but tails reaches the last two rows.
        for c in ('a'..='z').chain('A'..='Z') {
            let g = glyph(c).unwrap();
            let tail = g.rows[7] | g.rows[8] != 0;
            assert_eq!(tail, "gjpqy".contains(c), "{c}");
        }
    }

    #[test]
    fn wrapping_keeps_lines_inside_the_width() {
        let text = "The band came ashore below the birches and made a fire out of the wind.";
        let lines = wrap(text, 120);
        assert!(lines.len() > 1);
        assert!(lines.iter().all(|l| width(l) <= 120));
        assert_eq!(lines.join(" "), text);
        assert_eq!(width("il"), 3 + 1 + 3);
    }
}
