//! What the block editor works on: one template rule, taken apart.

use rn_core::{Action, Block, Rule, TemplateError, parse_template, template_source};

/// Which rule the editor shows and what the user is doing with it.
#[derive(Default)]
pub(crate) struct BlockEditor {
    /// The first, second, … of the template rules.
    pub rule: usize,
    pub selected: Option<usize>,
    /// A date format being typed that is not valid yet.
    pub draft: Option<String>,
    /// A block was just added: put the cursor in its field.
    pub focus: bool,
    /// Neighbouring texts stay apart here, which a template cannot express.
    blocks: Vec<Block>,
}

impl BlockEditor {
    /// The blocks of the template as they were left, or freshly taken apart if
    /// it was changed elsewhere.
    pub fn blocks_of(&mut self, template: &str) -> Result<Vec<Block>, TemplateError> {
        if template_source(&self.blocks) != template {
            self.blocks = split(parse_template(template)?);
            self.select(None);
        }
        Ok(self.blocks.clone())
    }

    pub fn select(&mut self, block: Option<usize>) {
        if self.selected != block {
            self.draft = None;
        }
        self.selected = block;
    }

    /// Puts the edited blocks into the rules. Without a template rule one is
    /// made; without blocks it goes.
    pub fn store(&mut self, rules: &mut Vec<Rule>, blocks: Vec<Block>) {
        let template = template_source(&blocks);
        match template_rule(rules, self.rule) {
            Some(at) if blocks.is_empty() => crate::cards::remove(rules, at),
            Some(at) => {
                if let Action::Template { template: old, .. } = &mut rules[at].action {
                    *old = template;
                }
                rules[at].enabled = true;
            }
            None if blocks.is_empty() => {}
            None => {
                crate::cards::place(rules, Rule::new(Action::template(template)));
                self.rule = 0;
            }
        }
        self.blocks = blocks;
    }
}

/// Where in the list the wanted template rule is, or else the last one.
pub(crate) fn template_rule(rules: &[Rule], wanted: usize) -> Option<usize> {
    let mut found = None;
    let templates = rules
        .iter()
        .enumerate()
        .filter(|(_, rule)| is_template(rule));
    for (count, (at, _)) in templates.enumerate() {
        found = Some(at);
        if count == wanted {
            break;
        }
    }
    found
}

/// The number among the template rules of the rule at this place.
pub(crate) fn template_number(rules: &[Rule], at: usize) -> usize {
    rules[..at].iter().filter(|rule| is_template(rule)).count()
}

fn is_template(rule: &Rule) -> bool {
    matches!(rule.action, Action::Template { .. })
}

/// Separators at the ends of a text become blocks of their own, so that
/// `_台南旅行_` can be edited like the three blocks it was made from.
fn split(blocks: Vec<Block>) -> Vec<Block> {
    let is_separator = |c: char| matches!(c, '_' | '-' | ' ' | '.');
    let mut out = Vec::new();
    for block in blocks {
        let Block::Text(text) = block else {
            out.push(block);
            continue;
        };
        let middle = text.trim_matches(is_separator);
        if middle.is_empty() {
            out.push(Block::Text(text));
            continue;
        }
        let start = text.len() - text.trim_start_matches(is_separator).len();
        let end = start + middle.len();
        for part in [&text[..start], middle, &text[end..]] {
            if !part.is_empty() {
                out.push(Block::Text(part.to_string()));
            }
        }
    }
    out
}

/// The blanks a recipe wants filled in: label and value, each label once.
pub(crate) fn blanks(rules: &[Rule]) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    for rule in rules {
        let Some(blocks) = template_of(rule).and_then(|t| parse_template(t).ok()) else {
            continue;
        };
        for block in blocks {
            if let Block::Blank { label, value } = block
                && !found.iter().any(|(l, _)| *l == label)
            {
                found.push((label, value));
            }
        }
    }
    found
}

pub(crate) fn fill_blanks(rules: &mut [Rule], values: &[(String, String)]) {
    for rule in rules {
        let Some(mut blocks) = template_of(rule).and_then(|t| parse_template(t).ok()) else {
            continue;
        };
        for block in &mut blocks {
            if let Block::Blank { label, value } = block
                && let Some((_, new)) = values.iter().find(|(l, _)| l == label)
            {
                *value = new.trim().to_string();
            }
        }
        if let Action::Template { template, .. } | Action::AddText { text: template, .. } =
            &mut rule.action
        {
            *template = template_source(&blocks);
        }
    }
}

fn template_of(rule: &Rule) -> Option<&str> {
    match &rule.action {
        Action::Template { template, .. } | Action::AddText { text: template, .. } => {
            Some(template)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::{configured, default_rules};

    fn text(text: &str) -> Block {
        Block::Text(text.into())
    }

    #[test]
    fn blocks_stay_apart_while_edited_and_come_apart_again() {
        let mut rules = default_rules();
        let mut editor = BlockEditor::default();
        let blocks = vec![Block::Name, text("_"), text("台南"), text("_"), text("a")];
        editor.store(&mut rules, blocks.clone());
        assert_eq!(
            configured(&rules),
            [Rule::new(Action::template("{name}_台南_a"))]
        );
        assert_eq!(editor.blocks_of("{name}_台南_a").unwrap(), blocks);
        // Opened anew, only the outer separators are known to be one.
        assert_eq!(
            BlockEditor::default().blocks_of("{name}_台南_a-").unwrap(),
            [Block::Name, text("_"), text("台南_a"), text("-")]
        );
        assert!(editor.blocks_of("{name").is_err());

        // Taking the last block out takes the rule out.
        editor.store(&mut rules, Vec::new());
        assert_eq!(rules, default_rules());
    }

    #[test]
    fn the_right_one_of_several_templates_is_edited() {
        let template = |t: &str| Rule::new(Action::template(t));
        let mut rules = default_rules();
        rules.insert(0, template("a"));
        rules.push(template("b"));
        assert_eq!(template_rule(&rules, 0), Some(0));
        assert_eq!(template_rule(&rules, 1), Some(6));
        assert_eq!(template_rule(&rules, 9), Some(6));
        assert_eq!(template_number(&rules, 6), 1);
        assert_eq!(template_rule(&default_rules(), 0), None);
    }

    #[test]
    fn blanks_are_asked_once_and_filled_everywhere() {
        let mut rules = vec![
            Rule::new(Action::template("{?案號=}_{n}_{?案號=}")),
            Rule::new(Action::template("{?名稱=舊}")),
        ];
        let mut values = blanks(&rules);
        assert_eq!(
            values,
            [
                ("案號".to_string(), String::new()),
                ("名稱".into(), "舊".into())
            ]
        );
        values[0].1 = " 113-01 ".into();
        fill_blanks(&mut rules, &values);
        assert_eq!(
            rules[0].action,
            Action::template("{?案號=113-01}_{n}_{?案號=113-01}")
        );
        assert_eq!(blanks(&rules)[1].1, "舊");
    }
}
