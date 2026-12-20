//! Small pieces of plain English the chronicle is built from: numbers, dates, times of day,
//! lists of names, and a fixed choice between phrasings.

use we_world::weather::{DAYS_PER_MONTH, DAYS_PER_YEAR};

/// A well-mixed 64-bit hash of a number (splitmix64's finaliser).
pub fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// One of several phrasings, chosen by the seed, the day and what the line is about, so a
/// world always says the same thing the same way and different days read differently.
pub fn pick<'a>(seed: u64, day: u32, key: &str, options: &[&'a str]) -> &'a str {
    let k = key.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100_0000_01b3)
    });
    let i = mix(seed ^ mix(day as u64) ^ k) % options.len() as u64;
    options[i as usize]
}

const ONES: [&str; 20] = [
    "no",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const TENS: [&str; 10] = [
    "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

/// A number in words, up to ninety-nine; past that in figures.
pub fn number(n: u32) -> String {
    match n {
        0..20 => ONES[n as usize].to_string(),
        20..100 if n.is_multiple_of(10) => TENS[(n / 10) as usize].to_string(),
        20..100 => format!("{}-{}", TENS[(n / 10) as usize], ONES[(n % 10) as usize]),
        _ => n.to_string(),
    }
}

pub const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// Day of the year, 0..360.
pub fn day_of_year(day: u32) -> u32 {
    day % DAYS_PER_YEAR
}

/// Month of a day, 0 = January.
pub fn month(day: u32) -> usize {
    (day_of_year(day) / DAYS_PER_MONTH) as usize
}

/// The date as a farm book would write it: "21 May".
pub fn date(day: u32) -> String {
    format!("{} {}", day % DAYS_PER_MONTH + 1, MONTHS[month(day)])
}

/// "Early in May", "In the middle of May", "Late in May".
pub fn part_of_month(day: u32) -> String {
    let d = day % DAYS_PER_MONTH;
    let m = MONTHS[month(day)];
    match d {
        0..10 => format!("Early in {m}"),
        10..20 => format!("In the middle of {m}"),
        _ => format!("Late in {m}"),
    }
}

/// The time of year in a northern land.
pub fn season(day: u32) -> &'static str {
    [
        "midwinter",
        "late winter",
        "early spring",
        "spring",
        "late spring",
        "early summer",
        "high summer",
        "late summer",
        "early autumn",
        "autumn",
        "late autumn",
        "early winter",
    ][month(day)]
}

/// The time of day an hour falls in: "in the night", "in the morning", "at midday", "in the
/// afternoon", "in the evening".
pub fn when(hour: u8) -> &'static str {
    match hour {
        5..=10 => "in the morning",
        11..=13 => "at midday",
        14..=17 => "in the afternoon",
        18..=21 => "in the evening",
        _ => "in the night",
    }
}

/// "Ulf", "Ulf and Thora", "Ulf, Thora and Gro".
pub fn list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [a] => a.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The wind's quarter, from 0 = north round through east.
pub fn quarter(from: u8) -> &'static str {
    [
        "the north",
        "the north-east",
        "the east",
        "the south-east",
        "the south",
        "the south-west",
        "the west",
        "the north-west",
    ][(from % 8) as usize]
}

/// The same text with its first letter a capital.
pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}
