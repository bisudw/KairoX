//! `GET /api/v1/features` and `GET /api/v1/features/{name}`: the
//! aggregators and groupers KairoX supports, with their parameters, in the
//! layout KairosDB 1.3 uses (query builders read it to draw their forms).
//! The descriptions are KairoX's own.

use axum::{
    Json,
    extract::Path,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::{Value as J, json};

const UNITS: [&str; 8] = ["MILLISECONDS", "SECONDS", "MINUTES", "HOURS", "DAYS", "WEEKS", "MONTHS", "YEARS"];

/// One parameter.
fn field(name: &str, label: &str, ty: &str, default: &str, description: &str) -> J {
    json!({
        "name": name,
        "label": label,
        "description": description,
        "optional": false,
        "type": ty,
        "options": [],
        "defaultValue": default,
        "autocomplete": "",
        "multiline": false,
        "validations": [],
    })
}

fn choice(name: &str, label: &str, options: &[&str], default: &str, description: &str) -> J {
    let mut f = field(name, label, "enum", default, description);
    f["options"] = json!(options);
    f
}

fn relative_time(name: &str, label: &str, description: &str) -> J {
    json!({
        "name": name,
        "label": label,
        "description": description,
        "optional": false,
        "type": "Object",
        "multiline": false,
        "properties": [
            field("value", "Value", "long", "1", "Number of units"),
            choice("unit", "Unit", &UNITS, "MILLISECONDS", "Time unit"),
        ],
    })
}

fn item(name: &str, label: &str, description: &str, properties: Vec<J>) -> J {
    json!({"name": name, "label": label, "description": description, "properties": properties})
}

/// The parameters every range aggregator takes.
fn range(extra: Vec<J>) -> Vec<J> {
    let mut v = vec![
        field("align_end_time", "Align end time", "boolean", "false", "Stamp each result with the end of its bucket"),
        field(
            "align_start_time",
            "Align start time",
            "boolean",
            "false",
            "Stamp each result with the start of its bucket",
        ),
        relative_time("sampling", "Sampling", "Width of the buckets"),
        field("trim", "Trim", "boolean", "false", "gaps only: leave out empty buckets before and after the data"),
    ];
    v.extend(extra);
    v
}

fn aggregators() -> Vec<J> {
    let r = |name: &str, label: &str, d: &str| item(name, label, d, range(vec![]));
    let mut v = vec![
        r("avg", "AVG", "Mean of each bucket."),
        r("count", "Count", "Number of points in each bucket."),
        r("dev", "Std Dev", "Sample standard deviation of each bucket."),
        item("diff", "Diff", "Difference between each point and the one before it.", vec![]),
        item(
            "div",
            "Divide",
            "Each value divided by a divisor.",
            vec![field("divisor", "Divisor", "double", "1", "Not zero")],
        ),
        item(
            "filter",
            "Filter",
            "Drops the points for which the comparison with the threshold is true.",
            vec![
                choice(
                    "filter_op",
                    "Filter operation",
                    &["LTE", "LT", "GTE", "GT", "EQUAL", "NE"],
                    "equal",
                    "Comparison",
                ),
                field("threshold", "Threshold", "double", "0", "The value compared against"),
            ],
        ),
        r("first", "First", "First value of each bucket."),
        item(
            "at_time",
            "At time",
            "KairoX: the value at each bucket start, holding the last point before it.",
            vec![relative_time("sampling", "Sampling", "Time between samples")],
        ),
        item(
            "duration_in_state",
            "Duration in state",
            "KairoX: how long the value equalled a state in each bucket; each value holds until the next point.",
            vec![
                relative_time("sampling", "Sampling", "Width of the buckets"),
                field("state", "State", "double", "1", "The value to time, e.g. 1 for running"),
                choice(
                    "unit",
                    "Unit",
                    &["MILLISECONDS", "SECONDS", "MINUTES", "HOURS", "DAYS"],
                    "milliseconds",
                    "Unit of the result",
                ),
            ],
        ),
        item(
            "interpolate",
            "Interpolate",
            "KairoX: the value at each bucket start, interpolated between the points around it.",
            vec![
                relative_time("sampling", "Sampling", "Time between samples"),
                choice("interpolation", "Interpolation", &["LINEAR", "STEP"], "linear", "Between two points"),
            ],
        ),
        item(
            "twa",
            "Time-weighted average",
            "KairoX: average of each bucket weighted by how long each value lasted.",
            vec![
                relative_time("sampling", "Sampling", "Width of the buckets"),
                choice("interpolation", "Interpolation", &["LINEAR", "STEP"], "linear", "Between two points"),
            ],
        ),
        r("gaps", "Gaps", "Adds a null point at the start of every empty bucket."),
        r("last", "Last", "Last value of each bucket."),
        r("least_squares", "Least Squares", "Two points on the line that best fits each bucket."),
        r("max", "Max", "Largest value of each bucket."),
        r("min", "Min", "Smallest value of each bucket."),
        item(
            "percentile",
            "Percentile",
            "Value at a percentile of each bucket.",
            range(vec![field("percentile", "Percentile", "double", "0.95", "Greater than 0, at most 1")]),
        ),
        item(
            "rate",
            "Rate",
            "Change per unit of time between consecutive points.",
            vec![relative_time("sampling", "Sampling", "The unit of time")],
        ),
        item(
            "sampler",
            "Sampler",
            "Each value scaled to a per-unit amount over the time since the previous point.",
            vec![choice("unit", "Unit", &UNITS, "MILLISECONDS", "The unit of time")],
        ),
        item(
            "save_as",
            "Save As",
            "Writes the result to another metric (needs write access).",
            vec![
                field("metric_name", "Save As", "String", "", "Metric to write"),
                field("add_saved_from", "Add saved_from tag", "boolean", "true", "Tag the copy with the source metric"),
            ],
        ),
        item(
            "scale",
            "Scale",
            "Each value multiplied by a factor.",
            vec![field("factor", "Factor", "double", "1", "Multiplier")],
        ),
        item(
            "score",
            "Score",
            "Each value becomes the number of thresholds it is above.",
            vec![
                choice("order", "Order", &["ASCENDING", "DESCENDING"], "ASCENDING", "Count up or down"),
                field("thresholds", "Thresholds", "array", "", "Values with a boundary: SUPERIOR or INFERIOR"),
            ],
        ),
        item(
            "sma",
            "SMA",
            "Simple moving average of the last points.",
            vec![field("size", "Size", "int", "10", "Points in the window")],
        ),
        r("sum", "Sum", "Sum of each bucket."),
        item(
            "trim",
            "Trim",
            "Drops the first, the last or both points.",
            vec![choice("trim", "Trim", &["FIRST", "LAST", "BOTH"], "BOTH", "Which points")],
        ),
    ];
    v.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    v
}

fn groupers() -> Vec<J> {
    vec![
        item(
            "bin",
            "Bin",
            "Groups points by the bins their values fall into.",
            vec![field("bins", "Bin values", "array", "", "Bin boundaries")],
        ),
        item("tag", "Tag", "Groups series by tag values.", vec![field("tags", "Tags", "array", "", "Tag names")]),
        item(
            "time",
            "Time",
            "Groups points by time ranges that repeat, such as the hour of the day.",
            vec![
                relative_time("range_size", "Range size", "Length of one range"),
                field("group_count", "Count", "int", "1", "Number of ranges before they repeat"),
            ],
        ),
        item(
            "value",
            "Value",
            "Groups points by value ranges.",
            vec![field("range_size", "Target size", "int", "1", "Width of one range")],
        ),
    ]
}

fn features() -> J {
    json!([
        {"name": "group_by", "label": "Group By", "properties": groupers()},
        {"name": "aggregators", "label": "Aggregators", "properties": aggregators()},
    ])
}

pub async fn all() -> Response {
    Json(features()).into_response()
}

pub async fn one(Path(name): Path<String>) -> Response {
    match features().as_array().unwrap().iter().find(|f| f["name"] == name.as_str()) {
        Some(f) => Json(f["properties"].clone()).into_response(),
        None => (StatusCode::NOT_FOUND, Json(json!({"errors": [format!("Unknown feature '{name}'")]}))).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_aggregator_and_grouper_is_described() {
        let names: Vec<String> = aggregators().iter().map(|a| a["name"].as_str().unwrap().to_string()).collect();
        let mut want: Vec<String> =
            kairox_query::agg::NAMES.iter().chain(&kairox_query::agg::HISTORIAN).map(|s| s.to_string()).collect();
        want.sort();
        assert_eq!(names, want);
        let g: Vec<&str> = vec!["bin", "tag", "time", "value"];
        assert_eq!(groupers().iter().map(|x| x["name"].as_str().unwrap()).collect::<Vec<_>>(), g);
    }
}
