//! Registry for validated declarative UI contributions from installed modules.
//!
//! Contributions are keyed by stable module ID. Screen identifiers are scoped
//! to their owning module so unrelated modules can safely use the same names.

use crate::module_system::protocol::{UiContribution, UiScreen};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct UiContributionRegistry {
    contributions: BTreeMap<String, UiContribution>,
}

impl UiContributionRegistry {
    /// Validate before changing registry state. A failed refresh leaves the
    /// previously registered contribution intact.
    pub fn register(&mut self, contribution: UiContribution) -> Result<(), &'static str> {
        contribution.validate(&contribution.module_id)?;
        self.contributions
            .insert(contribution.module_id.clone(), contribution);
        Ok(())
    }

    pub fn remove(&mut self, module_id: &str) -> Option<UiContribution> {
        self.contributions.remove(module_id)
    }

    pub fn get(&self, module_id: &str) -> Option<&UiContribution> {
        self.contributions.get(module_id)
    }

    pub fn screen(&self, module_id: &str, screen_id: &str) -> Option<&UiScreen> {
        self.get(module_id)?
            .screens
            .iter()
            .find(|screen| screen.id == screen_id)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &UiContribution)> {
        self.contributions
            .iter()
            .map(|(module_id, contribution)| (module_id.as_str(), contribution))
    }

    pub fn is_empty(&self) -> bool {
        self.contributions.is_empty()
    }

    pub fn len(&self) -> usize {
        self.contributions.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::module_system::protocol::{UiNode, UiScreen};

    fn contribution(module_id: &str, title: &str) -> UiContribution {
        UiContribution {
            schema_version: 1,
            module_id: module_id.into(),
            screens: vec![UiScreen {
                id: "home".into(),
                title: title.into(),
                nodes: vec![UiNode::Text {
                    id: "intro".into(),
                    text: title.into(),
                }],
            }],
        }
    }

    #[test]
    fn stores_multiple_modules_with_module_scoped_screen_ids() {
        let mut registry = UiContributionRegistry::default();
        registry.register(contribution("io.example.alpha", "Alpha")).unwrap();
        registry.register(contribution("io.example.beta", "Beta")).unwrap();

        assert_eq!(registry.len(), 2);
        assert_eq!(registry.screen("io.example.alpha", "home").unwrap().title, "Alpha");
        assert_eq!(registry.screen("io.example.beta", "home").unwrap().title, "Beta");
    }

    #[test]
    fn invalid_refresh_does_not_replace_existing_contribution() {
        let mut registry = UiContributionRegistry::default();
        registry.register(contribution("io.example.alpha", "Original")).unwrap();

        let mut invalid = contribution("io.example.alpha", "Replacement");
        invalid.module_id = "io.example.other".into();
        assert!(registry.register(invalid).is_err());

        assert_eq!(
            registry.get("io.example.alpha").unwrap().screens[0].title,
            "Original"
        );
    }

    #[test]
    fn refresh_replaces_only_the_matching_module() {
        let mut registry = UiContributionRegistry::default();
        registry.register(contribution("io.example.alpha", "Old")).unwrap();
        registry.register(contribution("io.example.beta", "Beta")).unwrap();
        registry.register(contribution("io.example.alpha", "New")).unwrap();

        assert_eq!(registry.len(), 2);
        assert_eq!(registry.screen("io.example.alpha", "home").unwrap().title, "New");
        assert_eq!(registry.screen("io.example.beta", "home").unwrap().title, "Beta");
    }

    #[test]
    fn removal_is_scoped_to_one_module() {
        let mut registry = UiContributionRegistry::default();
        registry.register(contribution("io.example.alpha", "Alpha")).unwrap();
        registry.register(contribution("io.example.beta", "Beta")).unwrap();

        assert!(registry.remove("io.example.alpha").is_some());
        assert!(registry.get("io.example.alpha").is_none());
        assert!(registry.get("io.example.beta").is_some());
    }
}
