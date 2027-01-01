//! Context is scoped to one CLI session, even when a task has many workers.
use super::*;

type Rows = Vec<(Vec<Span<'static>>, Color)>;

fn number(n: u64) -> String {
    let digits = n.to_string();
    let mut result = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            result.push(',');
        }
        result.push(c);
    }
    result
}

fn bytes(n: u64) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1024 * 1024 {
        format!("{:.1} KiB", n as f64 / 1024.)
    } else {
        format!("{:.1} MiB", n as f64 / 1048576.)
    }
}

fn window_rows(rows: &mut Rows, ctx: ContextUsage, limit: Option<u64>, width: usize) {
    let max = limit.map(number).unwrap_or_else(|| "--".into());
    let Some(used) = ctx.used else {
        rows.push((vec![fg(format!("  Tokens   -- / {max}"), BLUE).bold()], BAR));
        rows.push((vec![fg("  Waiting for a provider reading.", DIM)], BG));
        return;
    };
    let mut title = vec![fg(format!("  Tokens   {} / {max}", number(used)), INK).bold()];
    if let Some(limit) = limit {
        let pct = (100 * u128::from(used) + u128::from(limit / 2)) / u128::from(limit);
        title.push(fg(
            format!("    {pct}% used"),
            if pct >= 85 { GOLD } else { MINT },
        ));
    }
    rows.push((title, BAR));

    // The CLI might only report a total. Never invent proportions from the
    // length of locally saved messages or double count cache hits.
    let output = ctx.output.unwrap_or(0).min(used);
    let cached = ctx.cached.unwrap_or(0).min(used - output);
    let mut parts = Vec::new();
    if cached > 0 {
        parts.push(("=", "Cached input", cached, LILAC));
    }
    let input_label = match (ctx.cached, ctx.output) {
        (None, None) => "Used",
        (Some(_), None) => "Uncached",
        (Some(_), _) => "New input",
        _ => "Input",
    };
    parts.push(("#", input_label, used - cached - output, BLUE));
    if output > 0 {
        parts.push(("+", "Output", output, GOLD));
    }
    if let Some(limit) = limit {
        parts.push((".", "Free", limit.saturating_sub(used), DIM));
    }
    let spaced = width >= 72;
    let mut grid = Vec::new();
    if let Some(limit) = limit {
        let mut cells = 0;
        let mut cumulative = 0u64;
        for &(symbol, _, n, color) in &parts {
            cumulative = cumulative.saturating_add(n).min(limit);
            let end = ((100 * u128::from(cumulative) + u128::from(limit / 2)) / u128::from(limit))
                as usize;
            let end = end.max(usize::from(cumulative > 0));
            grid.extend(std::iter::repeat_n((symbol, color), end - cells));
            cells = end;
        }
    }
    let height = if grid.is_empty() { parts.len() } else { 5 };
    for i in 0..height {
        let mut spans = vec![fg("  ", DIM)];
        if !grid.is_empty() {
            for &(ch, color) in &grid[i * 20..(i + 1) * 20] {
                spans.push(fg(ch, color).bold());
                if spaced {
                    spans.push(fg(" ", DIM));
                }
            }
            spans.push(fg("  ", DIM));
        }
        if let Some(&(ch, name, n, color)) = parts.get(i) {
            spans.push(fg(ch, color).bold());
            spans.push(fg(format!("  {name:<12} {:>10}", number(n)), INK));
        }
        rows.push((spans, BG));
    }
}

// Byte counts are independent of the provider token meter. Older sessions
// have local history but no recorded CLI traffic.
fn text_rows(rows: &mut Rows, agent: &Agent, width: usize) {
    let mut groups = Vec::new();
    let title;
    if let Some(data) = agent.context.observed {
        title = "Observed text";
        groups.push(("Prompts + instructions".to_owned(), data.prompts, BLUE));
        groups.push((format!("Tool results ({})", data.results), data.tools, GOLD));
        groups.push(("Replies".to_owned(), data.replies, MINT));
    } else {
        title = "Saved text by author";
        let mut totals = [0u64; 4];
        for m in &agent.history {
            let index = match m.role.as_str() {
                "you" => 0,
                "agent" => 1,
                "system" | "monitor" => 2,
                _ => 3,
            };
            totals[index] += m.text.len() as u64;
        }
        for ((name, color), n) in [
            ("You", BLUE),
            ("Agent", MINT),
            ("System + monitor", GOLD),
            ("Handoffs", LILAC),
        ]
        .into_iter()
        .zip(totals)
        {
            if n > 0 {
                groups.push((name.to_owned(), n, color));
            }
        }
    }
    if groups.is_empty() {
        return;
    }
    rows.push((vec![], BG));
    let total = groups.iter().map(|g| g.1 as u128).sum::<u128>().max(1);
    let mut heading = vec![fg(format!("  {title}"), BLUE).bold()];
    if let Some(data) = agent.context.observed
        && data.attachments > 0
    {
        heading.push(fg(format!("    Attachments  {}", data.attachments), DIM));
    }
    rows.push((heading, BAR));
    let size = width.saturating_sub(39).min(44);
    for (label, value, color) in groups {
        let filled = (u128::from(value) * size as u128).div_ceil(total) as usize;
        rows.push((
            vec![
                fg(format!("  {:<23}", clip(&label, 23)), INK),
                fg("#".repeat(filled), color),
                fg(".".repeat(size - filled), DIM),
                fg(format!(" {:>10}", bytes(value)), INK),
            ],
            BG,
        ));
    }
}

fn history_rows(rows: &mut Rows, agent: &Agent, width: usize) {
    rows.push((vec![], BG));
    let count = agent.history.len();
    let mut files = 0;
    // Keep just the largest entries. Never clone the transcript on a redraw.
    let mut largest: Vec<&Message> = Vec::with_capacity(6);
    for msg in agent.history.iter().rev() {
        files += msg.images.len();
        let i = largest.partition_point(|other| other.text.len() >= msg.text.len());
        if i < 5 {
            largest.insert(i, msg);
            largest.truncate(5);
        }
    }
    let mut heading = vec![
        fg("  Local history", BLUE).bold(),
        fg(
            format!("    {count} message{}", if count == 1 { "" } else { "s" }),
            INK,
        ),
    ];
    if files > 0 {
        heading.push(fg(
            format!("    {files} file{}", if files == 1 { "" } else { "s" }),
            DIM,
        ));
    }
    rows.push((heading, BAR));
    if count == 0 {
        rows.push((vec![fg("  No messages yet.", DIM)], BG));
        return;
    }
    rows.push((
        vec![fg("  Largest messages, including older turns", DIM)],
        BG,
    ));
    for msg in largest {
        let (name, color) = match msg.role.as_str() {
            "you" => ("You", BLUE),
            "agent" => (agent.name.as_str(), MINT),
            "system" => ("System", GOLD),
            "monitor" => ("Monitor", GOLD),
            other => (other, LILAC),
        };
        let name = clip(name, 12);
        let preview: String = msg.text.trim_start().chars().take(width * 2).collect();
        let preview = display_text(&preview, &[], width);
        rows.push((
            vec![
                fg(format!("  {:>10}  ", bytes(msg.text.len() as u64)), DIM),
                fg(format!("{name}{}", " ".repeat(14 - name.width())), color),
                fg(clip(&safe(&preview.text), width.saturating_sub(30)), INK),
            ],
            BG,
        ));
    }
}

pub(super) fn draw(f: &mut Frame, area: Rect, app: &App, links: &mut Surface) {
    let (Some(task), Some(agent)) = (app.b.task(), app.b.agent()) else {
        return;
    };
    let w = area.width.min(96);
    let a = rect(area, (area.width - w) / 2, 0, w, area.height);
    let width = usize::from(w);
    let button = " [C] Compact ";
    let room = width - button.len() - 16;
    let name = clip(&agent.name, room / 2);
    let title = clip(&task.title, room.saturating_sub(name.width()));
    line(
        f,
        row(a, 0),
        vec![
            fg("  Context   ", BLUE).bold(),
            fg(title, INK),
            fg(" / ", DIM),
            fg(name, MINT).bold(),
        ],
        SELECT,
    );
    let blocked = app.compact_provider().err();
    let hit = rect(a, w - button.len() as u16, 0, button.len() as u16, 1);
    if blocked.is_none() {
        line(f, hit, vec![fg(button, BAR).bold()], MINT);
        links.compact = Some((hit, agent.id.clone()));
    } else {
        label(f, hit, "   Compact   ", DIM, SIDE);
    }
    let mut rows = Vec::new();
    let model = if agent.thread.is_empty() {
        app.shown_model(task, agent)
    } else {
        &agent.model
    };
    let provider = app
        .cfg
        .providers
        .get(model.provider)
        .map_or("Unknown", |p| p.name.as_str());
    let mut meta = vec![fg(
        format!(
            "  {}",
            clip(&format!("{provider}    {}", model.label()), width - 4)
        ),
        DIM,
    )];
    if let Some(reason) = blocked {
        if meta[0].width() + 4 + reason.len() > width {
            rows.push((meta, BG));
            meta = vec![];
        }
        meta.push(fg(format!("   {reason}"), GOLD));
    }
    rows.push((meta, BG));
    if a.height > 9 {
        rows.push((vec![], BG));
    }
    window_rows(&mut rows, agent.context, token_reading(app).1, width);
    text_rows(&mut rows, agent, width);
    history_rows(&mut rows, agent, width);

    let visible = a.height as usize - 1;
    let max = rows.len().saturating_sub(visible);
    app.context_max.set(max);
    for (i, (spans, bg)) in rows
        .into_iter()
        .skip(app.scroll.min(max))
        .take(visible)
        .enumerate()
    {
        line(f, row(a, i as u16 + 1), spans, bg);
    }
}
