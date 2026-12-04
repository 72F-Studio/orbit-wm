// SPDX-License-Identifier: GPL-3.0-only

//! Per-app window rules, for the window and the command line alike.

use cosmic_comp_config::{
    ForceGlassRule, LiquidGlassConfig, OpacityRule, ScrollingConfig, WidthRule,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleKind {
    Width,
    Opacity,
    /// Blur (or glass) behind an app's windows. Lives in `liquid_glass`.
    Blur,
}

impl RuleKind {
    pub fn range(self) -> (f64, f64) {
        match self {
            RuleKind::Width => (ScrollingConfig::MIN_COLUMN_WIDTH, 1.0),
            RuleKind::Opacity => (ScrollingConfig::MIN_WINDOW_OPACITY, 1.0),
            RuleKind::Blur => LiquidGlassConfig::FORCE_OPACITY_RANGE,
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "width" => Some(RuleKind::Width),
            "opacity" => Some(RuleKind::Opacity),
            "blur" => Some(RuleKind::Blur),
            _ => None,
        }
    }

    /// One rule per app: adding again replaces the old value.
    pub fn add(
        self,
        scrolling: &mut ScrollingConfig,
        glass: &mut LiquidGlassConfig,
        app_id: String,
        value: f64,
    ) {
        self.remove(scrolling, glass, &app_id);
        match self {
            RuleKind::Width => scrolling.width_rules.push(WidthRule {
                app_id,
                width: value,
            }),
            RuleKind::Opacity => scrolling.opacity_rules.push(OpacityRule {
                app_id,
                opacity: value,
            }),
            RuleKind::Blur => glass.force_rules.push(ForceGlassRule {
                app_id,
                opacity: value,
            }),
        }
    }

    /// Whether there was a rule to remove.
    pub fn remove(
        self,
        scrolling: &mut ScrollingConfig,
        glass: &mut LiquidGlassConfig,
        app_id: &str,
    ) -> bool {
        fn drop_from<T>(rules: &mut Vec<T>, id: impl Fn(&T) -> &str, app_id: &str) -> bool {
            let before = rules.len();
            rules.retain(|r| !id(r).eq_ignore_ascii_case(app_id));
            rules.len() != before
        }
        match self {
            RuleKind::Width => drop_from(&mut scrolling.width_rules, |r| &r.app_id, app_id),
            RuleKind::Opacity => drop_from(&mut scrolling.opacity_rules, |r| &r.app_id, app_id),
            RuleKind::Blur => drop_from(&mut glass.force_rules, |r| &r.app_id, app_id),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_rule_per_app_whatever_its_case() {
        let (mut s, mut g) = (ScrollingConfig::default(), LiquidGlassConfig::default());
        for kind in [RuleKind::Width, RuleKind::Opacity, RuleKind::Blur] {
            kind.add(&mut s, &mut g, "org.App".into(), 0.5);
            kind.add(&mut s, &mut g, "org.app".into(), 0.6);
        }
        assert_eq!(s.width_rules.len(), 1);
        assert_eq!(s.width_rules[0].width, 0.6);
        assert_eq!(s.opacity_rules.len(), 1);
        assert_eq!(g.force_rules.len(), 1);
        assert!(RuleKind::Blur.remove(&mut s, &mut g, "ORG.APP"));
        assert!(!RuleKind::Blur.remove(&mut s, &mut g, "ORG.APP"));
        assert_eq!(s.width_rules.len(), 1);
    }
}
