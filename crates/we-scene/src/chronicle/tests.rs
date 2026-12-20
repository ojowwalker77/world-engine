use super::*;
use crate::people::{PeopleEvent, PersonSpot};
use we_world::life::animals::{Doing, Spot};

const SEED: u64 = 7;
/// Where the boat lands, decimetres.
const SHORE: (u16, u16) = (2000, 2000);

/// Ages and sexes of a band of eleven: five men, four women, two children.
const BAND: [(bool, u8); 11] = [
    (false, 38),
    (true, 34),
    (false, 45),
    (true, 41),
    (false, 22),
    (true, 19),
    (false, 30),
    (true, 27),
    (false, 52),
    (false, 8),
    (true, 5),
];

fn spot(id: u32, hour: u8) -> PersonSpot {
    let (female, age) = BAND.get(id as usize).copied().unwrap_or((true, 0));
    PersonSpot {
        id,
        hour,
        x_dm: SHORE.0 + 20 * id as u16,
        y_dm: SHORE.1,
        to_x_dm: SHORE.0 + 20 * id as u16,
        to_y_dm: SHORE.1,
        task: Task::Rest,
        walking: false,
        running: false,
        female,
        age,
        wood: false,
        food: false,
        condition: 200,
        cold: false,
        lying: false,
        heard: None,
    }
}

/// A day of the band standing about the shore from `from` hour on.
fn people(ids: &[u32], from: u8) -> PeopleDay {
    let mut spots = Vec::new();
    for h in from..24 {
        for &id in ids {
            spots.push(spot(id, h));
        }
    }
    PeopleDay {
        spots,
        camp: vec![CampSpot {
            x_dm: SHORE.0,
            y_dm: SHORE.1,
            fire_hours: 0,
            roof: 0,
            boat: true,
            pile_kg: 0,
            store_kkcal: 0,
            sown: 0,
            crop: 0,
        }],
        asks: Default::default(),
        events: Vec::new(),
        alive: ids.len() as u32,
    }
}

fn all() -> Vec<u32> {
    (0..11).collect()
}

fn weather(day: u32, tenths_c: i32) -> Day {
    Day {
        day,
        month: day % 360 / 30,
        temperature: tenths_c,
        ..Default::default()
    }
}

fn ev(hour: u8, who: Option<u32>, what: PeopleWhat) -> PeopleEvent {
    PeopleEvent { hour, who, what }
}

/// A chronicle that has seen the band land on day 140 (about 21 May).
fn landed() -> (Chronicle, Vec<Line>) {
    let mut c = Chronicle::new(SEED);
    let mut p = people(&all(), 9);
    p.events.push(ev(
        9,
        None,
        PeopleWhat::Landed {
            x_dm: SHORE.0,
            y_dm: SHORE.1,
            people: 11,
        },
    ));
    let lines = c.push(&weather(140, 110), Some(&p));
    (c, lines)
}

#[test]
fn names_follow_sex_and_never_repeat() {
    let (c, _) = landed();
    let mut seen = BTreeSet::new();
    for (id, name) in c.names.all() {
        assert!(seen.insert(name), "{name} given twice");
        let female = BAND[id as usize].0;
        assert_eq!(WOMEN.contains(&name), female, "{name}");
        assert_eq!(MEN.contains(&name), !female, "{name}");
    }
    assert_eq!(seen.len(), 11);
    // The same seed names the same people the same way; another seed differently.
    let (again, _) = landed();
    assert!(c.names.all().eq(again.names.all()));
    let mut other = Names::new(SEED + 1);
    let differ = (0..11).filter(|&i| other.name(i, BAND[i as usize].0) != c.name(i).unwrap());
    assert!(differ.count() > 5);
    // Even forty of one sex get forty names.
    let mut n = Names::new(3);
    let given: BTreeSet<_> = (0..40).map(|i| n.name(i, true)).collect();
    assert_eq!(given.len(), 40);
}

#[test]
fn the_landing() {
    let (_, lines) = landed();
    assert_eq!(lines.len(), 1, "{lines:?}");
    let l = &lines[0];
    assert_eq!((l.day, l.hour, l.key, l.weight), (140, 9, "landed", 100));
    assert!(l.text.starts_with("Late in May"), "{}", l.text);
    assert!(l.text.contains("eleven"), "{}", l.text);
    assert!(
        l.text.ends_with("five men, four women and two children."),
        "{}",
        l.text
    );
}

#[test]
fn nothing_before_the_landing() {
    let mut c = Chronicle::new(SEED);
    let mut w = weather(130, -20);
    w.storm = true;
    assert!(c.push(&w, None).is_empty());
}

#[test]
fn a_quiet_day_gets_nothing() {
    let (mut c, _) = landed();
    for d in 141..146 {
        let lines = c.push(&weather(d, 120), Some(&people(&all(), 0)));
        assert!(lines.is_empty(), "day {d}: {lines:?}");
    }
}

#[test]
fn a_death_is_named_with_its_cause() {
    let (mut c, _) = landed();
    let mut p = people(&all(), 0);
    p.events.push(ev(3, Some(8), PeopleWhat::Died(Death::Cold)));
    p.alive = 10;
    let lines = c.push(&weather(141, 20), Some(&p));
    assert_eq!(lines.len(), 1, "{lines:?}");
    let l = &lines[0];
    let name = c.name(8).unwrap();
    assert_eq!((l.key, l.hour, l.weight), ("died", 3, 100));
    assert!(l.text.contains(name), "{}", l.text);
    assert!(l.text.contains("cold"), "{}", l.text);

    // A child is named as one, and two deaths are told in one line.
    let mut p = people(&all(), 0);
    p.events.push(ev(2, Some(9), PeopleWhat::Died(Death::Sick)));
    p.events
        .push(ev(5, Some(10), PeopleWhat::Died(Death::Sick)));
    let lines = c.push(&weather(142, 20), Some(&p));
    assert_eq!(lines.len(), 1, "{lines:?}");
    let t = &lines[0].text;
    assert!(t.starts_with("Two died of a sickness: the boy "), "{t}");
    assert!(t.contains(c.name(10).unwrap()), "{t}");
}

#[test]
fn a_cold_night_is_one_line() {
    let (mut c, _) = landed();
    let mut p = people(&all(), 0);
    for id in [0, 3, 5, 9] {
        p.events.push(ev(2, Some(id), PeopleWhat::Cold));
    }
    let lines = c.push(&weather(141, 10), Some(&p));
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0].key, "cold");
    assert!(lines[0].text.starts_with("Four"), "{}", lines[0].text);
    assert!(lines[0].text.contains("in the night"), "{}", lines[0].text);

    // With the fire out in the night, the cold is told with it. The next nights the same
    // four cold are not told again; more are.
    let mut c2 = c.clone();
    p.events.push(ev(1, None, PeopleWhat::FireOut));
    let lines = c2.push(&weather(142, 10), Some(&p));
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0].key, "fire out");
    assert!(
        lines[0].text.contains("Four lay cold till morning."),
        "{}",
        lines[0].text
    );
    p.events.retain(|e| e.what == PeopleWhat::Cold);
    assert!(c.push(&weather(142, 10), Some(&p)).is_empty());
    p.events.push(ev(4, Some(7), PeopleWhat::Cold));
    let lines = c.push(&weather(143, 10), Some(&p));
    assert!(lines[0].text.starts_with("Five"), "{lines:?}");
}

#[test]
fn an_ask_taken_up() {
    let (mut c, _) = landed();
    let ask = AskSpot {
        kind: AskKind::Wood,
        x_dm: SHORE.0 + 200,
        y_dm: SHORE.1,
    };
    let mut p = people(&all(), 0);
    p.events.push(ev(8, None, PeopleWhat::Asked(Some(ask))));
    // From hour 11 seven of the nine grown people carry wood to it.
    for s in p.spots.iter_mut().filter(|s| s.hour >= 11 && s.id < 7) {
        s.wood = true;
        s.to_x_dm = ask.x_dm;
        s.to_y_dm = ask.y_dm;
    }
    let lines = c.push(&weather(141, 120), Some(&p));
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!((lines[0].key, lines[0].hour), ("asked", 8));
    assert!(
        lines[0].text.contains("bring wood by the boat"),
        "{}",
        lines[0].text
    );
    assert_eq!((lines[1].key, lines[1].hour), ("ask taken", 11));
    // Once taken up, nothing more is said of it.
    p.events.clear();
    assert!(c.push(&weather(142, 120), Some(&p)).is_empty());
}

#[test]
fn an_ask_let_lie() {
    let (mut c, _) = landed();
    let ask = AskSpot {
        kind: AskKind::Sow,
        x_dm: SHORE.0 + 4000,
        y_dm: SHORE.1,
    };
    let mut p = people(&all(), 0);
    p.events.push(ev(8, None, PeopleWhat::Asked(Some(ask))));
    let lines = c.push(&weather(141, 120), Some(&p));
    assert_eq!(lines.len(), 1);
    assert!(
        lines[0].text.contains("a little way from the camp"),
        "{}",
        lines[0].text
    );
    let lines = c.push(&weather(142, 120), Some(&people(&all(), 0)));
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!((lines[0].key, lines[0].hour), ("ask lies", 8));
    assert!(
        c.push(&weather(143, 120), Some(&people(&all(), 0)))
            .is_empty()
    );
}

#[test]
fn at_most_three_lines_and_the_weightiest_kept() {
    let (mut c, _) = landed();
    let mut p = people(&all(), 0);
    p.events.extend([
        ev(4, Some(1), PeopleWhat::Born { child: 11 }),
        ev(6, None, PeopleWhat::FireLit),
        ev(9, None, PeopleWhat::Sowed),
        ev(12, None, PeopleWhat::StoreEmpty),
        ev(15, None, PeopleWhat::RoofDone),
        ev(16, Some(2), PeopleWhat::FellIll),
        ev(20, Some(8), PeopleWhat::Died(Death::Age)),
    ]);
    p.spots.push(spot(11, 5));
    let mut w = weather(141, 30);
    w.storm = true;
    let lines = c.push(&w, Some(&p));
    assert_eq!(lines.len(), MOST_PER_DAY, "{lines:?}");
    let keys: Vec<_> = lines.iter().map(|l| l.key).collect();
    assert_eq!(keys, ["born", "fire", "died"]);
    assert!(lines.windows(2).all(|w| w[0].hour <= w[1].hour));
    let mother = c.name(1).unwrap();
    assert!(lines[0].text.contains(mother), "{}", lines[0].text);
    assert!(
        lines[0].text.contains(c.name(11).unwrap()),
        "{}",
        lines[0].text
    );
}

#[test]
fn weather_firsts_and_wolves() {
    let (mut c, _) = landed();
    // A frost in autumn is told once; snow once; a storm each time it begins.
    let mut lines = Vec::new();
    for (d, t) in [(270, 10), (271, -10), (272, -20)] {
        lines.extend(c.push(&weather(d, t), Some(&people(&all(), 0))));
    }
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!((lines[0].day, lines[0].key), (271, "frost"));
    let mut w = weather(280, -30);
    w.snow = crate::Rle::encode(&[0, 3, 3]);
    w.storm = true;
    w.wind_from = 7;
    let lines = c.push(&w, Some(&people(&all(), 0)));
    let keys: Vec<_> = lines.iter().map(|l| l.key).collect();
    assert_eq!(keys, ["storm", "snow"]);
    assert!(
        lines[0].text.contains("the north-west"),
        "{}",
        lines[0].text
    );

    // Two wolves within forty metres of the band at hour 22.
    let mut w = weather(290, -40);
    for id in [500, 501] {
        w.animals.push(Spot {
            id,
            group: 1,
            x_dm: SHORE.0 + 300,
            y_dm: SHORE.1 + 100,
            species: Species::Wolf,
            doing: Doing::Walking,
            hour: 22,
            size: 255,
            condition: 200,
            female: false,
            carrying: false,
        });
    }
    let lines = c.push(&w, Some(&people(&all(), 0)));
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!((lines[0].key, lines[0].hour), ("wolves", 22));
    assert!(lines[0].text.contains("wo wolves") || lines[0].text.contains("two of them"));
    // Not told again for some days.
    w.day = 291;
    assert!(c.push(&w, Some(&people(&all(), 0))).is_empty());
}

#[test]
fn words() {
    assert_eq!(number(0), "no");
    assert_eq!(number(11), "eleven");
    assert_eq!(number(40), "forty");
    assert_eq!(number(23), "twenty-three");
    assert_eq!(date(140), "21 May");
    assert_eq!(date(360), "1 January");
    assert_eq!(season(140), "late spring");
    assert_eq!(when(2), "in the night");
}

#[test]
fn the_same_world_reads_the_same() {
    let run = |seed| {
        let mut c = Chronicle::new(seed);
        let mut out = Vec::new();
        for (w, p) in sample_week() {
            out.extend(c.push(&w, Some(&p)));
        }
        out
    };
    assert_eq!(run(SEED), run(SEED));
    assert_ne!(run(SEED), run(SEED + 1));
}

/// A made-up first week, to read the voice by.
fn sample_week() -> Vec<(Day, PeopleDay)> {
    let ids = all();
    let mut days = Vec::new();

    // 21 May: they land in the morning.
    let mut p = people(&ids, 9);
    p.events.push(ev(
        9,
        None,
        PeopleWhat::Landed {
            x_dm: SHORE.0,
            y_dm: SHORE.1,
            people: 11,
        },
    ));
    p.events.push(ev(19, Some(2), PeopleWhat::FireLit));
    days.push((weather(140, 92), p));

    // 22 May: a roof by the boat is asked for; by the afternoon most are hauling wood.
    let ask = AskSpot {
        kind: AskKind::Build,
        x_dm: SHORE.0 + 200,
        y_dm: SHORE.1 + 100,
    };
    let mut p = people(&ids, 0);
    p.events.push(ev(7, None, PeopleWhat::Asked(Some(ask))));
    for s in p.spots.iter_mut().filter(|s| s.hour >= 14 && s.id < 8) {
        s.task = Task::Gather;
    }
    days.push((weather(141, 104), p));

    // 23 May: quiet.
    days.push((weather(142, 118), people(&ids, 0)));

    // 24 May: a cold wet night; the fire goes out and four lie cold. A moose by the water.
    let mut p = people(&ids, 0);
    p.events.push(ev(1, None, PeopleWhat::FireOut));
    for id in [3, 6, 9, 10] {
        p.events.push(ev(3, Some(id), PeopleWhat::Cold));
    }
    let mut w = weather(143, 28);
    w.storm = true;
    w.wind_from = 0;
    w.animals.push(Spot {
        id: 900,
        group: 9,
        x_dm: SHORE.0 + 250,
        y_dm: SHORE.1 - 150,
        species: Species::Moose,
        doing: Doing::Drinking,
        hour: 5,
        size: 255,
        condition: 180,
        female: true,
        carrying: false,
    });
    days.push((w, p));

    // 25 May: the roof is done; the old man falls ill.
    let mut p = people(&ids, 0);
    p.events.push(ev(16, None, PeopleWhat::RoofDone));
    p.events.push(ev(20, Some(8), PeopleWhat::FellIll));
    days.push((weather(144, 96), p));

    // 26 May: quiet.
    days.push((weather(145, 110), people(&ids, 0)));

    // 27 May: the old man dies; the first berries are picked.
    let rest: Vec<u32> = ids.iter().copied().filter(|&i| i != 8).collect();
    let mut p = people(&rest, 0);
    p.events.push(ev(4, Some(8), PeopleWhat::Died(Death::Sick)));
    for s in p
        .spots
        .iter_mut()
        .filter(|s| s.hour == 15 && (s.id == 5 || s.id == 10))
    {
        s.task = Task::Pick;
    }
    days.push((weather(146, 130), p));
    days
}

/// The sample week as text. `cargo test -p we-scene sample -- --nocapture` prints it.
#[test]
fn sample() {
    let mut c = Chronicle::new(SEED);
    let mut text = String::new();
    let mut lines = 0;
    for (w, p) in sample_week() {
        let new = c.push(&w, Some(&p));
        if new.is_empty() {
            continue;
        }
        text.push_str(&format!("{}\n", date(w.day)));
        for l in &new {
            text.push_str(&format!("    {}\n", l.text));
        }
        lines += new.len();
    }
    println!("{text}");
    assert!((8..=16).contains(&lines), "{text}");
}
