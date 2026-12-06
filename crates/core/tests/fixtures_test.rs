use radial_core::naming::{GameIdentityGate, NameCleaner, NameNormalizer};
use radial_core::parsing::VdfParser;
use radial_core::wheel::{SpinPlanner, WheelGeometry};
use serde::Deserialize;
use std::path::PathBuf;

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("tests")
        .join("fixtures")
        .join(name)
}

#[derive(Deserialize)]
struct NamingFixture {
    clean: Vec<StrPair>,
    #[serde(rename = "genericExe")]
    generic_exe: Vec<ExeCase>,
    normalize: Vec<StrPair>,
    #[serde(rename = "sameGame")]
    same_game: Vec<SameGameCase>,
    placeholder: Vec<PlaceholderCase>,
    #[serde(rename = "cleanDisplay")]
    clean_display: Vec<StrPair>,
    similarity: Vec<SimilarityCase>,
    #[serde(rename = "dropNotAGame")]
    drop_not_a_game: Vec<DropCase>,
}

#[derive(Deserialize)]
struct StrPair {
    input: String,
    expected: String,
}

#[derive(Deserialize)]
struct ExeCase {
    exe: String,
    expected: bool,
}

#[derive(Deserialize)]
struct SameGameCase {
    a: String,
    b: String,
    expected: bool,
}

#[derive(Deserialize)]
struct PlaceholderCase {
    name: Option<String>,
    #[serde(rename = "appId")]
    app_id: Option<String>,
    expected: bool,
}

#[derive(Deserialize)]
struct SimilarityCase {
    source: String,
    target: String,
    expected: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DropCase {
    is_manual: bool,
    has_manual_override: bool,
    steam_not_found: bool,
    igdb_not_found: bool,
    expected: bool,
}

#[test]
fn naming_fixture_matches_rust() {
    let raw = std::fs::read_to_string(fixture_path("naming.json")).unwrap();
    let fx: NamingFixture = serde_json::from_str(&raw).unwrap();

    for c in fx.clean {
        assert_eq!(
            NameCleaner::clean(&c.input).to_lowercase(),
            c.expected.to_lowercase(),
            "clean({})",
            c.input
        );
    }
    for g in fx.generic_exe {
        assert_eq!(
            NameCleaner::is_generic_exe_name(&g.exe),
            g.expected,
            "is_generic_exe_name({})",
            g.exe
        );
    }
    for n in fx.normalize {
        assert_eq!(
            NameNormalizer::normalize(&n.input),
            n.expected,
            "normalize({})",
            n.input
        );
    }
    for s in fx.same_game {
        assert_eq!(
            NameNormalizer::are_same_game(&s.a, &s.b),
            s.expected,
            "are_same_game({}, {})",
            s.a,
            s.b
        );
    }
    for p in fx.placeholder {
        assert_eq!(
            GameIdentityGate::is_placeholder_title(p.name.as_deref(), p.app_id.as_deref()),
            p.expected
        );
    }
    for c in fx.clean_display {
        assert_eq!(NameNormalizer::clean_display(&c.input), c.expected);
    }
    for c in fx.similarity {
        assert!(
            (NameCleaner::levenshtein_similarity(&c.source, &c.target) - c.expected).abs() < 1e-6
        );
    }
    for c in fx.drop_not_a_game {
        assert_eq!(
            GameIdentityGate::should_drop_as_not_a_game(
                c.is_manual,
                c.has_manual_override,
                c.steam_not_found,
                c.igdb_not_found
            ),
            c.expected
        );
    }
}

#[derive(Deserialize)]
struct ParsingFixture {
    cases: Vec<VdfCase>,
}

#[derive(Deserialize)]
struct VdfCase {
    name: String,
    vdf: String,
    path: Vec<String>,
    expected: String,
}

#[test]
fn parsing_fixture_matches_rust() {
    let raw = std::fs::read_to_string(fixture_path("parsing.json")).unwrap();
    let fx: ParsingFixture = serde_json::from_str(&raw).unwrap();
    for c in fx.cases {
        let root = VdfParser::parse(&c.vdf);
        let mut cur = &root;
        for seg in &c.path[..c.path.len() - 1] {
            cur = cur
                .get_section(seg)
                .unwrap_or_else(|| panic!("{}: missing {seg}", c.name));
        }
        assert_eq!(
            cur.get_str(&c.path[c.path.len() - 1]),
            Some(c.expected.as_str()),
            "{}",
            c.name
        );
    }
}

#[derive(Deserialize)]
struct WheelFixture {
    #[serde(rename = "sliceCenterAngles")]
    slice_center_angles: Vec<AngleCase>,
    #[serde(rename = "fanSpans")]
    fan_spans: Vec<FanCase>,
    #[serde(rename = "hitTests")]
    hit_tests: Vec<HitCase>,
    #[serde(rename = "franchiseHits")]
    franchise_hits: Vec<FranchiseHitCase>,
    #[serde(rename = "spinPlans")]
    spin_plans: Vec<SpinCase>,
}

#[derive(Deserialize)]
struct AngleCase {
    index: i32,
    count: i32,
    expected: f64,
}

#[derive(Deserialize)]
struct FanCase {
    #[serde(rename = "childCount")]
    child_count: i32,
    expected: f64,
}

#[derive(Deserialize)]
struct HitCase {
    px: f64,
    py: f64,
    cx: f64,
    cy: f64,
    count: i32,
    #[serde(rename = "deadZone")]
    dead_zone: f64,
    #[serde(rename = "outerRadius")]
    outer_radius: f64,
    expected: i32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FranchiseHitCase {
    name: String,
    count: i32,
    counts: Vec<i32>,
    cx: f64,
    cy: f64,
    outer_radius: f64,
    angle_degrees: f64,
    distance: f64,
    expected_parent: i32,
    expected_child: i32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SpinCase {
    slice_count: usize,
    duration_seconds: f64,
    expected_target: usize,
    expected_steps: usize,
}

#[test]
fn wheel_fixture_matches_rust() {
    let raw = std::fs::read_to_string(fixture_path("wheel.json")).unwrap();
    let fx: WheelFixture = serde_json::from_str(&raw).unwrap();
    for a in fx.slice_center_angles {
        let actual = WheelGeometry::slice_center_angle(a.index, a.count);
        assert!((actual - a.expected).abs() < 1e-5);
    }
    for f in fx.fan_spans {
        let actual = WheelGeometry::fan_span(f.child_count);
        assert!((actual - f.expected).abs() < 1e-5);
    }
    for h in fx.hit_tests {
        let actual =
            WheelGeometry::hit_test(h.px, h.py, h.cx, h.cy, h.count, h.dead_zone, h.outer_radius);
        assert_eq!(actual, h.expected);
    }
    for h in fx.franchise_hits {
        let angle = h.angle_degrees.to_radians();
        let px = h.cx + h.distance * angle.cos();
        let py = h.cy + h.distance * angle.sin();
        let actual = WheelGeometry::try_franchise_hit(
            px,
            py,
            h.cx,
            h.cy,
            h.count,
            &h.counts,
            h.outer_radius,
        );
        let expected = (h.expected_parent >= 0).then_some((h.expected_parent, h.expected_child));
        assert_eq!(actual, expected, "{}", h.name);
    }

    for c in fx.spin_plans {
        let plan = SpinPlanner::plan_spin(c.slice_count, c.expected_target, c.duration_seconds);
        assert_eq!(plan.target_slice, c.expected_target);
        assert_eq!(plan.steps.len(), c.expected_steps);
        if plan.steps.is_empty() {
            assert_eq!(plan.total_duration_seconds, 0.0);
            continue;
        }
        assert_eq!(plan.steps.last().unwrap().slice_index, c.expected_target);
        assert!((plan.total_duration_seconds - c.duration_seconds).abs() < 1e-3);
    }
}
