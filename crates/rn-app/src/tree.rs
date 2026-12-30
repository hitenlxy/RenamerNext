//! The folder tree: which folders are open, what they hold and which one is
//! current. Nothing here reads the disk except `system_places`; callers load
//! the folders this asks for and hand the result to `loaded`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rn_fs::{FileItem, KnownFolder, fold_path};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceKind {
    Known(KnownFolder),
    /// The profile folder.
    Home,
    Drive,
}

/// A top-level entry of the tree.
#[derive(Debug, Clone)]
pub struct Place {
    pub kind: PlaceKind,
    pub path: PathBuf,
}

impl Place {
    pub fn new(kind: PlaceKind, path: impl Into<PathBuf>) -> Place {
        Place {
            kind,
            path: path.into(),
        }
    }
}

/// The user's folders, the profile and the drives.
pub fn system_places() -> Vec<Place> {
    let mut places: Vec<Place> = KnownFolder::ALL
        .into_iter()
        .filter_map(|folder| {
            let path = rn_fs::known_folder(folder).filter(|p| p.is_dir())?;
            Some(Place::new(PlaceKind::Known(folder), path))
        })
        .collect();
    if let Some(profile) = rn_fs::profile_folder() {
        places.push(Place::new(PlaceKind::Home, profile));
    }
    places.extend(
        rn_fs::logical_drives()
            .into_iter()
            .map(|drive| Place::new(PlaceKind::Drive, drive)),
    );
    places
}

/// One node: the same folder may appear under more than one place.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NodeKey {
    pub root: usize,
    pub folded: String,
}

impl NodeKey {
    pub fn new(root: usize, path: &Path) -> NodeKey {
        NodeKey {
            root,
            folded: fold_path(path),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Branch {
    pub name: String,
    pub path: PathBuf,
    pub is_link: bool,
    pub hidden: bool,
}

enum Listing {
    Loading,
    Ready(Vec<Branch>),
    Failed(String),
}

/// One line of the drawn tree.
pub enum Line {
    Folder(Node),
    Loading { depth: usize },
    Failed { depth: usize, message: String },
}

pub struct Node {
    pub root: usize,
    pub path: PathBuf,
    pub depth: usize,
    /// Set for top-level entries, which are labelled by what they are.
    pub place: Option<PlaceKind>,
    pub name: String,
    pub is_link: bool,
    pub hidden: bool,
    pub open: bool,
    /// Worth showing an opening triangle.
    pub expandable: bool,
    pub selected: bool,
}

#[derive(Default)]
pub struct Tree {
    places: Vec<Place>,
    open: HashMap<NodeKey, PathBuf>,
    listings: HashMap<String, Listing>,
    selected: Option<(NodeKey, PathBuf)>,
    /// The view should scroll to the current folder once it appears.
    pub scroll_pending: bool,
}

/// Whether `path` is `ancestor` or lies below it. Both are folded.
fn within(path: &str, ancestor: &str) -> bool {
    path.strip_prefix(ancestor)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('\\'))
}

impl Tree {
    pub fn new(places: Vec<Place>) -> Tree {
        Tree {
            places,
            ..Tree::default()
        }
    }

    pub fn selected_path(&self) -> Option<&Path> {
        self.selected.as_ref().map(|(_, path)| path.as_path())
    }

    pub fn clear_selection(&mut self) {
        self.selected = None;
    }

    pub fn select(&mut self, root: usize, path: &Path) {
        self.selected = Some((NodeKey::new(root, path), path.to_path_buf()));
    }

    /// Marks a folder as being read, unless it is already known. Returns it if
    /// the caller has to read it.
    fn request(&mut self, path: &Path) -> Option<PathBuf> {
        let folded = fold_path(path);
        if self.listings.contains_key(&folded) {
            return None;
        }
        self.listings.insert(folded, Listing::Loading);
        Some(path.to_path_buf())
    }

    fn open(&mut self, root: usize, path: &Path) -> Option<PathBuf> {
        self.open
            .insert(NodeKey::new(root, path), path.to_path_buf());
        self.request(path)
    }

    /// Opens or closes a node; returns a folder that has to be read.
    pub fn toggle(&mut self, root: usize, path: &Path) -> Option<PathBuf> {
        let key = NodeKey::new(root, path);
        if self.open.remove(&key).is_some() {
            // Read it afresh next time.
            if !self.open.keys().any(|k| k.folded == key.folded) {
                self.listings.remove(&key.folded);
            }
            None
        } else {
            self.open(root, path)
        }
    }

    pub fn loaded(&mut self, folder: &Path, result: Result<Vec<FileItem>, String>) {
        let folded = fold_path(folder);
        // The node may have been closed while the folder was being read.
        if !self.listings.contains_key(&folded) {
            return;
        }
        let listing = match result {
            Ok(items) => Listing::Ready(
                items
                    .into_iter()
                    .filter(|i| i.is_dir)
                    .map(|i| Branch {
                        hidden: i.is_hidden(),
                        is_link: i.is_link,
                        name: i.name,
                        path: i.path,
                    })
                    .collect(),
            ),
            Err(error) => Listing::Failed(error),
        };
        self.listings.insert(folded, listing);
    }

    /// Opens the way to `target` and makes it current. The place used is
    /// `preferred` if it holds the target, else the closest one. Returns the
    /// folders that have to be read.
    pub fn reveal(&mut self, target: &Path, preferred: Option<usize>) -> Vec<PathBuf> {
        let folded = fold_path(target);
        let holds = |i: &usize| within(&folded, &fold_path(&self.places[*i].path));
        let root = preferred
            .filter(|i| *i < self.places.len() && holds(i))
            .or_else(|| {
                (0..self.places.len())
                    .filter(holds)
                    .max_by_key(|&i| fold_path(&self.places[i].path).len())
            });
        let Some(root) = root else {
            self.selected = None;
            return Vec::new();
        };
        let mut loads = Vec::new();
        let mut current = self.places[root].path.clone();
        for part in target.components().skip(current.components().count()) {
            loads.extend(self.open(root, &current));
            current.push(part);
        }
        self.select(root, &current);
        self.scroll_pending = true;
        loads
    }

    /// Forgets what closed folders hold and returns the open ones to read
    /// again. What is on screen stays until the new content arrives.
    pub fn reload(&mut self) -> Vec<PathBuf> {
        let open: HashMap<&str, &PathBuf> = self
            .open
            .iter()
            .map(|(key, path)| (key.folded.as_str(), path))
            .collect();
        self.listings
            .retain(|folded, _| open.contains_key(folded.as_str()));
        let mut folders: Vec<PathBuf> = open.values().map(|p| (*p).clone()).collect();
        folders.sort();
        for folder in &folders {
            self.listings
                .entry(fold_path(folder))
                .or_insert(Listing::Loading);
        }
        folders
    }

    /// Follows folders that were renamed, then returns what to read again.
    pub fn follow(&mut self, renamed: impl Fn(&Path) -> PathBuf) -> Vec<PathBuf> {
        let mut moved = false;
        self.open = std::mem::take(&mut self.open)
            .into_iter()
            .map(|(key, path)| {
                let now = renamed(&path);
                moved |= now != path;
                (NodeKey::new(key.root, &now), now)
            })
            .collect();
        if let Some((key, path)) = self.selected.take() {
            let now = renamed(&path);
            self.select(key.root, &now);
        }
        if moved {
            self.listings.clear();
        }
        self.reload()
    }

    /// The lines to draw, top to bottom.
    pub fn lines(&self, show_hidden: bool) -> Vec<Line> {
        let mut lines = Vec::new();
        for (root, place) in self.places.iter().enumerate() {
            let name = place
                .path
                .file_name()
                .map_or_else(|| place.path.to_string_lossy(), |n| n.to_string_lossy())
                .into_owned();
            let branch = Branch {
                name,
                path: place.path.clone(),
                is_link: false,
                hidden: false,
            };
            self.push(&mut lines, root, &branch, 0, Some(place.kind), show_hidden);
        }
        lines
    }

    fn push(
        &self,
        lines: &mut Vec<Line>,
        root: usize,
        branch: &Branch,
        depth: usize,
        place: Option<PlaceKind>,
        show_hidden: bool,
    ) {
        let key = NodeKey::new(root, &branch.path);
        let open = self.open.contains_key(&key);
        let selected = self.selected.as_ref().is_some_and(|(k, _)| *k == key);
        let listing = self.listings.get(&key.folded);
        // A hidden folder still shows when the current one lies inside it.
        let leads_to_current = |path: &Path| {
            self.selected
                .as_ref()
                .is_some_and(|(k, _)| k.root == root && within(&k.folded, &fold_path(path)))
        };
        let shown = |child: &&Branch| show_hidden || !child.hidden || leads_to_current(&child.path);
        let empty = matches!(listing, Some(Listing::Ready(children)) if !children.iter().any(|c| shown(&c)));
        lines.push(Line::Folder(Node {
            root,
            path: branch.path.clone(),
            depth,
            place,
            name: branch.name.clone(),
            is_link: branch.is_link,
            hidden: branch.hidden,
            open,
            expandable: !branch.is_link && !empty,
            selected,
        }));
        if !open {
            return;
        }
        match listing {
            Some(Listing::Ready(children)) => {
                for child in children.iter().filter(shown) {
                    self.push(lines, root, child, depth + 1, None, show_hidden);
                }
            }
            Some(Listing::Failed(message)) => lines.push(Line::Failed {
                depth: depth + 1,
                message: message.clone(),
            }),
            Some(Listing::Loading) | None => lines.push(Line::Loading { depth: depth + 1 }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rn_fs::list_directory;
    use rn_fs::testing::Sandbox;

    fn answer(tree: &mut Tree, loads: Vec<PathBuf>) {
        for folder in loads {
            let result = list_directory(&folder).map_err(|e| e.to_string());
            tree.loaded(&folder, result);
        }
    }

    /// The folders drawn, indented by depth; the current one is starred.
    fn drawn(tree: &Tree) -> Vec<String> {
        tree.lines(false)
            .iter()
            .filter_map(|line| match line {
                Line::Folder(n) => Some(format!(
                    "{}{}{}",
                    "  ".repeat(n.depth),
                    n.name,
                    if n.selected { "*" } else { "" }
                )),
                _ => None,
            })
            .collect()
    }

    fn sandbox_tree() -> (Sandbox, Tree) {
        let sandbox = Sandbox::new("tree");
        for folder in ["home/desk/work/deep", "home/desk/other", "home/docs"] {
            sandbox.dir(folder);
        }
        sandbox.file("home/desk/file.txt", "");
        let tree = Tree::new(vec![
            Place::new(PlaceKind::Home, sandbox.path("home")),
            Place::new(
                PlaceKind::Known(KnownFolder::Desktop),
                sandbox.path("home/desk"),
            ),
        ]);
        (sandbox, tree)
    }

    #[test]
    fn revealing_opens_the_way_under_the_closest_place() {
        let (sandbox, mut tree) = sandbox_tree();
        let loads = tree.reveal(&sandbox.path("home/desk/work/deep"), None);
        assert_eq!(loads.len(), 2);
        assert!(
            drawn(&tree).iter().all(|l| !l.ends_with('*')),
            "not yet read"
        );
        answer(&mut tree, loads);
        assert_eq!(
            drawn(&tree),
            ["home", "desk", "  other", "  work", "    deep*"]
        );
        // Under another place when that one is asked for.
        let loads = tree.reveal(&sandbox.path("home/desk/work"), Some(0));
        answer(&mut tree, loads);
        assert!(drawn(&tree).contains(&"    work*".to_string()));
    }

    #[test]
    fn nodes_open_close_and_follow_renamed_folders() {
        let (sandbox, mut tree) = sandbox_tree();
        let desk = sandbox.path("home/desk");
        let load = tree.toggle(1, &desk);
        answer(&mut tree, load.into_iter().collect());
        assert_eq!(drawn(&tree), ["home", "desk", "  other", "  work"]);
        assert!(tree.toggle(1, &desk).is_none());
        assert_eq!(drawn(&tree), ["home", "desk"]);

        let loads = tree.reveal(&sandbox.path("home/desk/work"), None);
        answer(&mut tree, loads);
        std::fs::rename(
            sandbox.path("home/desk/work"),
            sandbox.path("home/desk/done"),
        )
        .unwrap();
        let loads = tree.follow(|path| {
            if path == sandbox.path("home/desk/work") {
                sandbox.path("home/desk/done")
            } else {
                path.to_path_buf()
            }
        });
        answer(&mut tree, loads);
        assert_eq!(drawn(&tree), ["home", "desk", "  done*", "  other"]);
    }

    #[test]
    fn a_folder_outside_every_place_selects_nothing() {
        let (sandbox, mut tree) = sandbox_tree();
        assert!(tree.reveal(&sandbox.path("elsewhere"), None).is_empty());
        assert!(tree.selected_path().is_none());
    }
}
