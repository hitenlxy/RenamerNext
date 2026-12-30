//! Recipes: the ones that come with the program and the user's own presets,
//! in the order and with the favourites the user chose.

use std::io;
use std::path::Path;

use rn_core::{Action, ExtensionMode, NumberOrder, Numbering, Occurrence, Rule};
use serde::{Deserialize, Serialize};

use crate::preset::{Preset, list_presets};
use crate::settings::Language;
use crate::write_atomically;

#[derive(Debug, Clone, PartialEq)]
pub struct Recipe {
    pub id: String,
    pub built_in: bool,
    pub favourite: bool,
    pub preset: Preset,
}

const FILE: &str = "recipes.json";
const RECENT: usize = 8;

/// Rules saved by a newer version may hold kinds this one does not know. Those
/// are dropped, not the whole file.
fn known_rules<'de, D: serde::Deserializer<'de>>(source: D) -> Result<Vec<Vec<Rule>>, D::Error> {
    let lists = Vec::<serde_json::Value>::deserialize(source)?;
    Ok(lists
        .into_iter()
        .filter_map(|list| serde_json::from_value(list).ok())
        .collect())
}

/// What the user did to the list. The recipes themselves are not in here, so
/// nothing is lost if the file is.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecipeBook {
    favourites: Vec<String>,
    order: Vec<String>,
    /// Latest first.
    recent: Vec<String>,
    /// Rules that files were renamed with, latest first.
    #[serde(deserialize_with = "known_rules")]
    recent_rules: Vec<Vec<Rule>>,
}

/// How a preset of the user is called in the book.
pub fn own_id(name: &str) -> String {
    format!("own:{name}")
}

impl RecipeBook {
    pub fn load(data: &Path) -> RecipeBook {
        std::fs::read(data.join(FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, data: &Path) -> io::Result<()> {
        std::fs::create_dir_all(data)?;
        write_atomically(&data.join(FILE), &serde_json::to_vec_pretty(self)?)
    }

    /// Every recipe in the user's order; those not placed yet follow.
    pub fn list(&self, data: &Path, language: Language) -> Vec<Recipe> {
        let own = list_presets(data)
            .into_iter()
            .map(|preset| (own_id(&preset.name), false, preset));
        let mut list: Vec<Recipe> = built_in(language)
            .into_iter()
            .map(|(id, preset)| (id.to_string(), true, preset))
            .chain(own)
            .map(|(id, built_in, preset)| Recipe {
                favourite: self.favourites.contains(&id),
                id,
                built_in,
                preset,
            })
            .collect();
        list.sort_by_key(|recipe| {
            self.order
                .iter()
                .position(|id| *id == recipe.id)
                .unwrap_or(usize::MAX)
        });
        list
    }

    pub fn toggle_favourite(&mut self, id: &str) {
        if self.favourites.iter().any(|f| f == id) {
            self.favourites.retain(|f| f != id);
        } else {
            self.favourites.push(id.to_string());
        }
    }

    pub fn set_order(&mut self, ids: Vec<String>) {
        self.order = ids;
    }

    pub fn used(&mut self, id: &str) {
        self.recent.retain(|r| r != id);
        self.recent.insert(0, id.to_string());
        self.recent.truncate(RECENT);
    }

    pub fn recent(&self) -> &[String] {
        &self.recent
    }

    /// Remembers rules that files were just renamed with.
    pub fn used_rules(&mut self, rules: Vec<Rule>) {
        if rules.is_empty() {
            return;
        }
        self.recent_rules.retain(|r| *r != rules);
        self.recent_rules.insert(0, rules);
        self.recent_rules.truncate(RECENT);
    }

    pub fn recent_rules(&self) -> &[Vec<Rule>] {
        &self.recent_rules
    }

    /// Keeps place and favourite of a preset saved under another name.
    pub fn renamed(&mut self, old: &str, new: &str) {
        for list in [&mut self.favourites, &mut self.order, &mut self.recent] {
            for id in list.iter_mut().filter(|id| *id == old) {
                *id = new.to_string();
            }
        }
    }

    pub fn forget(&mut self, id: &str) {
        for list in [&mut self.favourites, &mut self.order, &mut self.recent] {
            list.retain(|i| i != id);
        }
    }
}

/// The recipes that come with the program. None removes text a user may have
/// written on purpose, except the brackets around the names of episodes, which
/// is what that recipe is for and what its description says.
pub fn built_in(language: Language) -> Vec<(&'static str, Preset)> {
    let zh = language == Language::ZhTw;
    let pick = |a: &'static str, b: &'static str| if zh { a } else { b };
    let unify = || {
        Rule::new(Action::Extension {
            mode: ExtensionMode::Unify,
            value: String::new(),
        })
    };
    let tidy = |remove_urls| {
        Rule::new(Action::Cleanup {
            trim: true,
            collapse_spaces: true,
            remove_copy_suffix: true,
            remove_shortcut_suffix: true,
            remove_urls,
            collapse_separators: true,
        })
    };
    let numbered = |template: &str, order| {
        Rule::new(Action::Template {
            template: template.into(),
            numbering: Numbering {
                order,
                ..Numbering::default()
            },
        })
    };
    let recipe =
        |id, name, description: &str, rules| (id, Preset::new(name, rules).described(description));
    vec![
        recipe(
            "photo-date",
            pick("照片日期整理", "Photos by date"),
            pick(
                "拍攝日期＋流水號，依拍攝時間排序；沒有拍攝日期時使用修改日期。",
                "Date taken and a number, in the order taken; without a date, that of the last change.",
            ),
            vec![numbered("{taken}_{n:3}", NumberOrder::Taken), unify()],
        ),
        recipe(
            "downloads",
            pick("下載檔案清理", "Tidy downloads"),
            pick(
                "移除網址、複製與捷徑標記，清理空白與重複符號，統一副檔名。",
                "Removes web addresses and copy marks, tidies spaces and separators, unifies extensions.",
            ),
            vec![tidy(true), unify()],
        ),
        recipe(
            "comic-pages",
            pick("漫畫圖片流水號", "Comic pages"),
            pick(
                "以資料夾名稱加三位數頁碼命名，每個資料夾依檔名自然排序重新編號。",
                "The folder's name and a page number, by name order and starting again in each folder.",
            ),
            vec![numbered("{parent}_{nf:3}", NumberOrder::Name), unify()],
        ),
        recipe(
            "episodes",
            pick("影片集數整理", "Video episodes"),
            pick(
                "移除方括號標籤，底線改為空格，集數補足兩位；保留原本的集數。",
                "Removes [tags], turns underscores into spaces and gives episode numbers two digits.",
            ),
            vec![
                Rule::new(Action::Brackets {
                    round: false,
                    square: true,
                    curly: false,
                    corner: false,
                    keep_content: false,
                }),
                Rule::new(Action::Separators {
                    space: false,
                    underscore: true,
                    hyphen: false,
                    dot: false,
                    to: " ".into(),
                }),
                tidy(false),
                Rule::new(Action::PadNumbers {
                    width: 2,
                    occurrence: Occurrence::Last,
                }),
                unify(),
            ],
        ),
        recipe(
            "work-documents",
            pick("工作文件歸檔", "Work documents"),
            pick(
                "在原名稱前加上修改日期，並清除複製標記與多餘空白。",
                "Puts the date of the last change before the name and removes copy marks.",
            ),
            vec![
                tidy(false),
                Rule::new(Action::template("{date}_{name}")),
                unify(),
            ],
        ),
        recipe(
            "tender-documents",
            pick("政府標案文件命名", "Tender documents"),
            pick(
                "案號＋標案名稱＋兩位數序號＋原名稱；請先填寫案號與標案名稱。",
                "Case number, title, a two-digit number and the name; fill in the first two.",
            ),
            vec![Rule::new(Action::template(pick(
                "{?案號=}_{?標案名稱=}_{n:2}_{name}",
                "{?Case number=}_{?Title=}_{n:2}_{name}",
            )))],
        ),
        recipe(
            "custom",
            pick("自訂檔名格式", "Your own format"),
            pick(
                "拍攝日期＋自訂文字＋流水號，可在積木編輯器中自由增減。",
                "Date taken, your text and a number; change the blocks as you like.",
            ),
            vec![numbered(
                pick("{taken}_{?自訂文字=}_{n:3}", "{taken}_{?Your text=}_{n:3}"),
                NumberOrder::Taken,
            )],
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preset::{read_preset, save_preset, write_preset};
    use rn_core::{CompileError, Metadata, NameInput, Pipeline, TemplateError};
    use rn_fs::testing::Sandbox;

    #[test]
    fn built_in_recipes_are_valid_files_and_do_what_they_say() {
        let sandbox = Sandbox::new("recipes");
        let run = |id: &str, name: &str| {
            let list = built_in(Language::ZhTw);
            let preset = &list.iter().find(|(i, _)| *i == id).unwrap().1;
            let meta = Metadata {
                modified: "2026-12-26T10:00:00".parse().ok(),
                ..Metadata::default()
            };
            let input = NameInput {
                name,
                is_dir: false,
                parents: &["第 3 話".to_string()],
                folder: 0,
                meta: &meta,
            };
            Pipeline::compile(&preset.rules)
                .unwrap()
                .apply(&input, 0)
                .unwrap()
        };
        assert_eq!(run("photo-date", "IMG_1.JPEG"), "20261226_001.jpg");
        assert_eq!(
            run("downloads", "報告  www.example.com - 複製.PDF"),
            "報告.pdf"
        );
        assert_eq!(run("comic-pages", "p10.png"), "第 3 話_001.png");
        assert_eq!(
            run("episodes", "[字幕組] 影集_名稱 - 3 [1080p].mkv"),
            "影集 名稱 - 03.mkv"
        );
        assert_eq!(
            run("work-documents", "會議紀錄 - 複製 (2).docx"),
            "20261226_會議紀錄.docx"
        );
        for language in [Language::ZhTw, Language::En] {
            let list = built_in(language);
            assert_eq!(list.len(), 7);
            for (id, preset) in list {
                let path = sandbox.path("recipe.json");
                write_preset(&path, &preset).unwrap();
                assert_eq!(read_preset(&path).unwrap(), preset);
                let asks = matches!(id, "tender-documents" | "custom");
                let blank = matches!(
                    Pipeline::compile(&preset.rules).err(),
                    Some(CompileError::Template {
                        error: TemplateError::Unfilled(_),
                        ..
                    })
                );
                assert_eq!(asks, blank, "{id}");
            }
        }
    }

    #[test]
    fn order_favourites_and_recent_ones_are_remembered() {
        let sandbox = Sandbox::new("book");
        let data = sandbox.root();
        let own = |name: &str| Preset::new(name, vec![Rule::new(Action::template("{n}"))]);
        save_preset(data, &own("我的"), false).unwrap();
        let mut book = RecipeBook::load(data);
        let ids = |book: &RecipeBook| -> Vec<String> {
            let list = book.list(data, Language::ZhTw);
            list.into_iter().map(|r| r.id).collect()
        };
        let mut order = ids(&book);
        assert_eq!(order.len(), 8);
        assert_eq!(order[7], "own:我的");
        order.swap(0, 7);
        book.set_order(order.clone());
        book.toggle_favourite("own:我的");
        book.toggle_favourite("downloads");
        book.toggle_favourite("downloads");
        book.used("downloads");
        book.used("own:我的");
        book.used("downloads");
        let rules = |text: &str| vec![Rule::new(Action::template(text))];
        for text in ["{n}", "{a}", "{n}"] {
            book.used_rules(rules(text));
        }
        book.used_rules(Vec::new());
        book.save(data).unwrap();
        // As if a later version had saved a kind of rule unknown here.
        let saved = std::fs::read_to_string(data.join(FILE)).unwrap();
        let mut value: serde_json::Value = serde_json::from_str(&saved).unwrap();
        let unknown = serde_json::json!([{"action": {"type": "from the future"}}]);
        value["recent_rules"].as_array_mut().unwrap().push(unknown);
        std::fs::write(data.join(FILE), value.to_string()).unwrap();
        let mut book = RecipeBook::load(data);
        assert_eq!(book.recent_rules(), [rules("{n}"), rules("{a}")]);
        assert_eq!(ids(&book), order);
        assert_eq!(book.recent(), ["downloads", "own:我的"]);
        let list = book.list(data, Language::ZhTw);
        assert!(list[0].favourite && !list[1].favourite && !list[0].built_in);

        // A new one is listed although it has no place yet.
        save_preset(data, &own("新的"), false).unwrap();
        assert_eq!(ids(&book).last().unwrap(), "own:新的");
        book.renamed("own:我的", "own:新的");
        let list = book.list(data, Language::ZhTw);
        assert!(list[0].id == "own:新的" && list[0].favourite);
        book.forget("own:新的");
        assert_eq!(book.recent(), ["downloads"]);
    }
}
