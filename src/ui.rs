use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph},
};

use crate::app::{App, Mode};

const SELECTED_ROW: Color = Color::Rgb(177, 139, 255);
const MUTED_TEXT: Style = Style::new().fg(Color::DarkGray);
const SELECTED_ITEM: Style = Style::new()
    .fg(Color::White)
    .bg(SELECTED_ROW)
    .add_modifier(Modifier::BOLD);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct LayoutHeights {
    title: u16,
    query: u16,
    status: u16,
    top_divider: u16,
    list: u16,
    match_counter: u16,
    bottom_divider: u16,
    footer: u16,
}

pub fn render(frame: &mut Frame, app: &App) {
    let area = frame.area();
    let footer_lines = footer_lines_for_width(app.footer_text(), area.width as usize, app.mode);
    let layout = compute_layout_heights(area.height, footer_lines.len() as u16);
    let title_width = area.width.saturating_sub(14) as usize;

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(layout.title),
            Constraint::Length(layout.query),
            Constraint::Length(layout.status),
            Constraint::Length(layout.top_divider),
            Constraint::Length(layout.list),
            Constraint::Length(layout.match_counter),
            Constraint::Length(layout.bottom_divider),
            Constraint::Length(layout.footer),
        ])
        .split(area);

    if chunks[0].height > 0 {
        let title = Line::from(vec![
            Span::styled("Wayfinder", Style::new().add_modifier(Modifier::BOLD)),
            Span::raw(" · "),
            Span::styled(app.title_label(title_width), MUTED_TEXT),
        ]);
        frame.render_widget(Paragraph::new(title), chunks[0]);
    }

    if chunks[1].height > 0 {
        let prompt = app.search_prompt();
        let query_width = chunks[1]
            .width
            .saturating_sub(prompt.chars().count() as u16)
            .saturating_sub(1) as usize;
        let query_text = if app.query.is_empty() {
            Span::styled(
                truncate_to_width(app.search_placeholder(), query_width),
                MUTED_TEXT,
            )
        } else {
            Span::styled(
                truncate_to_width(app.query.as_str(), query_width),
                Style::new().add_modifier(Modifier::BOLD),
            )
        };
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::raw(prompt),
                Span::raw(" "),
                query_text,
            ])),
            chunks[1],
        );
    }

    if chunks[2].height > 0 {
        frame.render_widget(
            Paragraph::new(Span::styled(
                truncate_to_width(&app.status_line(), chunks[2].width as usize),
                MUTED_TEXT,
            )),
            chunks[2],
        );
    }

    if chunks[3].height > 0 {
        let error_or_divider = app
            .error
            .as_ref()
            .map(|error| format!("Error: {}", error))
            .unwrap_or_else(|| divider_for(chunks[3].width));
        frame.render_widget(
            Paragraph::new(Span::styled(
                truncate_to_width(&error_or_divider, chunks[3].width as usize),
                MUTED_TEXT,
            )),
            chunks[3],
        );
    }

    if chunks[4].height > 0 && chunks[4].width > 0 {
        let row_width = chunks[4].width.saturating_sub(4) as usize;
        let list_items: Vec<ListItem> = app
            .visible_items()
            .map(|(index, item)| {
                let display = app.row_display(item, row_width);
                let prefix = if index == app.selected { "› " } else { "  " };
                let line = if let Some(path) = display.path {
                    Line::from(vec![
                        Span::styled(
                            format!("{}{} {}", prefix, display.icon, display.name),
                            if index == app.selected {
                                SELECTED_ITEM
                            } else {
                                Style::default()
                            },
                        ),
                        Span::styled(
                            format!("  {}", path),
                            if index == app.selected {
                                SELECTED_ITEM
                            } else {
                                MUTED_TEXT
                            },
                        ),
                    ])
                } else {
                    Line::from(Span::styled(
                        format!("{}{} {}", prefix, display.icon, display.name),
                        if index == app.selected {
                            SELECTED_ITEM
                        } else {
                            Style::default()
                        },
                    ))
                };

                ListItem::new(line)
            })
            .collect();

        let mut list_state = ListState::default();
        if app.visible_item_count() > 0 {
            list_state.select(Some(app.selected));
        }

        let list = List::new(list_items)
            .block(Block::default().borders(Borders::NONE))
            .highlight_symbol("")
            .highlight_style(Style::default());
        frame.render_stateful_widget(list, chunks[4], &mut list_state);
    }

    let visible_count = app.visible_item_count();
    let visible_start = if visible_count == 0 || layout.list == 0 {
        0
    } else {
        app.selected
            .saturating_sub((layout.list as usize).saturating_div(2))
            + 1
    };
    let visible_end = if visible_count == 0 || layout.list == 0 {
        0
    } else {
        (visible_start + layout.list as usize - 1).min(visible_count)
    };
    let match_status = if visible_count == 0 {
        "0 / 0 matches".to_string()
    } else {
        format!(
            "{}-{} / {} matches",
            visible_start, visible_end, visible_count
        )
    };
    if chunks[5].height > 0 {
        frame.render_widget(
            Paragraph::new(Span::styled(
                truncate_to_width(&match_status, chunks[5].width as usize),
                MUTED_TEXT,
            )),
            chunks[5],
        );
    }

    if chunks[6].height > 0 {
        frame.render_widget(
            Paragraph::new(Span::styled(divider_for(chunks[6].width), MUTED_TEXT)),
            chunks[6],
        );
    }

    if chunks[7].height > 0 {
        let footer = footer_lines
            .iter()
            .map(|line| Line::from(Span::styled(line.clone(), MUTED_TEXT)))
            .collect::<Vec<_>>();
        frame.render_widget(Paragraph::new(footer), chunks[7]);
    }
}

fn divider_for(width: u16) -> String {
    "─".repeat(width as usize)
}

fn compute_layout_heights(area_height: u16, footer_height: u16) -> LayoutHeights {
    let title = u16::from(area_height >= 1);
    let query = u16::from(area_height >= 2);
    let status = u16::from(area_height >= 3);
    let available_footer = area_height.saturating_sub(title + query + status);
    let footer = available_footer.min(footer_height.max(u16::from(area_height >= 4)));

    let mut list = area_height.saturating_sub(title + query + status + footer);
    let match_counter = u16::from(list > 1);
    if match_counter > 0 {
        list = list.saturating_sub(1);
    }

    let bottom_divider = u16::from(list > 3);
    if bottom_divider > 0 {
        list = list.saturating_sub(1);
    }

    let top_divider = u16::from(list > 5);
    if top_divider > 0 {
        list = list.saturating_sub(1);
    }

    LayoutHeights {
        title,
        query,
        status,
        top_divider,
        list,
        match_counter,
        bottom_divider,
        footer,
    }
}

fn truncate_to_width(value: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }

    let width = value.chars().count();
    if width <= max_width {
        return value.to_string();
    }

    if max_width == 1 {
        return "…".to_string();
    }

    let head_len = max_width.saturating_sub(1);
    let head: String = value.chars().take(head_len).collect();
    format!("{head}…")
}

fn footer_lines_for_width(text: &str, width: usize, mode: Mode) -> Vec<String> {
    if width == 0 {
        return Vec::new();
    }

    let max_lines = match mode {
        Mode::Browse => 2,
        Mode::Action => 2,
    };
    let segments = text.split(" · ").collect::<Vec<_>>();
    wrap_segments(&segments, width, max_lines)
}

fn wrap_segments(segments: &[&str], width: usize, max_lines: usize) -> Vec<String> {
    if width == 0 || max_lines == 0 {
        return Vec::new();
    }

    let mut lines = Vec::new();
    let mut current = String::new();

    for (index, segment) in segments.iter().enumerate() {
        let candidate = if current.is_empty() {
            (*segment).to_string()
        } else {
            format!("{current} · {segment}")
        };

        if display_width(&candidate) <= width {
            current = candidate;
            continue;
        }

        if current.is_empty() {
            current = truncate_to_width(segment, width);
            continue;
        }

        lines.push(current);
        if lines.len() == max_lines {
            if let Some(last) = lines.last_mut() {
                *last = truncate_to_width(last, width);
            }
            return lines;
        }

        current = (*segment).to_string();
        if display_width(&current) > width {
            current = truncate_to_width(&current, width);
        }

        if index == segments.len() - 1 {
            lines.push(current);
            return lines;
        }
    }

    if !current.is_empty() && lines.len() < max_lines {
        lines.push(current);
    }

    if lines.len() > max_lines {
        lines.truncate(max_lines);
    }

    if lines.len() == max_lines {
        let last_index = lines.len().saturating_sub(1);
        if let Some(last) = lines.get_mut(last_index)
            && display_width(last) > width
        {
            *last = truncate_to_width(last, width);
        }
    }

    lines
}

fn display_width(value: &str) -> usize {
    value.chars().count()
}

#[cfg(test)]
mod tests {
    use crate::app::Mode;

    use super::{compute_layout_heights, footer_lines_for_width, truncate_to_width};

    #[test]
    fn list_height_calculation_handles_small_terminal_heights() {
        let tiny = compute_layout_heights(0, 1);
        assert_eq!(tiny.list, 0);
        assert_eq!(tiny.footer, 0);

        let short = compute_layout_heights(4, 2);
        assert_eq!(short.footer, 1);
        assert_eq!(short.list, 0);

        let normal = compute_layout_heights(8, 2);
        assert!(normal.list >= 1);
    }

    #[test]
    fn truncation_handles_tiny_widths_without_panic() {
        assert_eq!(truncate_to_width("abcdef", 0), "");
        assert_eq!(truncate_to_width("abcdef", 1), "…");
        assert_eq!(truncate_to_width("abcdef", 3), "ab…");
    }

    #[test]
    fn action_footer_wraps_to_two_lines_when_needed() {
        let lines = footer_lines_for_width(
            "action mode · c cd · o open · p copy path · s show in Finder · f search scope · r rebuild index · Option+r engine · q quit · Esc cancel",
            72,
            Mode::Action,
        );

        assert_eq!(lines.len(), 2);
        assert!(lines.iter().any(|line| line.contains("Esc cancel")));
    }

    #[test]
    fn layout_calculation_handles_footer_height_one_to_two_lines() {
        let one_line = compute_layout_heights(10, 1);
        let two_lines = compute_layout_heights(10, 2);

        assert_eq!(one_line.footer, 1);
        assert_eq!(two_lines.footer, 2);
        assert!(two_lines.list <= one_line.list);
    }
}
