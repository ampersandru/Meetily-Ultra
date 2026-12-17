//! Native batch extraction uses the same conservative English headings as the
//! meeting UI. Unrecognised/custom sections stay in the saved summary.
use crate::database::repositories::action_item::{ActionItemDraft, ActionItemsRepository};
use regex::Regex;
use sqlx::SqlitePool;
fn heading(line: &str) -> Option<(usize, String)> {
    let t = line.trim();
    if t.starts_with('#') {
        let level = t.chars().take_while(|&c| c == '#').count();
        return Some((
            level,
            t[level..].trim().trim_matches('#').trim().to_string(),
        ));
    }
    if t.starts_with("**") && (t.ends_with("**") || t.ends_with("**:")) {
        return Some((7, t.trim_end_matches(':').trim_matches('*').into()));
    }
    None
}
fn action_heading(s: &str) -> bool {
    let s = s.replace("**", "").replace('_', "").to_lowercase();
    let s = s.trim_matches(|c: char| !c.is_alphabetic());
    Regex::new(r"^(?:(?:key|open|proposed|agreed|the) )?(?:action items?|actions|action points?|next steps?|to-?dos?|todo list|follow[- ]?ups?|follow[- ]?up items|tasks|assignments|deliverables|commitments)(?:\s*(?:and|&|/)\s*(?:owners?|deadlines?|due dates?|next steps?|follow[- ]?ups?))?$").unwrap().is_match(s)
}
fn clean(s: &str) -> String {
    s.replace("**", "")
        .replace("__", "")
        .replace('`', "")
        .trim()
        .into()
}
fn draft(raw: &str) -> ActionItemDraft {
    let list = Regex::new(r"^\s*(?:[-*+•]|\d+[.)])\s+(?:\[[ xX]\]\s*)?").unwrap();
    let mut text = clean(&list.replace(raw, ""));
    let mut owner = None;
    let mut due = None;
    let re =
        Regex::new(r"^(?:@|\[)?([\p{Lu}][\p{L}.'’ -]{0,40}?)(?:\]|:|\s[–—-])\s+(.+)$").unwrap();
    if let Some(c) = re.captures(&text) {
        owner = Some(c[1].trim().into());
        text = c[2].into();
    }
    let re = Regex::new(r"(?i)\s*\(?\s*(?:due|by|before|deadline:)\s+([^()]+)\)?\.?$").unwrap();
    if let Some(c) = re.captures(&text) {
        due = Some(c[1].trim().trim_end_matches('.').into());
        text = text[..c.get(0).unwrap().start()].trim().into();
    }
    ActionItemDraft {
        text,
        owner_label: owner,
        due_text: due,
        audio_time: None,
        transcript_id: None,
    }
}
fn none(s: &str) -> bool {
    matches!(
        s.trim().trim_end_matches('.').to_lowercase().as_str(),
        "none" | "n/a" | "no action items" | "no actions" | "no tasks"
    )
}
pub(crate) fn parse(markdown: &str) -> (Vec<ActionItemDraft>, String, bool) {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut keep = vec![true; lines.len()];
    let mut drafts = vec![];
    let mut found = false;
    let mut i = 0;
    while i < lines.len() {
        let Some((level, title)) = heading(lines[i]) else {
            i += 1;
            continue;
        };
        if !action_heading(&title) {
            i += 1;
            continue;
        }
        let mut end = i + 1;
        while end < lines.len() {
            if heading(lines[end]).is_some_and(|(l, _)| l <= level || level == 7) {
                break;
            }
            end += 1;
        }
        let before = drafts.len();
        let mut recognised = false;
        let mut table_header: Option<Vec<String>> = None;
        for raw in &lines[i + 1..end] {
            let t = raw.trim();
            if t.is_empty() {
                continue;
            }
            if t.starts_with('|') {
                let cells: Vec<String> = t.trim_matches('|').split('|').map(clean).collect();
                if cells
                    .iter()
                    .all(|v| v.chars().all(|c| c == '-' || c == ':' || c.is_whitespace()))
                {
                    continue;
                }
                if table_header.is_none()
                    && cells.iter().any(|c| {
                        ["task", "action", "owner", "assignee", "due"]
                            .iter()
                            .any(|k| c.to_lowercase().contains(k))
                    })
                {
                    table_header = Some(cells.iter().map(|s| s.to_lowercase()).collect());
                    continue;
                }
                let pick = |keys: &[&str]| -> Option<String> {
                    let h = table_header.as_ref()?;
                    let index = h.iter().position(|c| keys.iter().any(|k| c.contains(k)))?;
                    cells.get(index).cloned().filter(|s| {
                        !s.is_empty()
                            && !["-", "—", "tbd", "n/a"].contains(&s.to_lowercase().as_str())
                    })
                };
                let text = pick(&["task", "action", "item", "description", "what", "next"])
                    .or_else(|| cells.iter().max_by_key(|s| s.len()).cloned())
                    .unwrap_or_default();
                if !text.is_empty() && !none(&text) {
                    drafts.push(ActionItemDraft {
                        text,
                        owner_label: pick(&["owner", "assignee", "who", "responsible"]),
                        due_text: pick(&["due", "date", "when", "deadline"]),
                        audio_time: None,
                        transcript_id: None,
                    });
                }
                recognised = true;
            } else {
                let d = draft(t);
                if none(&d.text) {
                    recognised = true;
                    continue;
                }
                if t.chars().all(|c| "-=*_".contains(c)) {
                    continue;
                }
                if !d.text.is_empty() {
                    drafts.push(d);
                    recognised = true;
                }
            }
        }
        if recognised || drafts.len() > before {
            found = true;
            keep[i..end].fill(false);
        }
        i = end;
    }
    let remaining = lines
        .iter()
        .enumerate()
        .filter(|(i, _)| keep[*i])
        .map(|(_, s)| *s)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string();
    (drafts, remaining, found)
}
pub async fn sync(pool: &SqlitePool, id: &str, raw: &str) -> Result<(), String> {
    let mut value: serde_json::Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    let markdown = value
        .get("original_markdown")
        .or_else(|| value.get("markdown"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let (drafts, remaining, found) = parse(&markdown);
    if !found {
        return Ok(());
    } // Keep the source and existing items for unknown formats.
    let fingerprint = format!("batch-{:x}", sha2::Sha256::digest(remaining.as_bytes()));
    ActionItemsRepository::sync_ai(pool, id, drafts, &fingerprint)
        .await
        .map_err(|e| e.to_string())?;
    value["markdown"] = remaining.into();
    value["original_markdown"] = markdown.into();
    crate::database::repositories::summary::SummaryProcessesRepository::update_meeting_summary(
        pool, id, &value, false,
    )
    .await
    .map_err(|e| e.to_string())?;
    Ok(())
}
use sha2::Digest;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extracts_table_and_keeps_other_sections() {
        let (items,remaining,found)=parse("# Summary\nPlanning\n## Action items\n| Task | Owner | Due |\n| --- | --- | --- |\n| Send report | Alex | Friday |\n## Topics\nBudget");
        assert!(found);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].owner_label.as_deref(), Some("Alex"));
        assert!(remaining.contains("Budget"));
        assert!(!remaining.contains("Send report"));
    }
    #[test]
    fn preserves_unknown_headings_and_accepts_none() {
        assert!(!parse("## Bespoke\n- Do something").2);
        let (items, _, found) = parse("## Action Items\nNone.");
        assert!(found);
        assert!(items.is_empty());
    }
}
