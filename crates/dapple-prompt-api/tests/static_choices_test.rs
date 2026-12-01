//! A guide can author a fixed set of options for a pick control:
//! `:::brief-input { control: "radio", choices: [...] }`, with each option's
//! label in the input's Fluent attribute `.choice-<value>`. Ingest writes them
//! to `rev.brief_unit_input_choices`, and `/api/journeys/{id}/steps` serves
//! them in the input's render spec.

mod consumer;
use consumer::{spawn_app, test_auth_header};

use serde_json::{Value, json};

fn guide_tarball(suffix: &str, choices: &str, luxury_label: Option<&str>) -> Vec<u8> {
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use tar::Builder;

    fn append(archive: &mut Builder<GzEncoder<&mut Vec<u8>>>, path: &str, content: &str) {
        let mut header = tar::Header::new_gnu();
        header.set_path(path).unwrap();
        header.set_size(content.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        archive.append(&header, content.as_bytes()).unwrap();
    }

    let mut tarball = Vec::new();
    let mut archive = Builder::new(GzEncoder::new(&mut tarball, Compression::default()));
    append(
        &mut archive,
        "guide/guide.toml",
        &format!(
            "title = \"Choices {suffix}\"\ndescription = \"Static choices\"\n\
             author = \"Test\"\nsource_path = \"choices-{suffix}\"\n"
        ),
    );
    append(
        &mut archive,
        "guide/SUMMARY.md",
        "# Summary\n\n- [Pick](pick.md)\n",
    );
    append(
        &mut archive,
        "guide/CONDUITS.md",
        "# Conduit Context\n\nNo model calls.\n",
    );
    let chapter = "\
# Pick

:::value-slot { name: \"style-SFX\", kind: \"text\" }
:::

:::brief-input { name: \"style-input-SFX\", control: \"radio\", slot: \"style-SFX\", choices: CHOICES }
:::

:::brief { name: \"pick-brief-SFX\", units: [\"style-input-SFX\"] }
:::

:::brief-group { name: \"pick-group-SFX\", briefs: [\"pick-brief-SFX\"] }
:::

:::brief-pack { name: \"pick-pack-SFX\", groups: [\"pick-group-SFX\"] }
:::

:::stage { name: \"pick-stage-SFX\" }

:::step { name: \"pick-step-SFX\", task: \"echo-style-SFX\", expose: [\"style-SFX\"] }
:::

:::

:::nushell { name: \"echo-style-SFX\" }
{ payload: { style: ($in.bindings | values | first) }, signals: {} }
:::
"
    .replace("CHOICES", choices)
    .replace("SFX", suffix);
    append(&mut archive, "guide/pick.md", &chapter);
    let mut ftl = String::from(
        "style-input-SFX = Style\n    .label = How do you like to travel?\n    \
         .choice-budget = Budget\n    .choice-comfort = Comfort\n",
    );
    if let Some(label) = luxury_label {
        ftl.push_str(&format!("    .choice-luxury = {label}\n"));
    }
    append(
        &mut archive,
        "guide/locales/en.ftl",
        &ftl.replace("SFX", suffix),
    );
    archive.finish().unwrap();
    drop(archive);
    tarball
}

async fn send(
    _client: &reqwest::Client,
    request: reqwest::RequestBuilder,
    tarball: Option<Vec<u8>>,
) -> (u16, Value) {
    let request = request.header("Authorization", test_auth_header());
    let request = match tarball {
        Some(bytes) => request.multipart(
            reqwest::multipart::Form::new().part(
                "file",
                reqwest::multipart::Part::bytes(bytes)
                    .file_name("guide.tar.gz")
                    .mime_str("application/gzip")
                    .unwrap(),
            ),
        ),
        None => request,
    };
    let response = request.send().await.expect("request");
    let status = response.status().as_u16();
    (status, response.json().await.expect("json body"))
}

/// The style slot's choices on a fresh journey of `guide_id`.
async fn choices_on_new_journey(
    client: &reqwest::Client,
    base_url: &str,
    guide_id: &str,
    suffix: &str,
) -> Vec<(String, Option<String>)> {
    let (status, guide) = send(
        client,
        client.get(format!("{base_url}/api/guides/{guide_id}")),
        None,
    )
    .await;
    assert_eq!(status, 200, "get guide: {guide}");
    let guide = guide.get("obj").cloned().unwrap_or(guide);
    let playbook_id = guide["playbooks"][0]["playbook_id"]
        .as_str()
        .expect("playbook");

    let (status, journeys) = send(
        client,
        client
            .post(format!("{base_url}/api/journeys"))
            .json(&json!({
                "objs": [{ "name": "choices", "guide_id": guide_id, "playbook_id": playbook_id }]
            })),
        None,
    )
    .await;
    assert!(status == 200 || status == 201, "create journey: {journeys}");
    let journey_id = journeys["objs"][0]["id"].as_str().expect("journey id");

    let (status, steps) = send(
        client,
        client.get(format!("{base_url}/api/journeys/{journey_id}/steps")),
        None,
    )
    .await;
    assert_eq!(status, 200, "steps: {steps}");
    let slot = steps["objs"][0]["exposed_slots"]
        .as_array()
        .expect("exposed slots")
        .iter()
        .find(|s| s["name"].as_str() == Some(&format!("style-{suffix}")))
        .cloned()
        .expect("style slot");
    assert_eq!(slot["input"]["control_type"], "radio", "{slot}");
    slot["input"]["choices"]
        .as_array()
        .expect("choices")
        .iter()
        .map(|c| {
            (
                c["value"].as_str().unwrap().to_string(),
                c["label"].as_str().map(str::to_string),
            )
        })
        .collect()
}

const ALL_WITH_DUPLICATE: &str = r#"["budget", "comfort", "luxury", "budget"]"#;

#[tokio::test]
async fn authored_choices_reach_steps_and_label_edits_re_version() {
    let (base_url, _handle) = spawn_app().await;
    let client = reqwest::Client::new();
    // Value-slot, brief and step names are identities shared by every guide in
    // the namespace, so each run uses its own (the test database is shared).
    let suffix = format!("t{}", uuid::Uuid::now_v7().simple());

    // Ingest with no label for "luxury": it falls back to its value, and the
    // duplicate "budget" is dropped.
    let (status, ingested) = send(
        &client,
        client.post(format!("{base_url}/api/guides/ingest")),
        Some(guide_tarball(&suffix, ALL_WITH_DUPLICATE, None)),
    )
    .await;
    assert_eq!(status, 201, "ingest: {ingested}");
    let warnings = ingested["warnings"].to_string();
    assert!(
        warnings.contains("'budget' more than once"),
        "the duplicate choice is reported: {ingested}"
    );
    let guide_id = ingested["guide"]["id"]
        .as_str()
        .expect("guide id")
        .to_string();
    let path_id = ingested["guide"]["path_id"]
        .as_str()
        .expect("path id")
        .to_string();

    let choices = choices_on_new_journey(&client, &base_url, &guide_id, &suffix).await;
    assert_eq!(
        choices,
        vec![
            ("budget".to_string(), Some("Budget".to_string())),
            ("comfort".to_string(), Some("Comfort".to_string())),
            ("luxury".to_string(), Some("luxury".to_string())),
        ],
        "authored order, Fluent labels, value fallback, no duplicate"
    );

    // Adding the missing label is an edit to a baked Fluent attribute. It must
    // re-version the guide so a new journey sees it.
    let (status, patched) = send(
        &client,
        client.patch(format!("{base_url}/api/guides/{path_id}/ingest")),
        Some(guide_tarball(&suffix, ALL_WITH_DUPLICATE, Some("Luxury"))),
    )
    .await;
    assert!(status == 200 || status == 201, "re-ingest: {patched}");
    let new_guide_id = patched["guide_id"]
        .as_str()
        .or_else(|| patched["guide"]["id"].as_str())
        .expect("re-ingested guide id")
        .to_string();

    let choices = choices_on_new_journey(&client, &base_url, &new_guide_id, &suffix).await;
    assert_eq!(
        choices.last(),
        Some(&("luxury".to_string(), Some("Luxury".to_string()))),
        "the new label reaches a journey on the new version: {choices:?}"
    );

    // Dropping a choice changes no Fluent text at all, only the directive. The
    // choice values are folded into the brief's hash, so this re-versions too.
    let (status, patched) = send(
        &client,
        client.patch(format!("{base_url}/api/guides/{path_id}/ingest")),
        Some(guide_tarball(
            &suffix,
            r#"["budget", "luxury"]"#,
            Some("Luxury"),
        )),
    )
    .await;
    assert!(status == 200 || status == 201, "re-ingest: {patched}");
    let newest_guide_id = patched["guide_id"]
        .as_str()
        .or_else(|| patched["guide"]["id"].as_str())
        .expect("re-ingested guide id")
        .to_string();

    let values: Vec<String> = choices_on_new_journey(&client, &base_url, &newest_guide_id, &suffix)
        .await
        .into_iter()
        .map(|(value, _)| value)
        .collect();
    assert_eq!(values, vec!["budget", "luxury"], "a removed choice is gone");
}
