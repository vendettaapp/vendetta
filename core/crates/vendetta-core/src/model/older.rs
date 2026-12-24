//! What components were called before there were thirteen of them.

use serde_json::Value;

/// Short forms, and what components were called before there were fewer of them. Trackers and scripts written for those keep working,
/// and so does every page that was kept from then.
pub(super) fn renewed(mut value: Value) -> Value {
    use serde_json::json;
    let Some(map) = value.as_object_mut() else { return value };
    let old = map.get("type").and_then(Value::as_str).unwrap_or_default().to_owned();
    let mut take = |name: &str| map.remove(name).filter(|v| !v.is_null());
    // What it is now, and what else it says.
    let more: Vec<(&str, Option<Value>)> = match old.as_str() {
        "heroCarousel" => vec![("type", Some("series".into())), ("layout", Some(take("layout").filter(|l| l == "full" || l == "focus").unwrap_or("large".into())))],
        "coverRail" => vec![("type", Some("series".into())), ("layout", Some("rail".into()))],
        "coverGrid" => vec![("type", Some("series".into())), ("layout", Some("grid".into()))],
        "seriesList" => vec![("type", Some("series".into())), ("layout", Some(match take("style").as_ref().and_then(Value::as_str) {
            Some("compact") => "compact",
            Some("ranked") => "ranking",
            Some("updates") => "updates",
            _ => "rows",
        }.into()))],
        "rankedColumns" => vec![("type", Some("series".into())), ("layout", Some("columns".into()))],
        "schedule" => vec![("type", Some("series".into())), ("groups", take("days")), ("size", Some("small".into()))],
        "libraryRail" => vec![("type", Some("series".into())), ("library", Some(take("show").unwrap_or("newChapters".into())))],
        "collections" => vec![("layout", take("flow").or_else(|| take("layout")))],
        "categories" => vec![("type", Some("collections".into())), ("layout", Some("tiles".into()))],
        "banner" => vec![("type", Some("links".into())), ("groups", take("items").map(|items| json!([{ "links": items }]))), ("layout", Some(take("layout").unwrap_or("cards".into())))],
        "linkList" => vec![("type", Some("links".into()))],
        "articles" => vec![("type", Some("links".into())), ("groups", take("items").map(|items| json!([{ "links": items }]))), ("layout", Some("articles".into()))],
        "links" => vec![("groups", take("groups").or_else(|| take("items").map(|items| json!([{ "links": items }]))))],
        "chipRow" => vec![("type", Some("chips".into())), ("groups", take("chips").map(|chips| json!([{ "chips": chips }]))), ("layout", Some("row".into()))],
        "tagGroup" => vec![("type", Some("chips".into())), ("groups", take("chips").map(|chips| json!([{ "chips": chips }])))],
        "chipGroups" => vec![("type", Some("chips".into()))],
        "chips" => vec![("groups", take("groups").or_else(|| take("items").map(|chips| json!([{ "chips": chips }]))))],
        "seriesHeader" => vec![("type", Some("header".into()))],
        "ratings" => vec![("type", Some("numbers".into())), ("layout", Some("sites".into()))],
        "statStrip" => vec![("type", Some("numbers".into())), ("items", take("stats"))],
        "figures" => {
            let mut items = take("items");
            for item in items.iter_mut().filter_map(Value::as_array_mut).flatten().filter_map(Value::as_object_mut) {
                let is_down = item.remove("trend").is_some_and(|t| t == "down");
                let growth = item.remove("change").and_then(|c| c.as_str().map(str::to_owned));
                if let Some(growth) = growth {
                    // The sign says which way it went.
                    let signed = if is_down && !growth.starts_with(['-', '−']) { format!("−{growth}") } else { growth };
                    item.insert("growth".into(), signed.into());
                }
            }
            vec![("type", Some("numbers".into())), ("items", items), ("layout", Some("boxes".into()))]
        }
        "barList" => {
            let mut items = take("items");
            for item in items.iter_mut().filter_map(Value::as_array_mut).flatten().filter_map(Value::as_object_mut) {
                let amount = item.remove("value");
                item.extend(amount.map(|a| ("amount".to_owned(), a)));
                let note = item.remove("note").filter(|n| !n.is_null());
                item.extend(note.map(|n| ("value".to_owned(), n)));
            }
            vec![("type", Some("numbers".into())), ("items", items), ("layout", Some(take("layout").filter(|l| l != "rows").unwrap_or("bars".into())))]
        }
        "metadataList" => vec![("type", Some("facts".into()))],
        "expandableText" => vec![("type", Some("text".into()))],
        "notice" => vec![("type", Some("text".into())), ("layout", Some("box".into()))],
        "message" => vec![("type", Some("text".into())), ("layout", Some("page".into())), ("text", Some(take("text").unwrap_or("".into())))],
        "reviewList" => {
            let items = take("reviews");
            let is_mixed = items.as_ref().and_then(Value::as_array).is_some_and(|all| all.iter().any(|r| r.get("series").is_some_and(Value::is_object)));
            vec![("type", Some("comments".into())), ("items", items), ("layout", Some(if is_mixed { "cards" } else { "reviews" }.into()))]
        }
        "gallery" => vec![("type", Some("pictures".into())), ("layout", Some(take("layout").unwrap_or("grid".into())))],
        "actionRow" => vec![("type", Some("buttons".into()))],
        "chapterList" => vec![("type", Some("chapters".into()))],
        _ => vec![],
    };
    map.extend(more.into_iter().filter_map(|(name, value)| Some((name.to_owned(), value?))));
    value
}
