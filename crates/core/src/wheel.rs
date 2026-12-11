//! Pure radial wheel geometry, spin planning, and game sorting for the radial wheel.

use crate::models::ItemConfig;
use std::f64::consts::PI;

// Interaction envelope kept in parity with the established wheel behavior.
const HIT_TEST_OUTER_TOLERANCE: f64 = 64.0;
const FRANCHISE_INNER_TOLERANCE: f64 = 6.0;
const FRANCHISE_OUTER_TOLERANCE: f64 = 62.0;
const FAN_DEGREES_PER_CHILD: f64 = 11.0;
const MINIMUM_FAN_DEGREES: f64 = 26.0;
const MAXIMUM_FAN_DEGREES: f64 = 68.0;

pub struct WheelGeometry;

impl WheelGeometry {
    pub fn polar(cx: f64, cy: f64, r: f64, degrees: f64) -> (f64, f64) {
        let rad = degrees * PI / 180.0;
        (cx + r * rad.cos(), cy + r * rad.sin())
    }

    pub fn slice_span(count: i32) -> f64 {
        if count <= 0 {
            360.0
        } else {
            360.0 / f64::from(count)
        }
    }

    pub fn slice_center_angle(index: i32, count: i32) -> f64 {
        if count <= 0 {
            -90.0
        } else {
            -90.0 + f64::from(index) * (360.0 / f64::from(count))
        }
    }

    pub fn hit_test(
        px: f64,
        py: f64,
        cx: f64,
        cy: f64,
        count: i32,
        dead_zone: f64,
        outer_radius: f64,
    ) -> i32 {
        // BUG-050: non-finite geometry is "no hit", never slice 0 via a
        // NaN comparison + saturating float-to-int cast.
        if ![px, py, cx, cy, dead_zone, outer_radius]
            .iter()
            .all(|v| v.is_finite())
        {
            return -1;
        }
        let dx = px - cx;
        let dy = py - cy;
        let dist = (dx * dx + dy * dy).sqrt();
        if count <= 0 || dist < dead_zone || dist > outer_radius + HIT_TEST_OUTER_TOLERANCE {
            return -1;
        }
        let a = dy.atan2(dx) * 180.0 / PI;
        let slice_span = 360.0 / f64::from(count);
        let mut rel = (a + 90.0 + slice_span * 0.5) % 360.0;
        if !rel.is_finite() {
            return -1;
        }
        if rel < 0.0 {
            rel += 360.0;
        }
        ((rel / slice_span) as i32).rem_euclid(count)
    }

    pub fn fan_span(child_count: i32) -> f64 {
        (f64::from(child_count) * FAN_DEGREES_PER_CHILD)
            .clamp(MINIMUM_FAN_DEGREES, MAXIMUM_FAN_DEGREES)
    }

    pub fn fan_child_angle(parent_angle: f64, fan: f64, m: i32, j: i32) -> f64 {
        if m <= 0 || !parent_angle.is_finite() || !fan.is_finite() {
            return parent_angle;
        }
        parent_angle - fan * 0.5 + ((f64::from(j) + 0.5) * fan / f64::from(m))
    }

    pub fn try_franchise_hit(
        px: f64,
        py: f64,
        cx: f64,
        cy: f64,
        count: i32,
        franchise_counts: &[i32],
        outer_radius: f64,
    ) -> Option<(i32, i32)> {
        if count <= 0 || franchise_counts.len() < count as usize {
            return None;
        }

        let dx = px - cx;
        let dy = py - cy;
        let distance = (dx * dx + dy * dy).sqrt();
        if distance < outer_radius + FRANCHISE_INNER_TOLERANCE
            || distance > outer_radius + FRANCHISE_OUTER_TOLERANCE
        {
            return None;
        }

        let angle = dy.atan2(dx) * 180.0 / PI;
        let span = 360.0 / f64::from(count);
        let mut relative = (angle + 90.0 + span * 0.5) % 360.0;
        if relative < 0.0 {
            relative += 360.0;
        }
        let parent = ((relative / span) as i32) % count;
        let children = franchise_counts[parent as usize];
        if children <= 0 {
            return None;
        }

        let fan = Self::fan_span(children);
        let fan_start = Self::slice_center_angle(parent, count) - fan * 0.5;
        let mut offset = ((angle - fan_start) % 360.0 + 360.0) % 360.0;
        if offset > 180.0 {
            offset -= 360.0;
        }
        if offset < 0.0 || offset > fan {
            return None;
        }

        let mut child = (offset / (fan / f64::from(children))) as i32;
        if child >= children {
            child = children - 1;
        }
        Some((parent, child))
    }

    pub fn is_center(px: f64, py: f64, cx: f64, cy: f64, center_radius: f64) -> bool {
        let dx = px - cx;
        let dy = py - cy;
        dx * dx + dy * dy <= center_radius * center_radius
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpinStep {
    pub slice_index: usize,
    pub delay_seconds: f64,
    pub cumulative_seconds: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpinPlan {
    pub target_slice: usize,
    pub steps: Vec<SpinStep>,
    pub total_duration_seconds: f64,
}

pub struct SpinPlanner;

impl SpinPlanner {
    pub const DEFAULT_DURATION_SECONDS: f64 = 2.8;
    pub const DEFAULT_FULL_REVOLUTIONS: usize = 2;

    pub fn plan_spin(slice_count: usize, target_slice: usize, total_duration: f64) -> SpinPlan {
        // BUG-050: sanitize duration (NaN/negative/huge) once for every
        // branch, and use saturating hop arithmetic.
        let total_duration = if total_duration.is_finite() && total_duration >= 0.0 {
            total_duration.min(60.0)
        } else {
            Self::DEFAULT_DURATION_SECONDS
        };
        if slice_count == 0 {
            return SpinPlan {
                target_slice: 0,
                steps: Vec::new(),
                total_duration_seconds: 0.0,
            };
        }
        if slice_count == 1 {
            return SpinPlan {
                target_slice: 0,
                steps: vec![SpinStep {
                    slice_index: 0,
                    delay_seconds: total_duration,
                    cumulative_seconds: total_duration,
                }],
                total_duration_seconds: total_duration,
            };
        }
        let target = target_slice % slice_count;
        let mut total_hops = Self::DEFAULT_FULL_REVOLUTIONS
            .saturating_mul(slice_count)
            .saturating_add(target)
            .saturating_add(1);
        if total_hops < slice_count.saturating_mul(2) {
            total_hops = total_hops.saturating_add(slice_count);
        }
        let mut raw_weights = Vec::with_capacity(total_hops);
        let mut weight_sum = 0.0;
        for k in 0..total_hops {
            let progress = k as f64 / (total_hops - 1) as f64;
            let w = 0.12 + 0.88 * progress.powi(3);
            raw_weights.push(w);
            weight_sum += w;
        }
        let mut steps = Vec::with_capacity(total_hops);
        let mut cumulative = 0.0;
        for (k, w) in raw_weights.iter().enumerate() {
            let delay = (w / weight_sum) * total_duration;
            cumulative += delay;
            steps.push(SpinStep {
                slice_index: k % slice_count,
                delay_seconds: delay,
                cumulative_seconds: cumulative,
            });
        }
        SpinPlan {
            target_slice: target,
            steps,
            total_duration_seconds: cumulative,
        }
    }
}

pub struct GameSorter;

impl GameSorter {
    pub fn sort_items<FP, FL>(
        items: &[ItemConfig],
        is_pinned: FP,
        last_played_ts: FL,
    ) -> Vec<ItemConfig>
    where
        FP: Fn(&str) -> bool,
        FL: Fn(&str) -> Option<i64>,
    {
        // BUG-050: snapshot closure results once per item. Calling
        // impure/expensive closures inside the comparator can make
        // comparisons inconsistent (and is O(n log n) closure calls).
        let keys: Vec<(bool, i64, String)> = items
            .iter()
            .map(|item| {
                let key = item
                    .unique_id
                    .as_deref()
                    .or(item.label.as_deref())
                    .unwrap_or("");
                (
                    is_pinned(key),
                    last_played_ts(key).unwrap_or(i64::MIN),
                    item.label.as_deref().unwrap_or("").to_lowercase(),
                )
            })
            .collect();
        let mut order: Vec<usize> = (0..items.len()).collect();
        order.sort_by(|&a, &b| {
            keys[b]
                .0
                .cmp(&keys[a].0)
                .then_with(|| keys[b].1.cmp(&keys[a].1))
                .then_with(|| keys[a].2.cmp(&keys[b].2))
        });
        order.into_iter().map(|i| items[i].clone()).collect()
    }
}
