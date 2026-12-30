//! Interface text in Traditional Chinese (Taiwan) and English. A missing
//! translation is a compile error.

use rn_config::Language;
use rn_journal::{ProblemKind, Status};
use rn_safety::Issue;

macro_rules! strings {
    ($($field:ident: $zh:expr, $en:expr;)*) => {
        pub struct Strings {
            $(pub $field: &'static str,)*
        }
        static ZH: Strings = Strings { $($field: $zh,)* };
        static EN: Strings = Strings { $($field: $en,)* };
    };
}

strings! {
    menu_file: "檔案", "File";
    menu_edit: "編輯", "Edit";
    menu_view: "檢視", "View";
    menu_history: "紀錄", "History";
    menu_help: "說明", "Help";
    help: "操作說明…", "How it works…";
    help_title: "操作說明", "How it works";
    help_steps: "基本步驟\n1. 在左側選擇資料夾、在上方貼上路徑，或把檔案拖放進來。\n2. 在右側選擇要做的整理；新名稱與差異會立即標示在清單中。\n3. 取消勾選不想改名的項目，核對後按「重新命名…」，再按「確認執行」。\n4. 需要還原時按「復原…」。", "The basics\n1. Choose a folder on the left, paste a path above, or drop files here.\n2. Choose what to do on the right. New names and differences show at once.\n3. Untick what should keep its name, check the list, press “Rename…” and confirm.\n4. Press “Undo…” to go back.";
    help_modes: "三種模式（共用同一份清單與規則）\n智慧：分析檔名、勾選建議、配方與一鍵工具。\n經典：取代、移除、插入、編號、副檔名五張卡片。\n進階：所有規則、正規表示式與 CSV 對照表。", "Three modes sharing one list and one set of rules\nSmart: suggestions, recipes and one-click tools.\nClassic: the replace, remove, insert, number and extension cards.\nAdvanced: every rule, regular expressions and CSV tables.";
    help_blocks: "檔名積木與編號\n按右上角的「檔名積木」，點選或拖曳積木即可組合新檔名，例如 拍攝日期＋_＋台南旅行＋_＋流水號。\n選取流水號積木可設定位數、起始值、間隔、順序、接續既有編號或填補缺號。\n拖曳清單左側的「⠿」可調整項目順序。", "Blocks and numbers\nPress “Name blocks” at the top right, then click or drag blocks to build the name, such as date taken + _ + Tainan + _ + number.\nSelect the number block to set its digits, start, step and order, and whether to go on after numbers in use or fill gaps.\nDrag “⠿” at the left of a row to change the order of the list.";
    help_recipes: "配方\n配方是存好的規則。內建配方可直接套用；「配方 → 管理配方」可收藏、排序、編輯、複製、匯入及匯出。", "Recipes\nA recipe is a saved set of rules. Apply a built-in one, or use “Recipes → Manage recipes” to mark, arrange, edit, copy, import and export them.";
    help_pick: "反白編輯\n在名稱上拖曳反白文字，按右鍵選擇移除、取代或只保留；規則會套用到其他檔案。", "Selecting text\nDrag over part of a name and right-click to remove, replace or keep it in every name.";
    help_manual: "手動編輯與推算規則\n在「新名稱」上按兩下（或按 F2）可直接輸入新名稱，Tab 會跳到下一列。\n改好一、兩個後按「推算規則…」，程式會列出可能的規則與其他檔案的結果，由你選擇。", "Typing names and working out rules\nDouble-click a new name (or press F2) to type it yourself; Tab goes to the next row.\nAfter one or two, press “Work out rules…” to see what rules would give them, and choose.";
    help_command: "中文指令\n按 Ctrl+K 輸入，例如「把所有方括號及裡面的文字刪掉，從 001 開始編號，副檔名改成小寫」。\n程式在本機解析成規則；看不懂或有多種意思的部分會標示出來，不會自行猜測。指定文字請加「」。", "Instructions in Chinese\nPress Ctrl+K and write what to do in Traditional Chinese. It is turned into rules on this computer.\nWhatever is unclear is pointed out, never guessed. Put literal text in 「」.";
    help_keys: "快捷鍵\nCtrl+P　功能搜尋　　Ctrl+K　中文指令　　F2　編輯新名稱　　Ctrl+F　篩選檔名\nCtrl+1／2／3　切換模式　　Ctrl+B　檔名積木　　Ctrl+O　開啟資料夾　　Ctrl+L　輸入路徑\nCtrl+A　全部勾選　　F5　重新整理　　Alt+↑　上一層\nCtrl+Enter　重新命名　　Ctrl+Z　復原上一次改名　　Ctrl+Shift+Z　還原先前的規則\nCtrl 加 ＋／－　調整介面大小", "Shortcuts\nCtrl+P  find a feature    Ctrl+K  instruction in Chinese    F2  type a new name    Ctrl+F  filter\nCtrl+1/2/3  switch mode    Ctrl+B  name blocks    Ctrl+O  open folder    Ctrl+L  type a path\nCtrl+A  tick all    F5  refresh    Alt+Up  parent folder\nCtrl+Enter  rename    Ctrl+Z  undo the last batch    Ctrl+Shift+Z  previous rules\nCtrl with + or -  interface size";
    open_folder: "開啟資料夾…", "Open folder…";
    add_files: "加入檔案…", "Add files…";
    add_folder: "加入資料夾內容…", "Add folder contents…";
    refresh: "重新整理", "Refresh";
    exit: "結束", "Exit";
    select_all: "全部勾選", "Tick all";
    select_none: "全部取消勾選", "Untick all";
    invert_ticks: "反向勾選", "Invert ticks";
    deselect_problems: "取消勾選有問題的項目", "Untick problem items";
    remove_selected: "從清單移除勾選項目", "Remove ticked from list";
    clear_list: "清空清單", "Clear list";
    reset_rules: "清除規則", "Reset rules";
    show_tree: "顯示資料夾樹", "Folder tree";
    sort_by: "排序", "Sort by";
    theme: "主題", "Theme";
    language: "語言", "Language";
    dark: "深色", "Dark";
    light: "淺色", "Light";
    system: "跟隨系統", "Same as Windows";
    zoom: "介面大小", "Interface size";
    mode: "操作模式", "Mode";
    mode_smart: "智慧", "Smart";
    mode_classic: "經典", "Classic";
    mode_advanced: "進階", "Advanced";
    mode_smart_help: "分析檔名並提供建議與一鍵工具（Ctrl+1）", "Suggestions and one-click tools (Ctrl+1)";
    mode_classic_help: "五張常用規則卡片（Ctrl+2）", "The five common rules (Ctrl+2)";
    mode_advanced_help: "所有規則、正規表示式與 CSV（Ctrl+3）", "Every rule, regular expressions and CSV (Ctrl+3)";
    recipes: "配方", "Recipes";
    recipes_manage: "管理配方…", "Manage recipes…";
    recipes_title: "配方管理", "Recipes";
    recipes_note: "配方是一組存好的規則。套用後只會更新預覽，不會直接改名。", "A recipe is a saved set of rules. Applying one only changes the preview.";
    recipe_save: "將目前規則存成配方…", "Save current rules as a recipe…";
    recipe_import: "匯入配方…", "Import recipes…";
    recipe_export_rules: "匯出目前規則…", "Export current rules…";
    recipe_export_all: "匯出全部自訂配方…", "Export all my recipes…";
    recipe_export: "匯出", "Export";
    recipe_apply: "套用", "Apply";
    recipe_copy: "複製", "Copy";
    recipe_edit: "編輯", "Edit";
    recipe_edit_title: "編輯配方", "Edit recipe";
    recipe_remove: "移出清單（檔案移到 removed 資料夾）", "Take off the list (its file moves to the “removed” folder)";
    recipe_built_in: "內建", "built in";
    recipe_favourite: "收藏", "Favourite";
    recipe_description: "說明", "Description";
    recipe_use_current: "改用目前主畫面上的規則", "Use the rules now in the main window instead";
    recipe_no_rules: "目前沒有任何規則可以儲存。", "There are no rules to save.";
    recipe_removed: "已移出清單：", "Taken off the list:";
    recipes_added: "已加入配方數：", "Recipes added:";
    recipe_copy_suffix: "複本", "copy";
    recipes_all: "全部配方…", "All recipes…";
    fill_title: "填寫配方內容", "Fill in the recipe";
    fill_in: "請填寫：", "Please fill in:";
    rules_back: "還原先前的規則", "Bring back the previous rules";
    history: "紀錄與復原…", "History and undo…";
    undo_last: "復原上一次改名…", "Undo the last batch…";

    search: "功能搜尋…", "Find a feature…";
    search_title: "功能搜尋", "Find a feature";
    search_hint: "輸入功能、規則、配方或資料夾名稱", "Type the name of a feature, rule, recipe or folder";
    search_keys: "↑↓ 選擇　Enter 執行　Esc 關閉", "Up and Down choose, Enter runs, Esc closes";
    search_none: "找不到符合的功能。", "Nothing matches.";
    search_add_rule: "加入規則", "Add rule";
    search_folder: "開啟資料夾", "Open folder";
    recent_folders: "最近使用的資料夾", "Recent folders";
    favourite_folders: "收藏的資料夾", "Favourite folders";
    folder_menu: "收藏與最近", "Folders";
    folder_favourite: "收藏這個資料夾", "Add this folder to the favourites";
    folder_unfavourite: "取消收藏這個資料夾", "Take this folder off the favourites";
    no_folders: "尚無資料夾", "None yet";
    clear_recent: "清除最近使用的資料夾", "Clear recent folders";
    recipes_recent: "最近使用", "Recently used";
    recent_rules: "最近用過的規則", "Rules used recently";
    rules_loaded: "已套用先前用過的規則；按 Ctrl+Shift+Z 可還原。", "Earlier rules applied; Ctrl+Shift+Z brings back the previous ones.";
    nothing_recent: "尚無紀錄", "None yet";

    command: "中文指令…", "Instruction in Chinese…";
    command_title: "中文指令", "Instruction in Chinese";
    command_hint: "例如：刪除方括號及內容，從 001 開始編號，副檔名改成小寫", "In Traditional Chinese, e.g. 刪除方括號及內容，從 001 開始編號";
    command_note: "以標點分開多個動作；要移除、取代或加入的文字請加上「」。只會更新預覽，不會直接改名。", "Separate steps with punctuation and put literal text in 「」. This only changes the preview.";
    command_read: "解析…", "Read…";
    command_steps: "解析結果", "What was understood";
    command_empty: "輸入後會在這裡列出解析出的規則。", "The rules read from it are listed here.";
    command_unknown: "無法理解這句話，不會執行。", "This was not understood and will be left out.";
    command_left: "沒有理解的部分：", "Not understood:";
    command_source: "原句：", "From:";
    command_nothing: "不需要變更。", "Nothing to change.";
    command_choose: "請先選擇有疑問的項目。", "Choose an answer to every question first.";
    command_partial: "有看不懂的部分；只會套用已理解的規則。", "Some of it was not understood; only the rest is applied.";
    command_replace: "取代目前的規則", "Replace the current rules";
    command_add: "加到目前的規則", "Add to the current rules";
    command_apply: "套用規則", "Apply the rules";
    command_apply_partial: "略過看不懂的部分並套用", "Apply without the unclear parts";
    command_used: "已套用指令解析出的規則，可在右側繼續調整。", "The rules were applied and can be adjusted on the right.";

    edit_name: "編輯新名稱", "Type the new name";
    edit_name_help: "按兩下可直接輸入新名稱", "Double-click to type the new name";
    manual_mark: "手動輸入的名稱", "Typed by hand";
    manual_clear_one: "取消手動名稱", "Go back to the rules";
    manual_clear: "全部取消", "Undo all of them";
    guess: "推算規則…", "Work out rules…";
    guess_title: "從範例推算規則", "Rules behind your examples";
    guess_note: "以下規則都能得到你輸入的名稱。請比較其他檔案的結果，選擇符合需要的一項。", "Each of these gives the names you typed. Compare what they do to the others and choose one.";
    guess_working: "推算中…", "Working…";
    guess_none: "找不到能同時得到這些名稱的規則。\n可以再修改一、兩個檔案，或檢查輸入的名稱是否有共同規律。", "No rule gives all of these names.\nTry typing one or two more, or check that they follow a pattern.";
    guess_no_others: "沒有其他勾選的檔案可以比較。", "There are no other ticked items to compare.";
    guess_clashes: "會產生重複或缺少資料的名稱：", "Names that would clash or lack a value:";
    guess_apply: "套用所選規則", "Apply this rule";
    guess_more: "結果不如預期時，可取消後再多修改一個檔案，推算會更準確。", "If none fits, cancel and type one more name; that makes the guess better.";
    guess_used: "已套用推算的規則；按 Ctrl+Shift+Z 可還原。", "The rules were applied; Ctrl+Shift+Z brings the old ones back.";
    drag_rule: "拖曳以調整規則順序", "Drag to change the order of the rules";

    location: "位置", "Location";
    location_hint: "貼上或輸入資料夾路徑後按 Enter", "Paste or type a folder path, then press Enter";
    browse: "瀏覽…", "Browse…";
    go: "前往", "Go";
    up: "上一層", "Up";
    include_files: "檔案", "Files";
    include_folders: "資料夾", "Folders";
    recursive: "含子資料夾", "Subfolders";
    include_hidden: "隱藏項目", "Hidden items";
    mask_label: "篩選", "Filter";
    mask_hint: "*.jpg;*.png 或部分名稱", "*.jpg;*.png or part of a name";
    clear_mask: "清除篩選", "Clear the filter";
    filter_label: "顯示", "Show";
    filter_all: "全部", "All";
    filter_changed: "只看會變更", "Changes only";
    filter_errors: "只看衝突與錯誤", "Conflicts only";
    filter_warnings: "只看警告", "Warnings only";

    desktop: "桌面", "Desktop";
    documents: "文件", "Documents";
    downloads: "下載", "Downloads";
    pictures: "圖片", "Pictures";
    music: "音樂", "Music";
    videos: "影片", "Videos";
    home: "使用者資料夾", "User folder";
    drive: "磁碟", "Drive";
    expand: "展開", "Expand";
    collapse: "收合", "Collapse";
    link_not_entered: "資料夾連結（junction 或符號連結）不會進入，以免動到它指向的內容。", "Folder links (junctions and symbolic links) are not entered, so what they point to stays untouched.";

    reading: "讀取中…", "Reading…";
    found: "已找到", "Found";
    stop: "停止", "Stop";
    stopped: "已停止讀取。按 F5 重新整理。", "Stopped. Press F5 to read again.";
    cannot_read: "無法讀取資料夾：", "The folder cannot be read:";
    empty_choose: "點選左側的資料夾，或在上方貼上路徑後按 Enter。\n也可以把檔案或資料夾拖放到這裡。", "Choose a folder on the left, or paste a path above and press Enter.\nYou can also drop files or folders here.";
    welcome_title: "三個步驟完成批次改名", "Rename a batch in three steps";
    welcome_1: "1. 選擇資料夾，或把檔案拖放進來", "1. Choose a folder, or drop files here";
    welcome_2: "2. 在右側勾選建議或點選工具", "2. Tick suggestions or tools on the right";
    welcome_3: "3. 核對新名稱，再按「重新命名…」", "3. Check the new names, then press “Rename…”";
    empty_folder: "這個資料夾沒有可列出的項目。", "Nothing to list in this folder.";
    empty_filtered: "沒有符合篩選條件的項目。", "No items match the filter.";
    computing: "計算中…", "Working…";
    unchanged: "不變", "Unchanged";
    ready: "可執行", "Ready";
    skipped: "未勾選", "Not ticked";
    tick: "勾選", "Tick";
    column_original: "原始名稱", "Original name";
    column_new: "新名稱", "New name";
    column_status: "狀態", "Status";
    column_folder: "資料夾", "Folder";
    column_size: "大小", "Size";
    column_modified: "修改時間", "Modified";

    total: "項目", "Items";
    will_change: "將變更", "Changes";
    errors: "錯誤", "Errors";
    warnings: "警告", "Warnings";
    rename: "重新命名…", "Rename…";
    undo: "復原…", "Undo…";
    fix_errors: "請先修正錯誤，或取消勾選有問題的項目。", "Fix the errors, or untick the problem items, first.";

    rules: "重新命名規則", "Rename rules";
    other_rules: "＋ 其他規則", "+ More rules";
    card_replace: "取代", "Replace";
    card_remove: "移除", "Remove";
    card_insert: "插入", "Insert";
    card_number: "編號", "Number";
    card_extension: "副檔名", "Extension";
    move_up: "上移", "Move up";
    move_down: "下移", "Move down";
    remove_rule: "移除規則", "Remove rule";
    apply_to: "套用於", "Apply to";
    target_stem: "主檔名", "Name";
    target_extension: "副檔名", "Extension";
    target_full: "完整名稱", "Full name";
    rule_replace: "尋找與取代", "Find and replace";
    rule_remove_text: "移除指定文字", "Remove text";
    rule_wildcard: "萬用字元", "Wildcard";
    rule_regex: "正規表示式", "Regular expression";
    rule_add_text: "加入文字（前綴／後綴）", "Add text (prefix or suffix)";
    rule_delete: "刪除字元", "Delete characters";
    rule_keep: "截取字元", "Keep characters";
    rule_number: "自動編號", "Numbering";
    rule_case: "大小寫轉換", "Change case";
    rule_width: "全形／半形轉換", "Full-width / half-width";
    rule_extension: "修改副檔名", "Change extension";
    rule_template: "組合名稱（中繼資料）", "Build name (metadata)";
    rule_cleanup: "整理名稱", "Tidy names";
    remove_by_text: "指定文字", "Text";
    remove_by_position: "指定位置", "Position";
    find: "尋找", "Find";
    replace_with: "取代為", "Replace with";
    remove_text: "移除文字", "Remove";
    insert_text: "插入文字", "Insert";
    pattern: "樣式", "Pattern";
    case_sensitive: "區分大小寫", "Match case";
    occurrence: "範圍", "Which";
    occurrence_all: "全部", "All";
    occurrence_first: "第一個", "First";
    occurrence_last: "最後一個", "Last";
    first_only: "只取代第一個符合處", "First match only";
    wildcard_help: "* 任意多個字元，? 一個字元；依序以 $1、$2… 代入。", "* any run, ? one character; use them as $1, $2…";
    regex_help: "以 $1 或 ${名稱} 引用群組。", "Refer to groups with $1 or ${name}.";
    position: "位置", "Position";
    at_start: "開頭（前綴）", "Start (prefix)";
    at_end: "結尾（後綴）", "End (suffix)";
    from_start: "從開頭數第 N 字之後", "After N characters";
    from_end: "從結尾數第 N 字之前", "Before the last N characters";
    skip: "略過字數", "Skip";
    count: "字數", "Count";
    count_from_end: "從結尾起算", "Count from the end";
    start_at: "起始值", "Start at";
    step: "間隔", "Step";
    padding: "位數", "Digits";
    separator: "分隔字元", "Separator";
    per_folder: "每個資料夾重新編號", "Restart in each folder";
    number_more: "編號順序與既有編號", "Order and existing numbers";
    number_order: "順序", "Order";
    order_list: "清單順序", "As listed";
    order_name: "檔名（1、2、10）", "Name (1, 2, 10)";
    order_taken: "拍攝日期", "Date taken";
    order_modified: "修改日期", "Date modified";
    order_created: "建立日期", "Date created";
    number_descending: "反向", "Backwards";
    number_existing: "既有編號", "In use";
    existing_ignore: "不理會", "Ignore";
    existing_continue: "接續最大編號", "Go on after the highest";
    existing_fill: "填補缺號", "Fill the gaps";
    number_order_help: "只有勾選的項目會編號。清單順序可拖曳左側的「⠿」調整。接續與填補會讀取同一資料夾內格式相同的檔名；已符合格式的檔案保留原編號。", "Only ticked items are numbered. Drag “⠿” at the left of a row to change the order of the list. Continuing and filling look at names of the same form in the folder; names that fit already keep their number.";
    number_ticked_only: "只有勾選的項目會編號", "Only ticked items are numbered";
    counter_style: "類型", "Kind";
    drag_row: "拖曳以調整順序", "Drag to change the order";
    row_up: "上移一列", "Move up";
    row_down: "下移一列", "Move down";
    row_top: "移到最前", "Move to the top";
    row_bottom: "移到最後", "Move to the end";

    blocks: "檔名積木", "Name blocks";
    blocks_open: "以積木編輯", "Edit as blocks";
    blocks_toggle_help: "用積木組合新檔名（Ctrl+B）", "Build the new name from blocks (Ctrl+B)";
    blocks_close: "關閉積木編輯器", "Close the block editor";
    blocks_clear: "清空積木", "Remove all";
    blocks_add: "加入", "Add";
    blocks_empty: "點選下方的積木，或拖曳到這裡，組合出新的檔名。", "Click a block below, or drag it here, to build the new name.";
    blocks_help: "點選積木可設定內容；拖曳可調整順序。", "Click a block to change it; drag it to move it.";
    blocks_sample_help: "上方以虛構的照片示範；勾選檔案後會顯示實際檔名。", "An invented photo is shown above until a file is ticked.";
    blocks_pictures: "相片與圖片", "Pictures";
    blocks_music: "音樂", "Music";
    block: "積木", "Block";
    block_left: "往前移", "Move left";
    block_right: "往後移", "Move right";
    block_remove: "移除積木", "Remove block";
    block_level: "往上幾層", "Levels up";
    block_format: "格式", "Format";
    block_custom: "自訂", "Custom";
    block_bad_format: "無法辨識的日期格式", "Not a date format";
    block_format_help: "%Y 年、%m 月、%d 日、%H 時、%M 分、%S 秒", "%Y year, %m month, %d day, %H hour, %M minute, %S second";
    block_help_text: "固定的文字或分隔符號", "Fixed text or a separator";
    block_help_name: "前面的規則處理過的主檔名", "The name as the rules before this left it";
    block_help_original: "檔案原本的主檔名，不受其他規則影響", "The name the file has now, whatever other rules do";
    block_help_extension: "把副檔名的文字放進名稱；真正的副檔名會自動保留", "The extension as text; the real one is kept anyway";
    block_help_parent: "檔案所在資料夾或其上層資料夾的名稱", "The name of the folder the file is in, or of one above it";
    block_help_counter: "依順序遞增的編號", "Counts up from item to item";
    block_help_taken: "相片的拍攝日期；沒有時使用修改日期", "The date a photo was taken or, without one, of the last change";
    block_help_exif_date: "相片的拍攝日期；沒有時會標示缺少資料", "The date a photo was taken; reported as missing without one";
    block_help_date: "檔案的日期，可選擇格式", "A date of the file; choose its format";
    block_help_blank: "由使用者填寫的欄位", "Something for you to fill in";
    block_help_image: "從圖片檔頭讀取的尺寸（像素）", "Read from the picture, in pixels";
    block_help_tag: "從檔案的 EXIF 或 ID3 標籤讀取", "Read from the file's EXIF or ID3 tags";
    block_help_size: "檔案大小（位元組）", "The size of the file in bytes";
    example_folder: "台南旅行", "Tainan";
    example_song: "夜曲", "Nocturne";
    example_artist: "演出者", "Artist";
    example_album: "專輯", "Album";
    case_upper: "全部大寫", "UPPER CASE";
    case_lower: "全部小寫", "lower case";
    case_title: "單字首字母大寫", "Title Case";
    case_sentence: "僅首字母大寫", "Sentence case";
    case_swap: "大小寫互換", "sWAP cASE";
    to_half: "全形 → 半形", "Full-width → half-width";
    to_full: "半形 → 全形", "Half-width → full-width";
    width_alnum: "英文與數字", "Letters and digits";
    width_symbols: "符號", "Symbols";
    width_space: "空格", "Spaces";
    width_kana: "片假名", "Katakana";
    ext_mode: "方式", "Change";
    ext_lower: "轉小寫", "Lower case";
    ext_upper: "轉大寫", "Upper case";
    ext_replace: "改為…", "Change to…";
    ext_append: "附加…", "Append…";
    ext_remove: "移除", "Remove";
    ext_value: "新副檔名", "Extension";
    template: "範本", "Template";
    token_help_title: "可用代碼", "Available tokens";
    token_help: "{name} 目前主檔名　{orig} 原主檔名　{ext} 副檔名\n{parent} 資料夾　{parent:2} 上層資料夾\n{n:3} 編號（3 位）　{n:3,10,5} 位數,起始,間隔　{a}／{A} 字母\n{nf}　{af}　{AF} 每個資料夾重新編號\n{taken:%Y%m%d} 拍攝日期，沒有時用修改日期\n{date:%Y%m%d} 修改日期　{created:%Y-%m-%d} 建立日期　{size} 位元組\n{image} 解析度　{image.width}　{image.height}\n{exif.date:%Y%m%d_%H%M%S}　{exif.make}　{exif.model}　{exif.width}　{exif.height}\n{id3.artist}　{id3.album}　{id3.title}　{id3.track:2}　{id3.year}　{id3.genre}　{id3.albumartist}\n{?標籤=內容} 配方中待填寫的欄位\n{{ 與 }} 代表大括號本身。", "{name} current name  {orig} original name  {ext} extension\n{parent} folder  {parent:2} the folder above\n{n:3} counter, 3 digits  {n:3,10,5} digits,start,step  {a}/{A} letters\n{nf}  {af}  {AF} restart in each folder\n{taken:%Y%m%d} date taken, or else modified\n{date:%Y%m%d} modified  {created:%Y-%m-%d} created  {size} bytes\n{image} picture size  {image.width}  {image.height}\n{exif.date:%Y%m%d_%H%M%S}  {exif.make}  {exif.model}  {exif.width}  {exif.height}\n{id3.artist}  {id3.album}  {id3.title}  {id3.track:2}  {id3.year}  {id3.genre}  {id3.albumartist}\n{?label=text} something a recipe asks for\n{{ and }} stand for literal braces.";
    cleanup_trim: "移除前後空白", "Trim spaces";
    cleanup_spaces: "合併連續空白", "Collapse repeated spaces";
    cleanup_copy: "移除「 - 複製」「(2)」等字尾", "Remove “- Copy” and “(2)” endings";
    cleanup_repeated: "合併重複的分隔符號（__、--）", "Collapse repeated separators (__, --)";
    cleanup_shortcut: "移除「 - 捷徑」字尾", "Remove “- Shortcut” endings";
    cleanup_urls: "移除網址", "Remove web addresses";
    ext_unify: "統一寫法（小寫，jpeg → jpg）", "Usual spelling (lower case, jpeg → jpg)";
    rule_affix: "移除開頭／結尾文字", "Remove a prefix or suffix";
    rule_cut: "移除文字前方／後方", "Remove before or after a text";
    rule_brackets: "移除括號內容", "Remove brackets";
    rule_digits: "移除開頭／結尾數字", "Remove leading or trailing numbers";
    rule_separators: "統一分隔符號", "Unify separators";
    rule_pad: "數字補零", "Pad numbers";
    rule_normalize: "Unicode 正規化", "Unicode normalization";
    rule_chinese: "簡體／繁體轉換", "Simplified / Traditional Chinese";
    affix_start: "開頭文字", "Prefix";
    affix_end: "結尾文字", "Suffix";
    cut_marker: "以此文字", "Around";
    cut_before: "移除前方", "Remove before";
    cut_after: "移除後方", "Remove after";
    cut_include: "連同該文字", "And the text itself";
    brackets_keep: "只移除符號，保留內容", "Remove the marks, keep the content";
    digits_start: "開頭", "Start";
    digits_end: "結尾", "End";
    digits_separators: "連同相鄰的分隔符號", "And the separators next to them";
    separators_to: "統一為", "Change to";
    normal_nfc: "NFC（合併重音字元，外觀不變）", "NFC (compose accents, looks the same)";
    normal_nfkc: "NFKC（①、㎏、ﬁ 等改為一般字元）", "NFKC (①, ㎏, ﬁ become plain text)";
    copy_rule: "複製規則", "Duplicate rule";
    group_text: "文字", "Text";
    group_position: "位置", "Position";
    group_tidy: "清理", "Tidy";
    group_convert: "轉換", "Convert";
    group_build: "編號與組合", "Number and build";
    advanced_title: "進階規則", "Advanced rules";
    advanced_empty: "從上方加入規則；規則由上而下依序套用。", "Add rules above; they apply from top to bottom.";
    rule_error: "規則有誤", "Rule error";

    smart_title: "智慧整理", "Smart tidy";
    steps_title: "已套用的步驟", "Steps in effect";
    steps_empty: "尚未選擇任何步驟。勾選上方的建議或工具即可預覽。", "None yet. Tick a suggestion or a tool above to preview it.";
    analysis_title: "檔名分析", "Name analysis";
    analysis_running: "分析中…", "studying…";
    analysis_none_listed: "加入檔案後會自動分析檔名。", "Names are studied once files are listed.";
    analysis_clean: "沒有發現需要整理的地方。", "Nothing to tidy was found.";
    more_examples: "更多範例", "More examples";
    removes_text: "這會移除名稱中的文字，請先確認內容不需要保留。", "This removes text from the names. Check that it is not needed.";
    unit_items: "筆", "names";
    tools_title: "一鍵清理工具", "One-click tools";
    tools_remove: "移除", "Remove";
    tools_tidy: "整理", "Tidy";
    tools_separator: "分隔符號統一為", "Separators to";
    tools_case: "英文大小寫", "Letter case";
    tools_width: "全形與半形", "Character width";
    tools_chinese: "中文", "Chinese";
    tool_copy_marks: "複製標記", "Copy marks";
    tool_copy_marks_help: "例如「 - 複製」「 - Copy (2)」「(1)」", "Such as “ - Copy (2)” and “(1)”";
    tool_shortcut_marks: "捷徑標記", "Shortcut marks";
    tool_shortcut_marks_help: "例如「 - 捷徑」「 - Shortcut」", "Such as “ - Shortcut”";
    tool_urls: "網址", "Web addresses";
    tool_urls_help: "例如 www.example.com、https://…", "Such as www.example.com and https://…";
    tool_round: "( ) 及內容", "( ) and content";
    tool_square: "[ ]【 】及內容", "[ ] and content";
    tool_brackets_help: "移除括號與其中的文字；整個名稱都在括號內時不變更。", "Removes the brackets and what they hold, unless nothing would remain.";
    tool_leading_digits: "開頭數字", "Leading number";
    tool_trailing_digits: "結尾數字", "Trailing number";
    tool_spaces: "清理空白", "Tidy spaces";
    tool_spaces_help: "移除首尾空白，並將連續空白合併為一個。", "Trims the ends and collapses repeated spaces.";
    tool_repeated: "重複符號", "Repeated separators";
    tool_repeated_help: "例如 __ → _、-- → -", "Such as __ → _ and -- → -";
    tool_nfc: "Unicode 正規化", "Unicode NFC";
    tool_nfc_help: "合併分離的重音字元（NFC），外觀不變。常見於 macOS 帶來的檔案。", "Composes detached accents (NFC), common in files from macOS.";
    tool_extension: "副檔名", "Extension";
    tool_extension_help: "轉為小寫並統一常見寫法，例如 .JPEG → .jpg", "Lower case and the usual spelling, such as .JPEG → .jpg";
    tool_underscore: "底線 _", "Underscore _";
    tool_hyphen: "連字號 -", "Hyphen -";
    tool_space: "空格", "Space";
    tool_separator_help: "把名稱中的空格、底線（及連字號）改成同一種。", "Uses one separator in place of spaces and underscores (and hyphens).";
    tool_lower: "小寫", "lower";
    tool_upper: "大寫", "UPPER";
    tool_title: "首字大寫", "Title";
    tool_taiwan: "簡 → 繁", "Simplified → Traditional";
    tool_taiwan_help: "只轉換字形；沒有簡體字的名稱不變更。", "Converts characters only; names without simplified characters stay as they are.";
    tool_taiwan_words: "簡 → 繁（台灣用語）", "Simplified → Taiwan wording";
    tool_taiwan_words_help: "同時轉換常用詞，例如 软件 → 軟體。", "Also converts common words, such as 软件 → 軟體.";
    tool_simplified: "繁 → 簡", "Traditional → Simplified";
    smart_custom: "自訂文字、位置與編號", "Your own text, position and numbers";

    pick_selected: "已選取", "Selected";
    pick_hint: "按右鍵建立規則", "right-click for rules";
    pick_help: "在名稱上拖曳反白文字，再按右鍵即可建立批次規則。", "Drag over part of a name, then right-click to make a rule of it.";
    pick_remove: "移除選取文字", "Remove the selected text";
    pick_replace: "取代選取文字…", "Replace the selected text…";
    pick_before: "移除選取範圍前方的文字", "Remove everything before it";
    pick_after: "移除選取範圍後方的文字", "Remove everything after it";
    pick_keep: "僅保留選取文字", "Keep only the selected text";
    pick_same_text: "其他檔案：找相同文字", "Other names: the same text";
    pick_same_place: "其他檔案：取相同位置", "Other names: the same position";
    pick_ticked: "套用至已勾選的檔案", "Apply to ticked items";
    pick_all: "套用至全部檔案", "Apply to every item";
    copy_name: "複製名稱", "Copy the name";
    apply: "套用", "Apply";

    import_csv: "匯入 CSV 對照表…", "Import CSV name table…";
    export_csv: "匯出預覽為 CSV…", "Export preview as CSV…";
    close_csv: "停用 CSV，改用規則", "Stop using CSV, use rules";
    csv_active: "CSV 模式：新名稱來自對照表，規則暫停套用。", "CSV mode: new names come from the table; rules are paused.";
    csv_unused: "對照表中有幾列找不到對應項目：", "Table rows matching no item:";
    confirm_title: "確認重新命名計畫", "Confirm rename plan";
    confirm_note: "請逐一核對。執行時不會覆蓋任何既有檔案，完成後可按「復原…」還原。", "Please review. Nothing is overwritten, and the batch can be undone afterwards.";
    confirm_button: "確認執行", "Rename now";
    cancel: "取消", "Cancel";
    close: "關閉", "Close";
    scanning: "正在加入項目", "Adding items";
    checking: "正在檢查計畫", "Checking the plan";
    renaming: "正在重新命名", "Renaming";
    restoring: "正在復原", "Restoring";
    cancel_hint: "取消會還原本批次已完成的變更。", "Cancelling reverts the changes made so far.";
    close_blocked: "作業進行中，請等完成或按取消後再關閉。", "Please wait for the operation to finish, or cancel it, before closing.";
    result_done: "重新命名完成", "Renaming finished";
    result_rolled_back: "未完成，所有變更已還原", "Not completed; every change was reverted";
    result_cancelled: "已取消，所有變更已還原", "Cancelled; every change was reverted";
    result_recovery: "部分變更無法還原，請到「紀錄與復原」處理", "Some changes could not be reverted. Use History to recover";
    renamed_count: "已重新命名項目數：", "Items renamed:";
    reason: "原因：", "Reason:";
    undo_this: "復原這次變更…", "Undo this batch…";
    source_changed: "預覽之後檔案已被變更，沒有做任何修改：", "A file changed after the preview; nothing was modified:";
    journal_failed: "無法寫入操作日誌，沒有做任何修改：", "The journal could not be written; nothing was modified:";
    history_title: "操作紀錄與復原", "History and undo";
    history_empty: "尚無操作紀錄。", "No operations yet.";
    history_items: "項目數", "Items";
    export_log: "匯出明細…", "Export details…";
    open_log_folder: "紀錄位置：", "Journals are kept in:";
    in_use: "其他視窗執行中", "In use by another window";
    inspect_title: "復原預覽", "Undo preview";
    batch_time: "這批變更執行於", "This batch ran on";
    can_restore: "可復原項目：", "Items that can be restored:";
    already_original: "已是原名稱：", "Already under the original name:";
    cannot_restore: "無法復原：", "Cannot be restored:";
    restore_button: "確認復原", "Restore now";
    restore_force: "包含被其他程式重新儲存過的檔案（依名稱判斷）", "Include files re-saved by other programs (matched by name)";
    restore_done: "復原完成", "Restore finished";
    restored_count: "已復原項目數：", "Items restored:";
    recovery_title: "發現未完成的作業", "Unfinished operation found";
    recovery_note: "上次的重新命名或復原沒有正常結束。建議現在復原成原本的名稱。", "An earlier rename or undo did not finish. Restoring the original names is recommended.";
    later: "稍後處理", "Later";
    recover: "檢視並復原…", "Review and restore…";
    recipe_name: "配方名稱", "Recipe name";
    save: "儲存", "Save";
    overwrite: "取代同名配方", "Replace the recipe with this name";
    recipe_exists: "已有同名配方。勾選「取代」後再儲存。", "A recipe with this name exists. Tick “Replace” to overwrite it.";
    recipe_bad_name: "名稱不可空白，也不能包含 \\ / : * ? \" < > | 。", "The name must not be empty or contain \\ / : * ? \" < > | .";
    recipe_saved: "已儲存配方：", "Recipe saved:";
    recipe_invalid: "不是有效的配方檔案：", "Not a valid recipe file:";
    recipe_loaded: "已套用配方：", "Recipe applied:";
    exported: "已匯出：", "Exported:";
    file_error: "檔案錯誤：", "File error:";
    csv_loaded: "已載入 CSV 對照列數：", "CSV rows loaded:";
    csv_not_utf8: "CSV 必須是 UTF-8 編碼（在 Excel 另存為「CSV UTF-8」）。", "The CSV must be UTF-8 (in Excel choose “CSV UTF-8”).";
    csv_bad_row: "CSV 格式錯誤，行號：", "Invalid CSV row at line:";
    csv_conflict: "CSV 同一檔案指定了不同的新名稱，行號：", "The CSV gives one file two new names, line:";
    csv_empty: "CSV 中沒有可用的資料。", "The CSV holds no usable rows.";
    added_count: "已加入項目數：", "Items added:";
    scan_errors: "無法讀取的位置數：", "Locations that could not be read:";
    truncated: "項目過多，只處理前 200,000 筆。", "Too many items; only the first 200,000 are handled.";
}

pub fn strings(language: Language) -> &'static Strings {
    match language {
        Language::ZhTw => &ZH,
        Language::En => &EN,
    }
}

/// Above the list, how many names were typed by hand.
pub fn manual_text(language: Language, count: usize) -> String {
    match language {
        Language::ZhTw => format!("已手動輸入 {count} 個名稱"),
        Language::En => format!("{count} typed by hand"),
    }
}

/// What a guess would do: how many items change, out of how many compared.
pub fn guess_text(language: Language, changes: usize, compared: usize, listed: usize) -> String {
    match (language, compared < listed) {
        (Language::ZhTw, false) => format!("會變更 {changes} 筆"),
        (Language::ZhTw, true) => format!("前 {compared} 筆中會變更 {changes} 筆"),
        (Language::En, false) => format!("changes {changes}"),
        (Language::En, true) => format!("changes {changes} of the first {compared}"),
    }
}

/// The status bar's count of what is ticked.
pub fn ticked_text(language: Language, ticked: usize, total: usize) -> String {
    match language {
        Language::ZhTw => format!("已勾選 {ticked} / 共 {total} 項"),
        Language::En => format!("Ticked {ticked} of {total}"),
    }
}

/// The accessible name of a row's tick box.
pub fn tick_label(s: &Strings, name: &str) -> String {
    format!("{} {name}", s.tick)
}

pub fn issue_text(language: Language, issue: &Issue) -> String {
    let zh = language == Language::ZhTw;
    let pick = |a: &str, b: &str| if zh { a.to_string() } else { b.to_string() };
    match issue {
        Issue::MissingValue(token) => {
            if zh {
                format!("缺少資料 {{{token}}}")
            } else {
                format!("No value for {{{token}}}")
            }
        }
        Issue::EmptyName => pick("名稱為空白", "Name is empty"),
        Issue::IllegalCharacter(c) => {
            let shown = if c.is_control() {
                format!("U+{:04X}", u32::from(*c))
            } else {
                c.to_string()
            };
            if zh {
                format!("含不允許的字元 {shown}")
            } else {
                format!("Illegal character {shown}")
            }
        }
        Issue::TrailingDotOrSpace => pick("結尾不可為句點或空格", "Ends with a dot or space"),
        Issue::ReservedName => pick("Windows 保留名稱", "Reserved Windows name"),
        Issue::NameTooLong => pick("名稱超過 255 字元", "Name longer than 255"),
        Issue::PathTooLong => pick("完整路徑過長", "Path too long"),
        Issue::DuplicateTarget => pick("新名稱重複", "Duplicate new name"),
        Issue::TargetExists => pick("目標名稱已存在", "Target already exists"),
        Issue::DuplicateItem => pick("清單中重複的項目", "Item listed twice"),
        Issue::SourceMissing => pick("原始項目已不存在", "Source no longer exists"),
        Issue::InUse => pick("檔案使用中", "File in use"),
        Issue::AccessDenied => pick("權限不足", "Access denied"),
        Issue::ProtectedLocation => pick("系統保護位置", "Protected location"),
        Issue::UnsupportedPath => pick("路徑含無效的 Unicode", "Path has invalid Unicode"),
        Issue::LongPath => pick("路徑超過 260 字元", "Path over 260 characters"),
        Issue::LeadingSpaceOrDot => pick("新名稱以空格或句點開頭", "Starts with a space or dot"),
        Issue::ExtensionChanged => pick("副檔名會改變", "Extension changes"),
        Issue::ReadOnly => pick("唯讀檔案", "Read-only file"),
        Issue::Link => pick("連結（只改連結本身）", "Link (only the link is renamed)"),
        Issue::Hidden => pick("隱藏或系統項目", "Hidden or system item"),
        Issue::CaseOnly => pick("僅大小寫變更", "Case change only"),
        Issue::UsesTemporaryName => pick("經暫存名稱交換", "Swapped via a temporary name"),
    }
}

pub fn status_text(language: Language, status: Status) -> &'static str {
    let (zh, en) = match status {
        Status::NotStarted => ("未開始（沒有變更）", "Not started"),
        Status::Interrupted => ("中斷，需要復原", "Interrupted"),
        Status::Committed => ("完成", "Completed"),
        Status::RolledBack => ("已回復原狀", "Rolled back"),
        Status::NeedsRecovery => ("需要復原", "Needs recovery"),
        Status::UndoInterrupted => ("復原中斷", "Undo interrupted"),
        Status::Undone => ("已復原", "Undone"),
        Status::PartlyUndone => ("部分復原", "Partly undone"),
    };
    if language == Language::ZhTw { zh } else { en }
}

pub fn problem_text(language: Language, kind: &ProblemKind) -> String {
    let zh = language == Language::ZhTw;
    let pick = |a: &str, b: &str| if zh { a.to_string() } else { b.to_string() };
    match kind {
        ProblemKind::Missing => pick("找不到項目", "Item not found"),
        ProblemKind::Replaced => pick("同名檔案已不是原本那一個", "A different file has this name"),
        ProblemKind::Occupied => pick("原名稱已被其他項目使用", "Original name is taken"),
        ProblemKind::Failed(e) => e.clone(),
    }
}
