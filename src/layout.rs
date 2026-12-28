//! Pure responsive layout engine for proportional thumbnails and vertical scrolling.
//! Contains ZERO `unsafe` or Win32 code so it is 100% unit-testable anywhere.

#[derive(Debug, Clone, Copy)]
pub struct LayoutInput {
    pub container_width: i32,
    pub container_height: i32,
    pub padding: i32,       // e.g., 8px * dpi_scale
    pub gap: i32,           // e.g., 8px * dpi_scale
    pub slot_header_h: i32, // e.g., 22px * dpi_scale
    pub min_thumb_h: i32,   // e.g., 90px * dpi_scale (RF04)
    pub scroll_offset: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotRect {
    pub slot_x: i32,
    pub slot_y: i32,
    pub slot_w: i32,
    pub slot_h: i32,
    pub thumb_x: i32,
    pub thumb_y: i32,
    pub thumb_w: i32,
    pub thumb_h: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutOutput {
    pub slots: Vec<SlotRect>,
    pub total_content_height: i32,
    pub max_scroll: i32,
    pub effective_scroll: i32,
    pub needs_scroll: bool,
}

/// Computes `ratio = height / width`, defaulting to 16:9 if source dimensions are invalid.
fn safe_aspect_ratio(src_w: i32, src_h: i32) -> f64 {
    if src_w <= 0 || src_h <= 0 {
        9.0 / 16.0
    } else {
        (src_h as f64) / (src_w as f64)
    }
}

/// Calculates slot and thumbnail rectangles across the 3 responsive regimes:
/// - Regime A: All ideal thumbnails fit vertically without compression.
/// - Regime B: Total ideal height exceeds available space -> compress proportionally
///   while preserving each window's exact aspect ratio (horizontally centered).
/// - Regime C: Even compressed thumbnails reach `min_thumb_h` -> lock floor and
///   enable smooth vertical scrolling.
pub fn compute_layout(input: &LayoutInput, source_sizes: &[(i32, i32)]) -> LayoutOutput {
    let n = source_sizes.len();
    if n == 0 {
        return LayoutOutput {
            slots: Vec::new(),
            total_content_height: 0,
            max_scroll: 0,
            effective_scroll: 0,
            needs_scroll: false,
        };
    }

    let padding = input.padding.max(0);
    let gap = input.gap.max(0);
    let slot_header_h = input.slot_header_h.max(0);
    let min_thumb_h = input.min_thumb_h.max(1);
    let container_h = input.container_height.max(1);
    let avail_w = (input.container_width - 2 * padding).max(1);
    // Keep 2px inner margin on left/right/bottom (and top when header is hidden)
    // so the 2px active focus border is never occluded by DWM composition.
    let inner_border = 2;
    let top_inset = if slot_header_h > 0 {
        slot_header_h
    } else {
        inner_border
    };
    let max_thumb_w = (avail_w - 2 * inner_border).max(1);

    let ratios: Vec<f64> = source_sizes
        .iter()
        .map(|&(w, h)| safe_aspect_ratio(w, h))
        .collect();

    let min_ideal_h = 36.min(max_thumb_w * 2);
    let max_ideal_h = (max_thumb_w * 2).max(min_ideal_h);
    let ideal_heights: Vec<i32> = ratios
        .iter()
        .map(|&ratio| {
            let h = (max_thumb_w as f64 * ratio).round() as i32;
            h.clamp(min_ideal_h, max_ideal_h)
        })
        .collect();

    let fixed_overhead =
        padding * 2 + (n as i32) * (top_inset + inner_border) + ((n as i32) - 1) * gap;
    let total_ideal_thumb_h: i32 = ideal_heights.iter().sum();
    let avail_thumb_h = container_h - fixed_overhead;

    let thumb_dims: Vec<(i32, i32)> = if total_ideal_thumb_h <= avail_thumb_h {
        // Regime A: fits cleanly at full slot width.
        ratios
            .iter()
            .zip(ideal_heights.iter())
            .map(|(&ratio, &ideal_h)| {
                let h = ideal_h.max(1);
                let w = ((h as f64) / ratio).round() as i32;
                (w.clamp(1, max_thumb_w), h)
            })
            .collect()
    } else {
        // Regime B / C: compress proportionally down to `min_thumb_h`.
        let scale = if total_ideal_thumb_h > 0 && avail_thumb_h > 0 {
            (avail_thumb_h as f64) / (total_ideal_thumb_h as f64)
        } else {
            0.0
        };
        ratios
            .iter()
            .zip(ideal_heights.iter())
            .map(|(&ratio, &ideal_h)| {
                let scaled_h = (ideal_h as f64 * scale).round() as i32;
                let h = scaled_h.max(min_thumb_h);
                let w = ((h as f64) / ratio).round() as i32;
                if w > max_thumb_w {
                    // Respect width limit first while keeping aspect ratio.
                    let clamped_w = max_thumb_w;
                    let clamped_h = ((clamped_w as f64) * ratio).round() as i32;
                    (clamped_w, clamped_h.clamp(1, h))
                } else {
                    (w.max(1), h)
                }
            })
            .collect()
    };

    let total_content_height = fixed_overhead + thumb_dims.iter().map(|&(_, h)| h).sum::<i32>();
    let max_scroll = (total_content_height - container_h).max(0);
    let needs_scroll = max_scroll > 0;
    let effective_scroll = input.scroll_offset.clamp(0, max_scroll);

    let mut y = padding - effective_scroll;
    let mut slots = Vec::with_capacity(n);

    for (thumb_w, thumb_h) in thumb_dims {
        let slot_h = top_inset + thumb_h + inner_border;
        let thumb_x = inner_border + ((max_thumb_w - thumb_w) / 2).max(0);
        let thumb_y = top_inset;

        slots.push(SlotRect {
            slot_x: padding,
            slot_y: y,
            slot_w: avail_w,
            slot_h,
            thumb_x,
            thumb_y,
            thumb_w,
            thumb_h,
        });

        y += slot_h + gap;
    }

    LayoutOutput {
        slots,
        total_content_height,
        max_scroll,
        effective_scroll,
        needs_scroll,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_input(width: i32, height: i32) -> LayoutInput {
        LayoutInput {
            container_width: width,
            container_height: height,
            padding: 8,
            gap: 8,
            slot_header_h: 22,
            min_thumb_h: 90,
            scroll_offset: 0,
        }
    }

    #[test]
    fn empty_list_returns_zero_content() {
        let out = compute_layout(&base_input(260, 800), &[]);
        assert!(out.slots.is_empty());
        assert_eq!(out.total_content_height, 0);
        assert_eq!(out.max_scroll, 0);
        assert!(!out.needs_scroll);
    }

    #[test]
    fn regime_a_fits_two_landscape_windows() {
        let out = compute_layout(&base_input(260, 800), &[(1920, 1080), (1920, 1080)]);
        assert_eq!(out.slots.len(), 2);
        assert!(!out.needs_scroll);
        assert_eq!(out.max_scroll, 0);

        let s0 = out.slots[0];
        let s1 = out.slots[1];
        assert_eq!(s0.slot_x, 8);
        assert_eq!(s0.slot_y, 8);
        assert_eq!(s0.slot_w, 244);
        assert_eq!(s0.thumb_y, 22);
        assert_eq!(s0.thumb_w, 240);
        // 240 * 9/16 = 135
        assert!((s0.thumb_h - 135).abs() <= 1);
        assert_eq!(s1.slot_y, s0.slot_y + s0.slot_h + 8);
    }

    #[test]
    fn regime_b_compresses_proportionally_preserving_aspect_ratio() {
        // 4 windows of 16:9 in a 560px tall container -> ideal is ~4 * 136 = 544px + overhead > 560
        let input = base_input(260, 560);
        let out = compute_layout(
            &input,
            &[(1920, 1080), (1920, 1080), (1920, 1080), (1920, 1080)],
        );
        assert_eq!(out.slots.len(), 4);
        assert!(!out.needs_scroll);

        for slot in &out.slots {
            assert!(slot.thumb_h >= input.min_thumb_h);
            assert!(slot.thumb_h < 136);
            let ratio = slot.thumb_w as f64 / slot.thumb_h as f64;
            let expected = 16.0 / 9.0;
            assert!((ratio - expected).abs() < 0.08, "ratio drifted: {ratio}");
            // Centered horizontally inside slot
            assert!(slot.thumb_x >= 1);
        }
    }

    #[test]
    fn regime_c_activates_scroll_at_min_thumb_height() {
        let input = LayoutInput {
            scroll_offset: 120,
            ..base_input(260, 600)
        };
        let sizes = vec![(1920, 1080); 10];
        let out = compute_layout(&input, &sizes);

        assert!(out.needs_scroll);
        assert!(out.max_scroll > 0);
        assert_eq!(out.effective_scroll, 120);
        assert_eq!(out.slots[0].slot_y, 8 - 120);
        for slot in &out.slots {
            assert_eq!(slot.thumb_h, input.min_thumb_h);
        }
    }

    #[test]
    fn scroll_offset_is_clamped() {
        let input = LayoutInput {
            scroll_offset: 99_999,
            ..base_input(260, 400)
        };
        let out = compute_layout(&input, &[(1920, 1080); 8]);
        assert!(out.needs_scroll);
        assert_eq!(out.effective_scroll, out.max_scroll);
    }

    #[test]
    fn portrait_and_landscape_mixed_ratios() {
        let out = compute_layout(&base_input(260, 900), &[(800, 1200), (1920, 1080)]);
        assert_eq!(out.slots.len(), 2);
        // Portrait window should be taller than landscape window.
        assert!(out.slots[0].thumb_h > out.slots[1].thumb_h);
    }

    #[test]
    fn zero_source_size_does_not_panic_or_divide_by_zero() {
        let out = compute_layout(&base_input(260, 600), &[(0, 0), (-10, 500), (1920, 0)]);
        assert_eq!(out.slots.len(), 3);
        for slot in &out.slots {
            assert!(slot.thumb_w > 0);
            assert!(slot.thumb_h > 0);
        }
    }
}
