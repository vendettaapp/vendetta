//! Upgrades the components of older plugins.

use serde_json::Value;

/// Replaces the short forms and former names of components by the current ones. Plugins, scripts and cached pages that use them keep working.
pub(super) fn upgrade_component(mut value: Value) -> Value {
    use serde_json::json;
    let Some(component) = value.as_object_mut() else { return value };
    let name = component.get("type").and_then(Value::as_str).unwrap_or_default().to_owned();
    let mut remove_field = |field: &str| component.remove(field).filter(|v| !v.is_null());
    // The new type and the fields that change.
    let new_fields: Vec<(&str, Option<Value>)> = match name.as_str() {
        "heroCarousel" => vec![("type", Some("series".into())), ("layout", Some(remove_field("layout").filter(|layout| layout == "full" || layout == "focus").unwrap_or("large".into())))],
        "coverRail" => vec![("type", Some("series".into())), ("layout", Some("rail".into()))],
        "coverGrid" => vec![("type", Some("series".into())), ("layout", Some("grid".into()))],
        "seriesList" => vec![("type", Some("series".into())), ("layout", Some(match remove_field("style").as_ref().and_then(Value::as_str) {
            Some("compact") => "compact",
            Some("ranked") => "ranking",
            Some("updates") => "updates",
            _ => "rows",
        }.into()))],
        "rankedColumns" => vec![("type", Some("series".into())), ("layout", Some("columns".into()))],
        "schedule" => vec![("type", Some("series".into())), ("groups", remove_field("days")), ("size", Some("small".into()))],
        "libraryRail" => vec![("type", Some("series".into())), ("library", Some(remove_field("show").unwrap_or("newChapters".into())))],
        "collections" => vec![("layout", remove_field("flow").or_else(|| remove_field("layout")))],
        "categories" => vec![("type", Some("collections".into())), ("layout", Some("tiles".into()))],
        "banner" => vec![("type", Some("links".into())), ("groups", remove_field("items").map(|items| json!([{ "links": items }]))), ("layout", Some(remove_field("layout").unwrap_or("cards".into())))],
        "linkList" => vec![("type", Some("links".into()))],
        "articles" => vec![("type", Some("links".into())), ("groups", remove_field("items").map(|items| json!([{ "links": items }]))), ("layout", Some("articles".into()))],
        "links" => vec![("groups", remove_field("groups").or_else(|| remove_field("items").map(|items| json!([{ "links": items }]))))],
        "chipRow" => vec![("type", Some("chips".into())), ("groups", remove_field("chips").map(|chips| json!([{ "chips": chips }]))), ("layout", Some("row".into()))],
        "tagGroup" => vec![("type", Some("chips".into())), ("groups", remove_field("chips").map(|chips| json!([{ "chips": chips }])))],
        "chipGroups" => vec![("type", Some("chips".into()))],
        "chips" => vec![("groups", remove_field("groups").or_else(|| remove_field("items").map(|chips| json!([{ "chips": chips }]))))],
        "seriesHeader" => vec![("type", Some("header".into()))],
        "ratings" => vec![("type", Some("numbers".into())), ("layout", Some("sites".into()))],
        "statStrip" => vec![("type", Some("numbers".into())), ("items", remove_field("stats"))],
        "figures" => {
            let mut items = remove_field("items");
            for item in items.iter_mut().filter_map(Value::as_array_mut).flatten().filter_map(Value::as_object_mut) {
                let is_down = item.remove("trend").is_some_and(|trend| trend == "down");
                let growth = item.remove("change").and_then(|change| change.as_str().map(str::to_owned));
                if let Some(growth) = growth {
                    // The sign replaces the field `trend`.
                    let signed = if is_down && !growth.starts_with(['-', '−']) { format!("−{growth}") } else { growth };
                    item.insert("growth".into(), signed.into());
                }
            }
            vec![("type", Some("numbers".into())), ("items", items), ("layout", Some("boxes".into()))]
        }
        "barList" => {
            let mut items = remove_field("items");
            for item in items.iter_mut().filter_map(Value::as_array_mut).flatten().filter_map(Value::as_object_mut) {
                let amount = item.remove("value");
                item.extend(amount.map(|amount| ("amount".to_owned(), amount)));
                let note = item.remove("note").filter(|note| !note.is_null());
                item.extend(note.map(|note| ("value".to_owned(), note)));
            }
            vec![("type", Some("numbers".into())), ("items", items), ("layout", Some(remove_field("layout").filter(|layout| layout != "rows").unwrap_or("bars".into())))]
        }
        "metadataList" => vec![("type", Some("facts".into()))],
        "expandableText" => vec![("type", Some("text".into()))],
        "notice" => vec![("type", Some("text".into())), ("layout", Some("box".into()))],
        "message" => vec![("type", Some("text".into())), ("layout", Some("page".into())), ("text", Some(remove_field("text").unwrap_or("".into())))],
        "reviewList" => {
            let items = remove_field("reviews");
            let is_mixed = items.as_ref().and_then(Value::as_array).is_some_and(|reviews| reviews.iter().any(|review| review.get("series").is_some_and(Value::is_object)));
            vec![("type", Some("comments".into())), ("items", items), ("layout", Some(if is_mixed { "cards" } else { "reviews" }.into()))]
        }
        "gallery" => vec![("type", Some("pictures".into())), ("layout", Some(remove_field("layout").unwrap_or("grid".into())))],
        "actionRow" => vec![("type", Some("buttons".into()))],
        "chapterList" => vec![("type", Some("chapters".into()))],
        _ => vec![],
    };
    component.extend(new_fields.into_iter().filter_map(|(field, value)| Some((field.to_owned(), value?))));
    value
}
