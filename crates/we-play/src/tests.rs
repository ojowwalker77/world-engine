use super::*;
use we_world::life::people::mind;

fn config(days: u32) -> Config {
    Config {
        plant_years: 1,
        days,
        ..Config::new(5, vec![0.0; mind::WEIGHTS])
    }
}

#[test]
fn a_run_records_every_hour_and_the_landing() {
    let c = config(2);
    let valley = Valley::grow(c.seed, c.plant_years);
    let days = run(&c, &valley, &[]);
    assert_eq!(days.len(), 2);
    // The run's last hour has no step after it to close it.
    assert_eq!(days[0].spots.len(), 24 * c.people);
    assert!(days[1].spots.len() >= 23 * c.people);
    let landed = days[0]
        .events
        .iter()
        .find(|e| matches!(e.what, PeopleWhat::Landed { .. }))
        .expect("the landing is recorded");
    assert_eq!(landed.hour, 0);
    // Everyone starts at the landing spot, within a cell of it.
    let PeopleWhat::Landed { x_dm, y_dm, .. } = landed.what else {
        unreachable!()
    };
    let cell_dm = valley.cell_m * 10.0;
    for s in days[0].at(0) {
        assert!((s.x_dm as f32 - x_dm as f32).abs() <= cell_dm);
        assert!((s.y_dm as f32 - y_dm as f32).abs() <= cell_dm);
    }
}

#[test]
fn an_ask_lands_at_its_hour_and_is_replayed_the_same() {
    let c = config(1);
    let valley = Valley::grow(c.seed, c.plant_years);
    let (x, y) = (
        ((valley.landing % valley.n) as f32 * valley.cell_m * 10.0) as u16,
        ((valley.landing / valley.n) as f32 * valley.cell_m * 10.0) as u16,
    );
    let ask = AskSpot {
        kind: AskKind::Wood,
        x_dm: x,
        y_dm: y,
    };
    let asks = [Asked {
        d: 0,
        hour: 6,
        ask: Some(ask),
    }];
    let a = run(&c, &valley, &asks);
    let asked: Vec<_> = a[0]
        .events
        .iter()
        .filter(|e| matches!(e.what, PeopleWhat::Asked(_)))
        .collect();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].hour, 6);
    assert_eq!(a[0].asks, [Some(ask), None]);
    assert_eq!(run(&c, &valley, &asks), a);
}

#[test]
fn two_asks_call_two_crews_and_the_rest_go_on() {
    let c = config(1);
    let valley = Valley::grow(c.seed, c.plant_years);
    let (x, y) = (
        ((valley.landing % valley.n) as f32 * valley.cell_m * 10.0) as u16,
        ((valley.landing / valley.n) as f32 * valley.cell_m * 10.0) as u16,
    );
    let at = |kind| AskSpot {
        kind,
        x_dm: x,
        y_dm: y,
    };
    let asks = [
        Asked {
            d: 0,
            hour: 6,
            ask: Some(at(AskKind::Wood)),
        },
        Asked {
            d: 0,
            hour: 7,
            ask: Some(at(AskKind::Food)),
        },
    ];
    let a = run(&c, &valley, &asks);
    assert_eq!(
        a[0].asks,
        [Some(at(AskKind::Wood)), Some(at(AskKind::Food))]
    );
    let heard = |i| a[0].at(9).filter(|s| s.heard == Some(i)).count();
    let free = a[0].at(9).filter(|s| s.heard.is_none()).count();
    assert_eq!(heard(0), settlers::crew_size(settlers::Ask::Wood));
    assert_eq!(heard(1), settlers::crew_size(settlers::Ask::Food));
    assert_eq!(free, a[0].at(9).count() - heard(0) - heard(1));
    assert!(free > 0);
}

#[test]
fn a_session_runs_ahead_a_little_and_stops_when_dropped() {
    let session = Session::start(config(30));
    let mut got = Vec::new();
    let t = std::time::Instant::now();
    while got.len() < 5 && t.elapsed().as_secs() < 120 {
        match session.next_hour() {
            Some(h) => got.push(h),
            None => std::thread::sleep(std::time::Duration::from_millis(5)),
        }
    }
    assert_eq!(got.len(), 5);
    assert_eq!(
        got.iter().map(|h| h.hour).collect::<Vec<_>>(),
        vec![0, 1, 2, 3, 4]
    );
    // Dropping it must not wait for the 30 days to be lived.
    let t = std::time::Instant::now();
    drop(session);
    assert!(t.elapsed().as_secs() < 5);
}
