// Where an agent turn's input tokens go (≈ chars / 4).
fn main() {
    let sys = kestrel_core::persona::system_prompt(Some("Home"), Some(""));
    println!("persona: {} chars ≈ {} tok", sys.len(), sys.len() / 4);
    let mut total = 0;
    let mut rows: Vec<(usize, String)> = kestrel_core::agent::tool_specs()
        .iter()
        .map(|t| {
            let j = serde_json::json!({ "type": "function", "function": { "name": t.name, "description": t.description, "parameters": t.schema } });
            (j.to_string().len(), t.name.to_string())
        })
        .collect();
    rows.sort();
    for (n, name) in rows.iter().rev() {
        total += n;
        println!("{:>6} chars ≈ {:>5} tok  {}", n, n / 4, name);
    }
    println!(
        "tools total: {} chars ≈ {} tok ({} tools)",
        total,
        total / 4,
        rows.len()
    );
    let setup = kestrel_core::team::builtin_agent(kestrel_core::team::SETUP_AGENT_ID)
        .map(|a| a.prompt().len());
    println!("setup guide prompt: {:?} chars", setup);
}
