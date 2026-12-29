use super::*;

pub fn wrong_payer(way: &str, source: Option<&str>) -> String {
    let plan = way == "plan";
    if source.filter(|source| !source.is_empty()).unwrap_or("none") == if plan { "none" } else { "ANTHROPIC_API_KEY" } {
        return String::new();
    }
    if plan { "Claude tried to use an API key, so I stopped." } else { "Claude wasn't using your API key, so I stopped." }.into()
}

pub fn wrong_model(name: Option<&str>) -> String {
    let name = name.filter(|name| !name.is_empty());
    if name.is_some_and(|name| name == "<synthetic>" || name.strip_prefix(MODEL).is_some_and(|left| rx!(r"(-\d{8})?").is(left))) {
        return String::new();
    }
    format!("Claude answered with {} instead of Haiku 5.5, so I stopped.", name.unwrap_or("an unknown model"))
}

pub fn plan_used(info: &Value) -> f64 {
    let windows = info["unifiedWindows"].as_object();
    windows.into_iter().flat_map(|windows| windows.values()).chain([info]).filter_map(|one| one["utilization"].as_f64()).fold(0.0, f64::max)
}

pub fn billing_problem(info: &Value) -> String {
    if info["isUsingOverage"] == true {
        "Your plan limit is used up and Claude started using paid credits, so I stopped."
    } else if info["status"] == "rejected" {
        "Your Claude plan limit is used up. Try again after it resets."
    } else if matches!(info["overageStatus"].as_str(), Some("allowed" | "allowed_warning")) && plan_used(info) >= 0.97 {
        "Your plan is almost used up and paid credits are on, so I stopped to avoid charges."
    } else {
        ""
    }
    .into()
}

pub fn which_shot(request: &str, listed: usize, always: bool, screens: usize) -> String {
    let request = MOVING.sub("", request);
    if let Some(named) = MONITOR.search(&request).filter(|_| screens > 1) {
        let name = named.at(1).to_lowercase();
        return if name == "both" { "all".into() } else { name };
    }
    if WHOLE.found(&request) && VISUAL.found(&request) {
        return "screen".into();
    }
    if always || listed < 6 || VISUAL.found(&request) { "window".into() } else { String::new() }
}

pub fn written_steps(partial: &str) -> Vec<Value> {
    let Some(opening) = rx!(r#"\s*\{\s*"steps"\s*:\s*\["#).front(partial) else { return Vec::new() };
    let (mut left, mut found) = (&partial[opening.at(0).len()..], Vec::new());
    loop {
        left = left.trim_start();
        left = left.strip_prefix(',').unwrap_or(left).trim_start();
        if !left.starts_with('"') {
            return found;
        }
        let mut read = serde_json::Deserializer::from_str(left).into_iter::<Value>();
        let Some(Ok(step)) = read.next() else { return found };
        left = &left[read.byte_offset()..];
        found.push(step);
    }
}

pub fn count_tokens(usage: &Value) -> Spent {
    let held = |key: &str| usage[key].as_u64().unwrap_or(0);
    Spent { input: held("input_tokens") + held("cache_creation_input_tokens"), cached: held("cache_read_input_tokens"), output: held("output_tokens"), ..Default::default() }
}

pub fn fill(shape: &str, words: &[&str]) -> String {
    let mut parts = shape.split("{}");
    let first = parts.next().unwrap_or("").to_string();
    parts.zip(words).fold(first, |made, (part, word)| made + word + part)
}

pub fn words_in(value: &Value) -> Vec<String> {
    value.as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect()
}

pub fn kept_for(name: &str) -> f64 {
    KEPT.iter().find(|one| one.0 == name).map_or(280.0, |one| one.1 as f64)
}

pub fn prompt() -> String {
    if cfg!(target_os = "macos") {
        PROMPT.replace("the user's Windows PC", "the user's Mac").replace("open Settings", "open System Settings").replace("key ctrl+s", "key cmd+s").replace("ctrl+", "cmd+").replace("via taskbar Search", "via Spotlight")
    } else if cfg!(target_os = "linux") {
        PROMPT.replace("the user's Windows PC", "the user's Linux PC").replace("via taskbar Search", "via the app menu")
    } else {
        PROMPT.into()
    }
}
