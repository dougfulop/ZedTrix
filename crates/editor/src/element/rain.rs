use super::{EditorElement, EditorLayout, LineFragment};
use crate::{
    DisplayPoint, DisplayRow, EditorMode, Point, RowExt,
    display_map::ToDisplayPoint,
    zedtrix::{
        self,
        motion::{ContextMap, EchoTarget, Region, classify},
    },
};
use gpui::{App, ContentMask, Pixels, Window};
use multi_buffer::ToOffset;
use sum_tree::Bias;

impl EditorElement {
    pub(super) fn paint_rain(&self, layout: &EditorLayout, window: &mut Window, cx: &mut App) {
        if matches!(layout.mode, EditorMode::Full { .. })
            && zedtrix::enabled(cx)
            && layout
                .position_map
                .snapshot
                .buffer_snapshot()
                .is_singleton()
            && let Some(rain_frame) = zedtrix::window_frame(window, cx)
        {
            let bounds = layout.position_map.text_hitbox.bounds;
            let map = &layout.position_map;
            let newest = layout
                .selections
                .iter()
                .flat_map(|(_, selections)| selections)
                .find(|s| s.is_local && s.is_newest);
            let cursor = newest.and_then(|selection| {
                let pos = selection.head;
                if !layout.visible_display_row_range.contains(&pos.row()) {
                    return None;
                }
                let line = map
                    .line_layouts
                    .get(pos.row().minus(layout.visible_display_row_range.start) as usize)?;
                let x = layout.content_origin.x - bounds.origin.x
                    + line.x_for_index(pos.column() as usize)
                    + line.alignment_offset(layout.text_align, layout.content_width)
                    - Pixels::from(map.scroll_pixel_position.x);
                let y = layout.content_origin.y - bounds.origin.y
                    + map.line_height * ((pos.row().as_f64() - map.scroll_position.y) as f32 + 0.5);
                Some((x.into(), y.into()))
            });
            let scroll = (map.scroll_position.x as f32, map.scroll_position.y as f32);

            let display = &map.snapshot.display_snapshot;
            let row_y = |row: DisplayRow| {
                f32::from(
                    layout.content_origin.y - bounds.origin.y
                        + map.line_height * (row.as_f64() - map.scroll_position.y) as f32,
                )
            };
            let line_height = f32::from(map.line_height);
            let region = |start: DisplayRow, end: DisplayRow| Region {
                top: row_y(start),
                bottom: row_y(end) + line_height,
            };
            let selected = newest.filter(|selection| !selection.range.is_empty());
            let selection = selected.map(|sel| region(sel.range.start.row(), sel.range.end.row()));
            let selection_range = selected.map(|sel| {
                [
                    sel.range.start.row().0,
                    sel.range.start.column(),
                    sel.range.end.row().0,
                    sel.range.end.column(),
                ]
            });
            let matches = layout.highlighted_ranges.first().map(|(range, _)| {
                (
                    layout.highlighted_ranges.len(),
                    range.start.row().0,
                    range.start.column(),
                )
            });
            let buffer = map.snapshot.buffer_snapshot();
            let scope = cursor.and_then(|(_, y)| {
                let (_, items) = self.editor.read(cx).outline_symbols_at_cursor.as_ref()?;
                let item = items.last()?;
                if !item.range.start.is_valid(buffer) || !item.range.end.is_valid(buffer) {
                    return None;
                }
                let scope = region(
                    item.range.start.to_display_point(display).row(),
                    item.range.end.to_display_point(display).row(),
                );
                (scope.distance(y) < line_height).then_some(scope)
            });
            let mut diagnostics = Vec::new();
            if zedtrix::show_diagnostics(cx) && buffer.has_diagnostics() {
                let first =
                    DisplayPoint::new(layout.visible_display_row_range.start, 0).to_point(display);
                let last_row = DisplayRow(
                    layout
                        .visible_display_row_range
                        .end
                        .0
                        .saturating_sub(1)
                        .min(display.max_point().row().0),
                );
                let last =
                    DisplayPoint::new(last_row, display.line_len(last_row)).to_point(display);
                if first < last {
                    for entry in buffer.diagnostics_in_range::<Point>(first..last).take(96) {
                        let error = match entry.diagnostic.severity {
                            lsp::DiagnosticSeverity::ERROR => true,
                            lsp::DiagnosticSeverity::WARNING => false,
                            _ => continue,
                        };
                        let y = row_y(entry.range.start.to_display_point(display).row())
                            + line_height * 0.5;
                        diagnostics.push((y, error));
                    }
                }
            }
            // Reuse Zed's already laid out search and reference highlights.
            // Never rescan the buffer or ask a language server from paint.
            let highlights = if zedtrix::show_matches(cx) {
                layout
                    .highlighted_ranges
                    .iter()
                    .take(128)
                    .map(|(range, _)| row_y(range.start.row()) + line_height * 0.5)
                    .collect()
            } else {
                Vec::new()
            };
            let (echo_selection, echo_matches) = zedtrix::echo_targets(cx);
            let echo_target = if let Some(band) = selection {
                echo_selection.then(|| {
                    let range = self.editor.read(cx).selections.newest_anchor().range();
                    EchoTarget {
                        range: range.start.to_offset(buffer).0..range.end.to_offset(buffer).0,
                        y: (band.top + band.bottom) * 0.5,
                        selected: true,
                    }
                })
            } else if echo_matches {
                let focus_y = cursor.map_or(f32::from(bounds.size.height) * 0.5, |(_, y)| y);
                layout
                    .highlighted_ranges
                    .iter()
                    .take(128)
                    .filter(|(range, _)| {
                        !range.is_empty()
                            && range.start.row() == range.end.row()
                            && layout
                                .visible_display_row_range
                                .contains(&range.start.row())
                    })
                    .min_by_key(|(range, _)| {
                        (row_y(range.start.row()) + line_height * 0.5 - focus_y).abs() as u32
                    })
                    .map(|(range, _)| EchoTarget {
                        range: range.start.to_offset(display, Bias::Left).0
                            ..range.end.to_offset(display, Bias::Right).0,
                        y: row_y(range.start.row()) + line_height * 0.5,
                        selected: false,
                    })
            } else {
                None
            };
            let context = ContextMap {
                selection_range,
                matches,
                echo_target,
                highlights,
                cursor,
                scroll,
                scope,
                selection,
                diagnostics,
            };
            let mut spans = Vec::with_capacity(map.line_layouts.len());
            for (i, line) in map.line_layouts.iter().enumerate() {
                let row = DisplayRow(layout.visible_display_row_range.start.0 + i as u32);
                let top = layout.content_origin.y
                    + map.line_height * (row.as_f64() - map.scroll_position.y) as f32;
                let mut x = layout.content_origin.x
                    + line.alignment_offset(layout.text_align, layout.content_width)
                    - Pixels::from(map.scroll_pixel_position.x);
                let mut start = None;
                let mut kind = 0;
                let mut end = x;
                // Screen-space glyph coordinates already include folds, wraps, inlays and font zoom.
                for fragment in &line.fragments {
                    match fragment {
                        LineFragment::Text(shaped) => {
                            let content = shaped.text.trim_start();
                            if !content.is_empty() {
                                if start.is_none() {
                                    kind = classify(content);
                                }
                                start.get_or_insert_with(|| {
                                    let indent = shaped.text.len() - content.len();
                                    if indent == 0 {
                                        x
                                    } else {
                                        x + shaped.x_for_index(indent)
                                    }
                                });
                                let end_index = shaped.text.trim_end().len();
                                end = if end_index == shaped.text.len() {
                                    x + shaped.width
                                } else {
                                    x + shaped.x_for_index(end_index)
                                };
                            }
                            x += shaped.width;
                        }
                        LineFragment::Element { size, .. } => {
                            start.get_or_insert(x);
                            x += size.width;
                            end = x;
                        }
                    }
                }
                if let Some(left) = start {
                    spans.push(zedtrix::Span {
                        top: (top - bounds.origin.y).into(),
                        bottom: (top + map.line_height - bounds.origin.y).into(),
                        start: (left - bounds.origin.x).into(),
                        end: (end - bounds.origin.x).into(),
                        kind,
                    });
                }
            }
            window.paint_layer(|window| {
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    zedtrix::paint(
                        &self.editor,
                        &map.snapshot,
                        rain_frame,
                        bounds,
                        &spans,
                        context,
                        window,
                        cx,
                    );
                })
            });
        }
    }
}
