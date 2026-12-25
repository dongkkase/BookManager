//! Keep the native comparison traceable to the frozen redesign inventory.
use std::collections::BTreeSet;

const COMPARISON: &str = include_str!("../plans/native/README.checks.md");
const OVERVIEW: &str = include_str!("../plans/native/README.md");
const SCREENS: &str = include_str!("../plans/native/README.screens.md");
const LEGACY: &str = include_str!("../backup/legacy2/plans/phase-5-12/README.checks.md");
const ROUTES: &str = include_str!("../backup/legacy2/plans/phase-5-12/README.screens.md");

fn ids(table: &str, first_status: usize) -> BTreeSet<&str> {
    let mut keys = BTreeSet::new();
    for row in table.lines().filter_map(|line| line.strip_prefix("| <a id=\"")) {
        let (id, fields) = row.split_once('"').unwrap();
        assert!(keys.insert(id), "duplicate: {id}");
        for column in fields.split('|').skip(first_status).take(2) {
            assert!(matches!(column.trim(), "지원" | "부분" | "없음"), "{id} {column}");
        }
    }
    keys
}

#[test]
fn compare_every_condition_and_route_once_and_cross_reference_both_directions() {
    let current = ids(COMPARISON, 4);
    let screens = ids(SCREENS, 3);
    let original = LEGACY.lines().filter_map(|line| line.strip_prefix("| ["))
        .map(|row| row.split_once(' ').unwrap().0.to_ascii_lowercase())
        .collect::<BTreeSet<_>>();
    let before: BTreeSet<_> = ROUTES.lines()
        .filter_map(|line| line.strip_prefix("| <a id=\""))
        .map(|row| row.split_once('"').unwrap().0).collect();
    assert_eq!(original.len(), 373);
    assert_eq!(screens.len(), 143);
    assert_eq!(current, original.iter().map(String::as_str).collect());
    assert_eq!(screens, before);
    for (table, prefix, targets) in [
        (COMPARISON, "(README.screens.md#", &screens),
        (SCREENS, "(README.checks.md#", &current),
    ] {
        for link in table.split(prefix).skip(1) {
            let id = link.split_once(')').unwrap().0;
            assert!(targets.contains(id), "unknown: {id}");
        }
    }
}

fn totals(table: &str, section: &str, current: usize) -> [usize; 5] {
    let prefix = format!("| <a id=\"{section}");
    let mut counts = [0; 5];
    for row in table.lines().filter(|row| row.starts_with(&prefix)) {
        let fields = row.split('|').map(str::trim).collect::<Vec<_>>();
        counts[0] += usize::from(fields[current - 1] == "없음");
        match fields[current] {
            "지원" => counts[1] += 1,
            "부분" => counts[2] += 1,
            "없음" => counts[3] += 1,
            other => panic!("unknown status: {other}"),
        }
        counts[4] += 1;
    }
    assert!(counts[4] > 0, "empty section: {section}");
    counts
}

#[test]
fn overview_matches_the_individual_features_and_screens() {
    let features = totals(COMPARISON, "", 6);
    let screens = totals(SCREENS, "", 5);
    let mut grouped = 0;
    let mut sections = BTreeSet::new();
    for line in OVERVIEW.lines().filter(|row| row.starts_with("| [")) {
        let Some((_, anchor)) = line.split_once("](README.checks.md#") else { continue };
        let section = anchor.split_once(')').unwrap().0;
        assert!(sections.insert(section));
        let expected = totals(COMPARISON, &format!("{section}-"), 6);
        let actual = line.split('|').skip(2).take(5)
            .map(|n| n.trim().parse::<usize>().unwrap()).collect::<Vec<_>>();
        assert_eq!(actual, expected, "{section}");
        grouped += expected[4];
    }
    assert_eq!(grouped, features[4]);
    let cells = features.map(|n| format!("**{n}**")).join(" | ");
    assert!(OVERVIEW.contains(&format!("| **전체** | {cells} |")));
    for (name, [_, supported, partial, missing, _]) in [("기능", features), ("화면", screens)] {
        let summary = format!("이번 반영 후 지원 {supported} · 부분 {partial} · 없음 {missing}");
        let start = format!("- {name}은 처음에");
        assert!(OVERVIEW.lines().any(|line| line.starts_with(&start) && line.contains(&summary)), "{name}");
    }
}
