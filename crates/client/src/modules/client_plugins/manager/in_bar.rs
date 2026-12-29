use plugins::actions::{Action, Place};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InBar {
    ItsIcons,
    Opener(usize),
}

fn is_opened_by_the_player(action: &Action) -> bool {
    let is_window = |place: &Place| matches!(place, Place::Window { .. });
    action.parameters.is_empty() && action.places.iter().any(is_window) && !action.places.iter().all(is_window)
}

impl InBar {
    pub fn of(actions: &[Action]) -> Option<Self> {
        let has = |action: &Action, is: fn(&Place) -> bool| action.places.iter().any(is);
        if actions.iter().any(|action| has(action, |place| matches!(place, Place::Toolbar { .. }))) {
            return Some(Self::ItsIcons);
        }
        let window = actions.iter().position(is_opened_by_the_player);
        window.or_else(|| actions.iter().position(|action| has(action, |place| *place == Place::Settings))).map(Self::Opener)
    }

    pub fn is_usual(self) -> bool {
        self == Self::ItsIcons
    }
}

#[cfg(test)]
mod tests {
    use plugins::actions::{Asks, Parameter};
    use plugins::ui::Image;

    use super::*;

    fn action(places: Vec<Place>) -> Action {
        Action { places: places.into(), ..Action::default() }
    }

    fn window() -> Place {
        Place::Window { title: "Notes".into(), width: 200, height: 0, is_resizable: false }
    }

    #[test]
    fn a_plugin_without_an_icon_opens_its_window_and_then_its_settings() {
        let (command, inner) = (|| action(vec![Place::Command("notes".into())]), || action(vec![window()]));
        let opened = || action(vec![window(), Place::Command("notes".into())]);
        let settings = || action(vec![Place::Settings]);
        let toolbar = action(vec![Place::Toolbar { icon: Image::own("icon.png"), tip: "Notes".into() }]);
        assert_eq!(InBar::of(&[settings(), inner(), opened()]), Some(InBar::Opener(2)));
        assert_eq!(
            InBar::of(&[command(), inner(), settings()]),
            Some(InBar::Opener(2)),
            "the window that another one opens does not count"
        );
        assert_eq!(InBar::of(&[command(), inner()]), None);
        assert_eq!(InBar::of(&[opened(), toolbar]), Some(InBar::ItsIcons));
        let about = Parameter { name: "user".into(), asks: Asks::User, is_optional: false };
        assert_eq!(InBar::of(&[Action { parameters: vec![about].into(), ..opened() }]), None, "it would not know about whom");
    }
}
