use backend_engine_a::evaluation::*;
use backend_engine_a::knowledge::*;
use serde_json::{json, Value};

fn fixture(cat: &str, intent: &str, mode: &str, scores: [u8; 4]) -> Value {
    let keys = ["p", "q", "r", "x"];
    let mut rows = Vec::new();
    for (key, score) in keys.iter().zip(scores) {
        let mut texts = Vec::new();
        for status in if cat == "love" {
            vec![Some("one"), Some("two")]
        } else {
            vec![None]
        } {
            let label = status.unwrap_or("default");
            texts.push(json!({"status_key":status,"keyword":"K","meaning":format!("{key}-{label}"),"condition":format!("if-{key}"),"advice":format!("act-{key}-{label}")}));
        }
        rows.push(json!({"category":cat,"card_key":key,"score":score,"texts":texts}));
    }
    let contexts = json!([{"category":cat,"intent":intent,"mode":mode}]);
    let verdicts: Vec<_> = if mode == "verdict" {
        (1..=4).map(|level| json!({"category":cat,"intent":intent,"level":level,"text":format!("{cat}-{intent}-{level}")})).collect()
    } else {
        Vec::new()
    };
    let templates: Vec<_> = [
        "past",
        "present",
        "future",
        "amplify",
        "cap",
        "confirm",
        "turn_after",
    ]
    .map(|key| json!({"key":key,"text":format!("{key} {{meaning}}[[ {{condition}}]]") }))
    .into();
    json!({"schema_version":1,"release_id":"r1","contexts":contexts,
        "cards":keys.map(|k|json!({"card_key":k,"display_name":k})),
        "statuses":[{"status_key":"one","label":"One"},{"status_key":"two","label":"Two"}],
        "rules":{"four_weights":{"numerators":{"past":1,"present":2,"future":3,"expansion":4},"denominator":10},
            "turn_weights":{"numerators":{"past":2,"present":3,"future":5},"denominator":10},
            "bounds":{"low":{"numerator":4,"denominator":1},"middle":{"numerator":11,"denominator":2},"high":{"numerator":7,"denominator":1}}},
        "verdicts":verdicts,"templates":templates,"base_rows":rows})
}

fn start(v: &Value, status: Option<&str>) -> (ReleaseSnapshot, Box<Baseline>) {
    let r = parse_release_json(&serde_json::to_vec(v).unwrap()).unwrap();
    let c = ReadingContext {
        key: ContextKey {
            category: v["contexts"][0]["category"]
                .as_str()
                .unwrap()
                .parse()
                .unwrap(),
            intent: v["contexts"][0]["intent"]
                .as_str()
                .unwrap()
                .parse()
                .unwrap(),
        },
        status: status.map(|s| s.parse().unwrap()),
    };
    let BaselineOutcome::Ready(b) =
        baseline(&r, &c, ["p", "q", "r"].map(|c| c.parse().unwrap())).unwrap()
    else {
        panic!("missing baseline")
    };
    (r, b)
}

fn follow(v: &Value, status: Option<&str>) -> Box<FollowUp> {
    let (r, b) = start(v, status);
    let FollowUpOutcome::Ready(f) = expand(&r, &b, "x".parse().unwrap()).unwrap() else {
        panic!("missing follow-up")
    };
    assert_eq!(
        f.baseline.readings.each_ref().map(|r| &r.text),
        b.readings.each_ref().map(|r| &r.text)
    );
    f
}

#[test]
fn configured_weights_and_roles_match_decisions() {
    for (scores, role, num, level) in [
        ([7, 7, 7, 7], ExpansionRole::Confirm, 70, 3),
        ([7, 7, 7, 9], ExpansionRole::Amplify, 78, 4),
        ([3, 3, 7, 5], ExpansionRole::Cap, 50, 2),
        ([2, 3, 2, 7], ExpansionRole::TurnAfter, 23, 1),
        ([4, 4, 4, 4], ExpansionRole::Confirm, 40, 2),
        ([4, 4, 5, 7], ExpansionRole::Amplify, 55, 4),
    ] {
        let f = follow(&fixture("work", "outcome", "verdict", scores), None);
        assert_eq!(f.role, role);
        let t = f.trace.verdict.as_ref().unwrap();
        assert_eq!(t.total.numerator * 10, num * t.total.denominator);
        assert_eq!(t.rounded_hundredths, u16::try_from(num * 10).unwrap());
        assert_eq!(t.level.get(), level);
        assert_eq!(
            t.level_before_turn.map(Level::get),
            (role == ExpansionRole::TurnAfter).then_some(level)
        );
        assert_eq!(
            t.weights.numerators,
            if role == ExpansionRole::TurnAfter {
                vec![2, 3, 5]
            } else {
                vec![1, 2, 3, 4]
            }
        );
        assert_eq!(f.trace.scores.map(|s| s.get()), scores);
        assert_eq!(
            f.trace.row_keys.each_ref().map(|k| k.record()),
            [
                "base_rows/p/work",
                "base_rows/q/work",
                "base_rows/r/work",
                "base_rows/x/work"
            ]
        );
        assert!(
            matches!(&f.conclusion,Conclusion::Verdict{advice:Some(a),..} if a=="act-x-default")
        );
    }
}

#[test]
fn exact_value_before_half_up_display() {
    let mut v = fixture("work", "outcome", "verdict", [4, 3, 4, 4]);
    v["rules"]["four_weights"] =
        json!({"numerators":{"past":199,"present":1,"future":0,"expansion":0},"denominator":200});
    let t = follow(&v, None).trace.verdict.unwrap();
    assert_eq!(t.total.numerator * 200, 799 * t.total.denominator);
    assert_eq!((t.rounded_hundredths, t.level.get()), (400, 1));
}

#[test]
fn release_and_expansion_own_their_texts() {
    let mut v = fixture("love", "breakup", "verdict", [3, 3, 4, 6]);
    for status in ["one", "two"] {
        let f = follow(&v, Some(status));
        assert_eq!(
            f.baseline.readings[2].text,
            format!("future r-{status} if-r")
        );
        assert_eq!(f.expansion.text, format!("turn_after x-{status} if-x"));
        assert_eq!(f.trace.verdict.as_ref().unwrap().level.get(), 1);
        assert!(matches!(f.conclusion,Conclusion::Verdict{text,..} if text=="love-breakup-1"));
    }
    v["base_rows"][3]["texts"][0]["condition"] = Value::Null;
    assert_eq!(follow(&v, Some("one")).expansion.text, "turn_after x-one");
    let (r, b) = start(&v, Some("one"));
    let mut c = b.context.clone();
    for status in [None, Some("unknown".parse().unwrap())] {
        c.status = status;
        assert_eq!(
            baseline(&r, &c, b.cards.clone()).unwrap_err(),
            InputError::InvalidStatus
        );
    }
    v["release_id"] = json!("r2");
    let (other, _) = start(&v, Some("one"));
    assert_eq!(
        expand(&other, &b, "x".parse().unwrap()).unwrap_err(),
        InputError::ReleaseMismatch
    );
}

#[test]
fn advice_targets_and_failure_preserve_baseline() {
    let mut v = fixture("work", "direction", "advice", [7; 4]);
    v["rules"] = json!({});
    for (target, expected) in [
        (None, Position::Future),
        (Some("past"), Position::Past),
        (Some("present"), Position::Present),
    ] {
        v["templates"][5]["advice_target"] = json!(target);
        let f = follow(&v, None);
        assert!(f.trace.verdict.is_none());
        assert_eq!(
            f.conclusion,
            Conclusion::Advice {
                action: "act-x-default".into(),
                target: expected
            }
        );
    }
    v["base_rows"][3]["texts"][0]["advice"] = Value::Null;
    let (r, b) = start(&v, None);
    let FollowUpOutcome::NeedsOwner { baseline, missing } =
        expand(&r, &b, "x".parse().unwrap()).unwrap()
    else {
        panic!("required action")
    };
    assert_eq!(baseline.readings[2].text, b.readings[2].text);
    assert_eq!(missing.diagnostics[0].field, "advice");
    assert_eq!(UNAVAILABLE_ANSWER, "ข้อมูลสำหรับคำอ่านนี้ยังไม่พร้อม");
}

#[test]
fn same_levels_select_distinct_context_wording() {
    for (cat, intent) in [
        ("work", "outcome"),
        ("money", "outcome"),
        ("life", "outcome"),
        ("love", "breakup"),
        ("love", "commitment"),
    ] {
        let f = follow(
            &fixture(cat, intent, "verdict", [7; 4]),
            (cat == "love").then_some("one"),
        );
        assert_eq!(f.trace.verdict.as_ref().unwrap().level.get(), 3);
        assert!(
            matches!(f.conclusion,Conclusion::Verdict{text,..} if text==format!("{cat}-{intent}-3"))
        );
    }
}

#[test]
fn turn_display_places_verdict_before_its_separate_explanation() {
    let mut v = fixture("work", "outcome", "verdict", [2, 3, 4, 7]);
    v["templates"][6]["text"] = json!("turn {meaning}[[ {verdict}]]");
    let f = follow(&v, None);
    assert_eq!(
        f.display_parts(),
        ["work-outcome-1", "turn x-default if-x", "act-x-default"]
    );
}

#[test]
fn missing_outcome_text_preserves_an_existing_baseline() {
    let mut v = fixture("work", "outcome", "verdict", [7; 4]);
    v["verdicts"][2]["text"] = Value::Null;
    let (r, b) = start(&v, None);
    let FollowUpOutcome::NeedsOwner { baseline, missing } =
        expand(&r, &b, "x".parse().unwrap()).unwrap()
    else {
        panic!("required verdict wording")
    };
    assert_eq!(baseline.readings[0].text, b.readings[0].text);
    assert_eq!(missing.diagnostics[0].record, "verdicts/work/outcome/3");
}

#[test]
fn embedded_conclusions_are_shown_once_and_optional_omission_has_a_fallback() {
    let mut v = fixture("work", "outcome", "verdict", [7; 4]);
    v["templates"][5]["text"] = json!("{meaning}[[ advice {advice}]] [[verdict {verdict}]]");
    assert_eq!(
        follow(&v, None).display_parts(),
        ["x-default advice act-x-default verdict work-outcome-3"]
    );
    v["templates"][5]["text"] = json!("{meaning}[[ hidden {verdict} {person_trait}]]");
    assert_eq!(
        follow(&v, None).display_parts(),
        ["x-default", "work-outcome-3", "act-x-default"]
    );

    let mut v = fixture("work", "direction", "advice", [7; 4]);
    v["templates"][5]["text"] = json!("{meaning}[[ {advice}]]");
    let follow_up = follow(&v, None);
    assert_eq!(follow_up.display_parts(), ["x-default", "act-x-default"]);
    assert_eq!(
        follow_up.conclusion,
        Conclusion::Advice {
            action: "act-x-default".into(),
            target: Position::Future
        }
    );
}
