//! The five common rules that are always on screen. Each is the first rule of
//! its kind in the list; the list itself stays the only record of what applies.

use rn_core::{Action, ExtensionMode, Numbering, Occurrence, Position, Rule};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Card {
    Replace,
    Remove,
    Insert,
    Number,
    Extension,
}

impl Card {
    /// The order they first appear in, which is the order they apply: change
    /// the existing text, then add to it.
    pub const ALL: [Card; 5] = [
        Card::Replace,
        Card::Remove,
        Card::Insert,
        Card::Number,
        Card::Extension,
    ];

    pub fn of(action: &Action) -> Option<Card> {
        match action {
            Action::Replace { .. } => Some(Card::Replace),
            Action::RemoveText { .. } | Action::Delete { .. } => Some(Card::Remove),
            Action::AddText { .. } => Some(Card::Insert),
            Action::Number { .. } => Some(Card::Number),
            Action::Extension { .. } => Some(Card::Extension),
            _ => None,
        }
    }

    pub fn default_action(self) -> Action {
        match self {
            Card::Replace => Action::Replace {
                find: String::new(),
                replace: String::new(),
                case_sensitive: false,
                occurrence: Occurrence::All,
            },
            Card::Remove => Action::RemoveText {
                text: String::new(),
                case_sensitive: false,
            },
            Card::Insert => Action::AddText {
                text: String::new(),
                position: Position::Start,
            },
            Card::Number => Action::Number {
                start: 1,
                step: 1,
                padding: 3,
                separator: "_".into(),
                position: Position::End,
                per_folder: false,
                numbering: Numbering::default(),
            },
            Card::Extension => Action::Extension {
                mode: ExtensionMode::Lower,
                value: String::new(),
            },
        }
    }

    /// How it first appears: on screen but switched off.
    pub fn default_rule(self) -> Rule {
        Rule {
            enabled: false,
            ..Rule::new(self.default_action())
        }
    }
}

pub fn default_rules() -> Vec<Rule> {
    Card::ALL.into_iter().map(Card::default_rule).collect()
}

/// Whether `rules[index]` is a card, as opposed to an additional rule.
pub fn is_card(rules: &[Rule], index: usize) -> bool {
    let Some(kind) = rules.get(index).and_then(|r| Card::of(&r.action)) else {
        return false;
    };
    rules[..index]
        .iter()
        .all(|r| Card::of(&r.action) != Some(kind))
}

/// Adds any missing card, switched off, at the end of the list.
pub fn ensure_cards(rules: &mut Vec<Rule>) {
    for card in Card::ALL {
        if !rules.iter().any(|r| Card::of(&r.action) == Some(card)) {
            rules.push(card.default_rule());
        }
    }
}

/// Whether `rules[index]` is a card nobody has filled in.
pub fn is_untouched(rules: &[Rule], index: usize) -> bool {
    is_card(rules, index)
        && Card::of(&rules[index].action).is_some_and(|c| rules[index] == c.default_rule())
}

/// Where a rule that is switched on and does exactly this is in the list.
pub fn position_of(rules: &[Rule], rule: &Rule) -> Option<usize> {
    rules
        .iter()
        .position(|r| r.enabled && r.target == rule.target && r.action == rule.action)
}

/// Puts a rule where it belongs among the others, unless it is there already.
/// It takes the place of an empty card of its kind.
pub fn place(rules: &mut Vec<Rule>, rule: Rule) {
    if position_of(rules, &rule).is_some() {
        return;
    }
    drop_untouched(rules, &rule);
    let stage = rule.action.stage();
    let at = rules
        .iter()
        .position(|r| r.action.stage() > stage)
        .unwrap_or(rules.len());
    rules.insert(at, rule);
}

/// Adds rules that act on the result of all the others.
pub fn append(rules: &mut Vec<Rule>, new: Vec<Rule>) {
    for rule in new {
        drop_untouched(rules, &rule);
        rules.push(rule);
    }
}

/// Adds rules that act before all the others.
pub fn prepend(rules: &mut Vec<Rule>, new: Vec<Rule>) {
    for (at, rule) in new.into_iter().enumerate() {
        drop_untouched(rules, &rule);
        rules.insert(at, rule);
    }
}

fn drop_untouched(rules: &mut Vec<Rule>, rule: &Rule) {
    let kind = Card::of(&rule.action);
    if let Some(i) = (0..rules.len())
        .find(|&i| kind.is_some() && Card::of(&rules[i].action) == kind && is_untouched(rules, i))
    {
        rules.remove(i);
    }
}

/// Takes a rule out again. If it had taken a card's place, the empty card
/// returns.
pub fn withdraw(rules: &mut Vec<Rule>, rule: &Rule) {
    if let Some(at) = position_of(rules, rule) {
        remove(rules, at);
    }
}

pub fn remove(rules: &mut Vec<Rule>, at: usize) {
    let removed = rules.remove(at);
    if let Some(card) = Card::of(&removed.action)
        && !rules.iter().any(|r| Card::of(&r.action) == Some(card))
    {
        let empty = card.default_rule();
        let stage = empty.action.stage();
        let at = rules
            .iter()
            .position(|r| r.action.stage() > stage)
            .unwrap_or(rules.len());
        rules.insert(at, empty);
    }
}

/// What a preset should hold: every rule except cards nobody has touched.
pub fn configured(rules: &[Rule]) -> Vec<Rule> {
    rules
        .iter()
        .enumerate()
        .filter(|(i, rule)| match Card::of(&rule.action) {
            Some(card) if is_card(rules, *i) => **rule != card.default_rule(),
            _ => true,
        })
        .map(|(_, rule)| rule.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_cards_start_switched_off() {
        let rules = default_rules();
        assert_eq!(rules.len(), 5);
        assert!(rules.iter().all(|r| !r.enabled));
        assert!((0..5).all(|i| is_card(&rules, i)));
        assert!(configured(&rules).is_empty());
    }

    #[test]
    fn tools_go_where_they_belong_and_leave_no_trace() {
        let extension = Rule::new(Action::Extension {
            mode: ExtensionMode::Unify,
            value: String::new(),
        });
        let trim = Rule::new(Action::TrimDigits {
            start: true,
            end: false,
            separators: true,
        });
        let mut rules = default_rules();
        place(&mut rules, extension.clone());
        place(&mut rules, trim.clone());
        place(&mut rules, trim.clone());
        // The extension card was filled in, not doubled.
        assert_eq!(rules.len(), 6);
        assert_eq!(configured(&rules), [trim.clone(), extension.clone()]);
        assert_eq!(position_of(&rules, &trim), Some(2), "after removing text");

        withdraw(&mut rules, &extension);
        withdraw(&mut rules, &trim);
        assert_eq!(rules, default_rules());
    }

    #[test]
    fn edits_act_before_or_after_everything_else() {
        let remove = |text: &str| {
            Rule::new(Action::RemoveText {
                text: text.into(),
                case_sensitive: true,
            })
        };
        let mut rules = default_rules();
        append(&mut rules, vec![remove("a")]);
        append(&mut rules, vec![remove("b")]);
        prepend(&mut rules, vec![remove("c"), remove("d")]);
        assert_eq!(
            configured(&rules),
            [remove("c"), remove("d"), remove("a"), remove("b")]
        );
        assert_eq!(rules.len(), 4 + 4, "one card gave way");
    }

    #[test]
    fn a_loaded_list_keeps_its_order_and_gains_the_missing_cards() {
        let insert = Rule::new(Action::AddText {
            text: "a".into(),
            position: Position::End,
        });
        let delete = Rule::new(Action::Delete {
            skip: 0,
            count: 1,
            from_end: false,
        });
        let second = Rule::new(Action::AddText {
            text: "b".into(),
            position: Position::End,
        });
        let mut rules = vec![insert.clone(), delete.clone(), second.clone()];
        ensure_cards(&mut rules);
        assert_eq!(rules.len(), 6);
        assert_eq!(rules[..3], [insert.clone(), delete.clone(), second.clone()]);
        // Either way of removing counts as the remove card; a second insert
        // is an additional rule.
        assert!(is_card(&rules, 0) && is_card(&rules, 1) && !is_card(&rules, 2));
        assert_eq!(configured(&rules), [insert, delete, second]);
    }
}
