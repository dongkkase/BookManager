//! Keep the native comparison traceable to the frozen redesign inventory.
use std::collections::BTreeSet;

const COMPARISON: &str = include_str!("../plans/native/README.checks.md");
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
