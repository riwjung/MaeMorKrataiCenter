use super::super::super::store::{ActiveRelease, PublishedRelease};
use backend_engine_a::knowledge::parse_release_json;
use serde_json::json;
use sha2::Digest;
use std::sync::Arc;

pub(super) fn active(id: &str, generation: u64, new_status: bool) -> ActiveRelease {
    let mut statuses = vec![json!({"status_key":"single","label":"คนโสด"})];
    if new_status {
        statuses.push(json!({"status_key":"published_new","label":"สถานะใหม่ที่เผยแพร่"}));
    }
    let bytes = serde_json::to_vec(&json!({
        "schema_version":1,
        "release_id":id,
        "contexts":[
            {"category":"love","intent":"direction","mode":"advice"},
            {"category":"work","intent":"direction","mode":"advice"},
            {"category":"money","intent":"direction","mode":"advice"}
        ],
        "cards":[],
        "statuses":statuses
    }))
    .unwrap();
    ActiveRelease {
        generation,
        release: PublishedRelease {
            snapshot: Arc::new(parse_release_json(&bytes).unwrap()),
            digest: [0; 32],
        },
    }
}

pub(super) fn deck(id: &str, generation: u64, absent_score: Option<usize>) -> ActiveRelease {
    let mut status_keys = vec!["single"];
    if id == "b" {
        status_keys.push("published_new");
    }
    let statuses: Vec<_> = status_keys
        .iter()
        .map(|key| json!({"status_key":key,"label":format!("สถานะ {id} {key}")}))
        .collect();
    let keys: Vec<_> = (0..78)
        .map(|number| match (id, number) {
            ("b", 0) => "b-only-00".to_owned(),
            _ => format!("card-{number:02}"),
        })
        .collect();
    let cards: Vec<_> = keys
        .iter()
        .map(|key| json!({"card_key":key,"display_name":format!("ไพ่ {id} {key}")}))
        .collect();
    let mut rows = Vec::new();
    for (number, key) in keys.iter().enumerate() {
        let score = (Some(number) != absent_score).then_some(if number == 75 { 7 } else { 3 });
        rows.push(json!({
            "card_key":key,"category":"work","score":score,
            "texts":[{"keyword":"งาน","meaning":format!("ความหมาย {id} {key}")}]
        }));
        let love_texts: Vec<_> = status_keys
            .iter()
            .map(|status| {
                json!({
                    "status_key":status,"keyword":"ความรัก",
                    "meaning":format!("ความหมาย {id} {status} {key}"),
                    "advice":format!("คำแนะนำ {id} {status} {key}")
                })
            })
            .collect();
        rows.push(json!({"card_key":key,"category":"love","score":score,"texts":love_texts}));
    }
    let templates: Vec<_> = [
        "past",
        "present",
        "future",
        "amplify",
        "cap",
        "confirm",
        "turn_after",
    ]
    .map(|key| {
        let target = (id == "b" && key == "confirm").then_some("past");
        json!({"key":key,"text":"{meaning}","advice_target":target})
    })
    .into();
    let verdicts: Vec<_> = (1..=4)
        .map(|level| {
            json!({
                "category":"work","intent":"outcome","level":level,
                "text":format!("ข้อสรุป {id} {level}")
            })
        })
        .collect();
    let bytes = serde_json::to_vec(&json!({
        "schema_version":1,"release_id":id,"cards":cards,"statuses":statuses,
        "contexts":[
            {"category":"work","intent":"outcome","mode":"verdict"},
            {"category":"love","intent":"direction","mode":"advice"}
        ],
        "templates":templates,"base_rows":rows,"verdicts":verdicts,
        "rules":{
            "four_weights":{"numerators":{"past":1,"present":2,"future":3,"expansion":4},"denominator":10},
            "turn_weights":{"numerators":{"past":2,"present":3,"future":5},"denominator":10},
            "bounds":{
                "low":{"numerator":4,"denominator":1},
                "middle":{"numerator":11,"denominator":2},
                "high":{"numerator":7,"denominator":1}
            }
        }
    }))
    .unwrap();
    ActiveRelease {
        generation,
        release: PublishedRelease {
            digest: sha2::Sha256::digest(&bytes).into(),
            snapshot: Arc::new(parse_release_json(&bytes).unwrap()),
        },
    }
}
