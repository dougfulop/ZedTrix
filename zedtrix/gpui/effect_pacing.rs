// ZedTrix, 2026-12-16. See zedtrix/gpui/README.md.
use std::time::Duration;

pub(crate) const INPUT_GRACE: Duration = Duration::from_millis(150);

// Compute the fastest requested rate across all active panes. A foreground
// sprite keeps its own cadence even when the rain would otherwise run slower.
pub(crate) fn during_input(
    effects: impl Iterator<Item = (Duration, Option<Duration>)>,
    sprite_interval: impl FnOnce() -> Option<Duration>,
) -> Option<Duration> {
    let interval = effects
        .map(|(regular, limited)| regular.max(limited.unwrap_or_default()))
        .min()?;
    Some(sprite_interval().map_or(interval, |sprite| sprite.min(interval)))
}

pub(crate) fn animation_limit(
    regular: Option<Duration>,
    interactive: Option<Duration>,
    has_other_demand: bool,
) -> Option<Duration> {
    interactive
        .or(regular)
        .filter(|interval| !has_other_demand && !interval.is_zero())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: Duration = Duration::ZERO;
    const READING: Duration = Duration::from_millis(33);
    const PRIORITY: Duration = Duration::from_millis(83);

    #[test]
    fn every_cached_pane_yields_and_idle_max_has_no_cap() {
        let panes = [(FULL, Some(PRIORITY)), (READING, Some(PRIORITY))];
        let input = during_input(panes.into_iter(), || None);
        assert_eq!(input, Some(PRIORITY));
        assert_eq!(animation_limit(Some(FULL), input, false), Some(PRIORITY));
        assert_eq!(animation_limit(Some(FULL), None, false), None);
        assert_eq!(animation_limit(Some(READING), None, false), Some(READING));
    }

    #[test]
    fn input_never_holds_back_an_editor_frame() {
        for rate in [None, Some(FULL), Some(READING), Some(PRIORITY)] {
            assert_eq!(animation_limit(rate, Some(PRIORITY), true), None);
            assert_eq!(animation_limit(rate, None, true), None);
        }
    }

    #[test]
    fn ordinary_animations_and_opt_out_still_win() {
        let effects = [(FULL, Some(PRIORITY))];
        assert_eq!(
            during_input(effects.into_iter(), || Some(READING)),
            Some(READING)
        );
        assert_eq!(during_input(effects.into_iter(), || Some(FULL)), Some(FULL));
        assert_eq!(
            during_input([(FULL, None)].into_iter(), || None),
            Some(FULL)
        );
        assert_eq!(
            during_input([(PRIORITY, Some(READING))].into_iter(), || None),
            Some(PRIORITY)
        );
        assert_eq!(during_input(std::iter::empty(), || Some(FULL)), None);
    }
}
