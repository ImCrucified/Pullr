//! Banner table, pity counters and 50/50 detection. Everything is computed locally from records.

use super::Record;
use crate::models::GameId;
use serde::Serialize;
use std::collections::{HashMap, HashSet};

/// One pity pool. `key` = stored `banner_type`; `query` = value sent to the API (None = not fetched,
/// e.g. Genshin 400 arrives inside 301).
#[derive(Debug, Clone, Copy)]
pub struct BannerDef {
    pub key: &'static str,
    pub name: &'static str,
    /// Hard pity of the top rarity (5★ / S / 6★).
    pub hard: u32,
    /// Approximate start of soft pity (for colouring only).
    pub soft: u32,
    /// Guarantee of the second rarity (4★ / A / 5★).
    pub mid_hard: u32,
    /// Limited banner where the top drop is either the featured item or an off-rate one from the
    /// standard pool: "50/50" (characters) or "75/25" (weapons / light cones / W-engines).
    pub odds: Option<&'static str>,
    /// Losing the 50/50 makes the next top drop guaranteed (HoYoverse). Endfield: no.
    pub loss_guarantee: bool,
    /// Per-banner-instance (`gacha_id`) guarantee of the featured item after N paid pulls,
    /// not carried over (Endfield special headhunting: 120).
    pub featured_cap: Option<u32>,
    /// Pity counters live per banner instance and do not carry over (Endfield Arsenal).
    pub per_instance_pity: bool,
    /// Pulls are bought in batches ("поставки" in the Endfield Arsenal = 10 pulls).
    pub supply: Option<u32>,
    /// One-time rewards for the total paid pulls on one banner instance: (label, pulls).
    pub milestones: &'static [(&'static str, u32)],
    /// Banner may not exist for every account / region: API errors other than auth are skipped.
    pub optional: bool,
}

const C: Option<&str> = Some("50/50");
const W: Option<&str> = Some("75/25");
const N: Option<&str> = None;

const fn b(key: &'static str, name: &'static str, hard: u32, soft: u32, odds: Option<&'static str>, optional: bool) -> BannerDef {
    BannerDef { key, name, hard, soft, mid_hard: 10, odds, loss_guarantee: true, featured_cap: None, per_instance_pity: false, supply: None, milestones: &[], optional }
}

/// Endfield special headhunting: 50% featured, a loss does not guarantee the next 6★,
/// but every banner guarantees its featured operator by the 120th pull (does not carry over).
const fn ef_special() -> BannerDef {
    BannerDef {
        key: "special",
        name: "Особый поиск",
        hard: 80,
        soft: 65,
        mid_hard: 10,
        odds: Some("50/50"),
        loss_guarantee: false,
        featured_cap: Some(120),
        per_instance_pity: false,
        supply: None,
        milestones: &[],
        optional: false,
    }
}

/// Endfield Arsenal: every weapon banner has its own counters (nothing carries over):
/// a 6★ within 40 pulls, the featured weapon is 25% of 6★ drops and is guaranteed by pull 80.
const fn ef_weapon() -> BannerDef {
    BannerDef {
        key: "weapon",
        name: "Арсенал",
        hard: 40,
        soft: 40,
        mid_hard: 10,
        odds: Some("25/75"),
        loss_guarantee: false,
        featured_cap: Some(80),
        per_instance_pity: true,
        supply: Some(10),
        // In-game: "Пополнение арсенала" after 10 supplies, "Подношение" (another copy of the
        // banner weapon) after 18 supplies.
        milestones: &[("Пополнение арсенала", 100), ("Подношение (копия оружия)", 180)],
        optional: false,
    }
}

// Pity thresholds. Hard pity values are the widely published ones; soft pity numbers come from
// community guides and are approximate. [U] = unverified (spec gacha-spec.md §3, §5).
const GENSHIN: &[BannerDef] = &[
    b("301", "Молитва события персонажа", 90, 74, C, false), // 400 shares this pity (UIGF)
    b("302", "Молитва события оружия", 80, 63, W, false),   // soft 63 [U]
    b("500", "Хроники молитв", 90, 74, N, true),            // Chronicled Wish [U]
    b("200", "Стандартная молитва", 90, 74, N, false),
    b("100", "Молитва новичка", 90, 74, N, false),          // 20-pull banner, guarantee in 10 [U]
];
const HSR: &[BannerDef] = &[
    b("11", "Прыжок события: персонаж", 90, 74, C, false),
    b("12", "Прыжок события: конус света", 80, 66, W, false), // soft 66 [U]
    b("21", "Коллаб: персонаж", 90, 74, C, true),              // separate pool [U]
    b("22", "Коллаб: конус света", 80, 66, W, true),           // [U]
    b("1", "Звёздный прыжок", 90, 74, N, false),
    b("2", "Прыжок отправления", 50, 50, N, false),             // 5★ within 50 pulls
];
const ZZZ: &[BannerDef] = &[
    b("2", "Эксклюзивный канал", 90, 74, C, false), // soft 74/75 [U]
    b("3", "Канал W-движков", 80, 64, W, false),   // soft [U]
    b("102", "Эксклюзивный повтор", 90, 74, C, true), // pity [U]
    b("103", "Эхо W-движков", 80, 64, W, true),       // pity [U]
    b("1", "Стабильный канал", 90, 74, N, false),
    b("5", "Канал Банбу", 80, 64, N, false),          // [U]
];
// Endfield: 6★ hard 80 / soft ~65, 5★ every 10; weapon banner 40 [U]; beginner 40 [U].
const ENDFIELD: &[BannerDef] = &[
    ef_special(),
    ef_weapon(),
    b("standard", "Стандартный поиск", 80, 65, N, false),
    b("beginner", "Поиск новичка", 40, 40, N, false),
];

pub fn banners(game: GameId) -> &'static [BannerDef] {
    match game {
        GameId::Genshin => GENSHIN,
        GameId::Hsr => HSR,
        GameId::Zzz => ZZZ,
        GameId::Endfield => ENDFIELD,
    }
}

pub fn banner_def(game: GameId, key: &str) -> BannerDef {
    banners(game).iter().copied().find(|d| d.key == key).unwrap_or(BannerDef {
        key: "",
        name: "Другой баннер",
        hard: 90,
        soft: 74,
        mid_hard: 10,
        odds: None,
        loss_guarantee: true,
        featured_cap: None,
        per_instance_pity: false,
        supply: None,
        milestones: &[],
        optional: true,
    })
}

/// (top rank, mid rank, top label, mid label). ZZZ rank_type: 4 = S, 3 = A, 2 = B.
pub fn ranks(game: GameId) -> (u8, u8, &'static str, &'static str) {
    match game {
        GameId::Zzz => (4, 3, "S", "A"),
        GameId::Endfield => (6, 5, "6★", "5★"),
        _ => (5, 4, "5★", "4★"),
    }
}

/// Off-rate (standard pool) top-rarity item. `since` = server date it joined the pool, so
/// older drops of a later-added character are still judged against the pool of their time.
struct Std {
    id: &'static str,
    names: &'static [&'static str],
    since: Option<&'static str>,
}

const fn s(id: &'static str, names: &'static [&'static str]) -> Std {
    Std { id, names, since: None }
}

const fn since(id: &'static str, date: &'static str, names: &'static [&'static str]) -> Std {
    Std { id, names, since: Some(date) }
}

// Matched by item_id (HSR/ZZZ, Genshin when present) or by en/ru name. The pool changes with game
// updates; drops a user got on the standard banner are added automatically (see `StandardPool`).
const GENSHIN_STD: &[Std] = &[
    s("10000016", &["Diluc", "Дилюк"]),
    s("10000003", &["Jean", "Джинн"]),
    s("10000042", &["Keqing", "Кэ Цин"]),
    s("10000041", &["Mona", "Мона"]),
    s("10000035", &["Qiqi", "Ци Ци"]),
    // A character joins the pool with the update after her own debut banner, never during it.
    // Dates are the day before the update: the America server (UTC-5) gets it in the evening before.
    since("10000069", "2022-09-28", &["Tighnari", "Тигнари"]),
    since("10000079", "2023-04-11", &["Dehya", "Дэхья"]), // 3.6; debut banner in 3.5
    since("10000109", "2025-03-25", &["Yumemizuki Mizuki", "Юмэмидзуки Мидзуки"]), // 5.5; debut in 5.4
    s("15502", &["Amos' Bow", "Лук Амоса"]),
    s("15501", &["Skyward Harp", "Небесное крыло"]),
    s("11501", &["Aquila Favonia", "Меч Сокола"]),
    s("11502", &["Skyward Blade", "Небесный меч"]),
    s("14502", &["Lost Prayer to the Sacred Winds", "Молитва святым ветрам"]),
    s("14501", &["Skyward Atlas", "Небесный атлас"]),
    s("13505", &["Primordial Jade Winged-Spear", "Нефритовый коршун"]),
    s("13502", &["Skyward Spine", "Небесная ось"]),
    s("12502", &["Wolf's Gravestone", "Волчья погибель"]),
    s("12501", &["Skyward Pride", "Небесное величие"]),
];
// HSR 3.2 added Seele, Blade and Fu Xuan to the off-rate pool, 4.2 (3rd anniversary) added
// Silver Wolf, Yunli and Argenti. They never drop on the Stellar Warp, so the account history cannot
// teach them: they have to be listed here. Dates are the day before the update (America server).
const HSR_STD: &[Std] = &[
    s("1003", &["Himeko", "Химеко"]),
    s("1004", &["Welt", "Вельт"]),
    s("1101", &["Bronya", "Броня"]),
    s("1104", &["Gepard", "Гепард"]),
    s("1107", &["Clara", "Клара"]),
    s("1209", &["Yanqing", "Яньцин"]),
    s("1211", &["Bailu", "Байлу"]),
    since("1102", "2025-04-08", &["Seele", "Зеле"]),
    since("1205", "2025-04-08", &["Blade", "Блэйд"]),
    since("1208", "2025-04-08", &["Fu Xuan", "Фу Сюань"]),
    since("1006", "2026-04-21", &["Silver Wolf", "Серебряный Волк"]),
    since("1221", "2026-04-21", &["Yunli", "Юньли"]),
    since("1302", "2026-04-21", &["Argenti", "Аргенти"]),
    s("23000", &["Night on the Milky Way", "Ночь на Млечном Пути"]),
    s("23002", &["Something Irreplaceable", "Что-то незаменимое"]),
    s("23003", &["But the Battle Isn't Over", "Но битва ещё не окончена"]),
    s("23004", &["In the Name of the World", "Во имя мира"]),
    s("23005", &["Moment of Victory", "Момент победы"]),
    s("23012", &["Sleep Like the Dead", "Спи как убитый"]),
    s("23013", &["Time Waits for No One", "Время никого не ждёт"]),
];
const ZZZ_STD: &[Std] = &[
    s("1021", &["Nekomata", "Нэкомата"]),
    s("1041", &["Soldier 11", "Солдат 11"]),
    s("1141", &["Von Lycaon", "Фон Ликаон"]),
    s("1181", &["Grace", "Грейс"]),
    s("1191", &["Koleda", "Коледа"]),
    s("1211", &["Rina", "Рина"]),
    // W-engines: matched by name only (item ids not verified).
    s("", &["Steel Cushion", "Стальная подушка"]),
    s("", &["The Brimstone", "Сера"]),
    s("", &["Hellfire Gears", "Шестерни адского пламени"]),
    s("", &["The Restrained", "Сдержанный"]),
    s("", &["Fusion Compiler", "Компилятор синтеза"]),
    s("", &["Weeping Cradle", "Плачущая колыбель"]),
];

// Endfield standard 6★ operators (Basic Headhunting pool); matched by charId.
const ENDFIELD_STD: &[Std] = &[
    s("chr_0009_azrila", &["Ember", "Эмбер"]),
    s("chr_0015_lifeng", &["Lifeng", "Лифэн"]),
    s("chr_0025_ardelia", &["Ardelia", "Ардели", "Арделия"]),
    s("chr_0026_lastrite", &["Last Rite", "Последний обряд"]),
    s("chr_0029_pograni", &["Pogranichnik", "Пограничник"]),
];

fn standard_banner(game: GameId) -> &'static str {
    match game {
        GameId::Genshin => "200",
        GameId::Hsr | GameId::Zzz => "1",
        GameId::Endfield => "standard",
    }
}

fn norm(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).map(|c| if c == 'ё' { 'е' } else { c }).collect()
}

/// Standard pool for one account: the built-in list plus every top-rarity item the account
/// pulled on the standard banner (so pool changes after this build are still picked up).
#[derive(Default)]
pub struct StandardPool {
    builtin: &'static [Std],
    seen_ids: Vec<String>,
    seen_names: Vec<String>,
    /// item_id -> release time (unix seconds), from the game database (Nanoka).
    release: HashMap<String, i64>,
    /// Banner instance (`gacha_id`) -> featured top-rarity item id, when a banner table is known.
    featured: HashMap<String, String>,
}

impl StandardPool {
    pub fn new(game: GameId, all_records: &[Record]) -> Self {
        let builtin = match game {
            GameId::Genshin => GENSHIN_STD,
            GameId::Hsr => HSR_STD,
            GameId::Zzz => ZZZ_STD,
            GameId::Endfield => ENDFIELD_STD,
        };
        let (top, ..) = ranks(game);
        let std_key = standard_banner(game);
        let mut pool = StandardPool { builtin, ..Default::default() };
        for r in all_records.iter().filter(|r| r.banner_type == std_key && r.rank >= top) {
            if let Some(id) = &r.item_id {
                pool.seen_ids.push(id.clone());
            }
            pool.seen_names.push(norm(&r.name));
        }
        pool
    }

    pub fn with_release(mut self, release: HashMap<String, i64>) -> Self {
        self.release = release;
        self
    }

    pub fn with_featured(mut self, featured: HashMap<String, String>) -> Self {
        self.featured = featured;
        self
    }

    fn release_of(&self, r: &Record) -> Option<i64> {
        r.item_id.as_ref().and_then(|id| self.release.get(id)).copied()
    }

    fn contains(&self, r: &Record) -> bool {
        let name = norm(&r.name);
        let date = r.time.get(..10).unwrap_or("");
        let builtin = self.builtin.iter().any(|e| {
            let hit = (!e.id.is_empty() && r.item_id.as_deref() == Some(e.id)) || e.names.iter().any(|n| norm(n) == name);
            hit && e.since.is_none_or(|d| date >= d)
        });
        builtin
            || r.item_id.as_ref().is_some_and(|id| self.seen_ids.contains(id))
            || self.seen_names.contains(&name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FiftyFifty {
    Won,
    Lost,
    Guaranteed,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopDrop {
    pub id: String,
    pub name: String,
    pub item_id: Option<String>,
    pub item_type: Option<String>,
    pub time: String,
    /// Pull number since the previous top drop (1-based).
    pub pity: u32,
    pub fifty_fifty: Option<FiftyFifty>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BannerStats {
    pub key: String,
    pub name: String,
    pub total: u32,
    /// Free pulls (Endfield), not counted in pity.
    pub free: u32,
    pub top_count: u32,
    pub mid_count: u32,
    pub pity_top: u32,
    pub pity_mid: u32,
    pub hard_pity: u32,
    pub soft_pity: u32,
    pub mid_hard_pity: u32,
    pub avg_top_pity: Option<f64>,
    /// Drops newest first.
    pub top_drops: Vec<TopDrop>,
    pub has_fifty_fifty: bool,
    /// "50/50" or "75/25" when `has_fifty_fifty`.
    pub odds: Option<&'static str>,
    /// Per-banner featured guarantee (Endfield 120) for the newest banner instance.
    pub featured: Option<FeaturedProgress>,
    pub won: u32,
    pub lost: u32,
    /// Next top drop on this banner is guaranteed to be the featured one.
    pub guaranteed: bool,
    pub first_time: Option<String>,
    pub last_time: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeaturedProgress {
    /// Banner instance name (e.g. Endfield `poolName`), if the API gave one.
    pub pool_name: Option<String>,
    /// Paid pulls made on that banner instance.
    pub pulls: u32,
    pub cap: u32,
    /// The featured item was already obtained there: the guarantee is used up.
    pub obtained: bool,
    /// Pulls per supply (Endfield Arsenal: 10), for showing progress in supplies.
    pub supply: Option<u32>,
    pub milestones: Vec<Milestone>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Milestone {
    pub label: String,
    /// Paid pulls on the banner instance needed for the reward.
    pub at: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GachaStats {
    pub top_rank: u8,
    pub mid_rank: u8,
    pub top_label: String,
    pub mid_label: String,
    pub total: u32,
    pub banners: Vec<BannerStats>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordView {
    pub id: String,
    pub name: String,
    pub item_type: Option<String>,
    pub rank: u8,
    pub time: String,
    /// Pity at which a top / mid item dropped, else 0.
    pub pity: u32,
    pub free: bool,
    /// Sequential pull number on the banner (1 = first ever stored).
    pub number: u32,
    pub fifty_fifty: Option<FiftyFifty>,
}

/// Banner instance id of a record. ZZZ sends `gacha_id` "0" for every pull, which is no id at all.
fn instance(r: &Record) -> Option<&str> {
    r.gacha_id.as_deref().filter(|g| !g.is_empty() && *g != "0")
}

fn item_key(r: &Record) -> String {
    r.item_id.clone().filter(|id| !id.is_empty()).unwrap_or_else(|| norm(&r.name))
}

/// Decide won / lost / guaranteed for every top drop of one limited banner (oldest first).
///
/// The off-rate pool changes over time, so the built-in list is only a hint. Each banner instance
/// (`gacha_id`) has one featured item, and it is inferred from the account's own pulls:
/// - the drop right after a lost 50/50 is the featured item of its banner instance;
/// - a known standard item (built-in list by date, standard-banner drops, earlier losses) is a loss;
/// - when different non-standard items dropped on one banner instance, the newest release is
///   the featured one (a banner's rate-up is never older than the off-rate pool it beat).
fn resolve_odds(game: GameId, def: &BannerDef, pool: &StandardPool, records: &[Record]) -> HashMap<String, FiftyFifty> {
    let (top, ..) = ranks(game);
    // Paid pull number within its banner instance, for the per-banner featured guarantee.
    let mut per_instance: HashMap<&str, u32> = HashMap::new();
    let mut instance_pull: HashMap<&str, u32> = HashMap::new();
    for r in records.iter().filter(|r| !r.free) {
        if let Some(g) = instance(r) {
            let n = per_instance.entry(g).or_default();
            *n += 1;
            instance_pull.insert(r.id.as_str(), *n);
        }
    }
    let drops: Vec<&Record> = records.iter().filter(|r| !r.free && r.rank >= top).collect();
    let mut learned: HashSet<String> = HashSet::new();

    // Candidate featured items per banner instance, best guess first.
    let mut groups: HashMap<&str, Vec<&Record>> = HashMap::new();
    for r in &drops {
        if let Some(g) = instance(r) {
            groups.entry(g).or_default().push(r);
        }
    }
    let mut guess: HashMap<&str, String> = HashMap::new();
    for (g, items) in &groups {
        // Newest release first; then (HSR only, ids grow with releases) the higher item id;
        // then the item that dropped more often on this banner instance.
        let rank_of = |r: &Record| -> (i64, i64, usize) {
            let id_num = r.item_id.as_deref().and_then(|id| id.parse::<i64>().ok()).unwrap_or(0);
            let count = items.iter().filter(|x| item_key(x) == item_key(r)).count();
            (pool.release_of(r).unwrap_or(i64::MIN), if game == GameId::Hsr { id_num } else { 0 }, count)
        };
        let mut candidates: Vec<&Record> = items.iter().copied().filter(|r| !pool.contains(r)).collect();
        candidates.sort_by_key(|r| item_key(r));
        candidates.dedup_by_key(|r| item_key(r));
        match candidates.len() {
            0 => {}
            1 => {
                guess.insert(g, item_key(candidates[0]));
            }
            _ => {
                candidates.sort_by_key(|r| std::cmp::Reverse(rank_of(r)));
                // Only trust the ordering when it actually separates the top two.
                if rank_of(candidates[0]) != rank_of(candidates[1]) {
                    guess.insert(g, item_key(candidates[0]));
                }
            }
        }
    }

    let mut known: HashMap<&str, String> = HashMap::new();
    let mut featured_got: HashSet<&str> = HashSet::new();
    let mut out = HashMap::new();
    let mut guarantee = false;
    for r in drops {
        let key = item_key(r);
        let g = instance(r);
        let table = g.and_then(|g| pool.featured.get(g));
        let capped = def.featured_cap.is_some_and(|cap| {
            g.is_some_and(|g| !featured_got.contains(g))
                && instance_pull.get(r.id.as_str()).is_some_and(|n| *n >= cap)
                && match table {
                    Some(f) => r.item_id.as_deref() == Some(f.as_str()),
                    None => !pool.contains(r),
                }
        });
        let result = if guarantee || capped {
            if let Some(g) = g {
                known.insert(g, key.clone());
            }
            FiftyFifty::Guaranteed
        } else {
            // A banner table (Endfield) names the featured item outright; otherwise infer it.
            if let Some(f) = g.and_then(|g| pool.featured.get(g)) {
                let won = r.item_id.as_deref() == Some(f.as_str());
                if won {
                    if let Some(g) = g {
                        featured_got.insert(g);
                    }
                }
                let result = if won { FiftyFifty::Won } else { FiftyFifty::Lost };
                guarantee = def.loss_guarantee && !won;
                out.insert(r.id.clone(), result);
                continue;
            }
            let featured = g.and_then(|g| known.get(g).or(guess.get(g)));
            let lost = pool.contains(r) || learned.contains(&key) || featured.is_some_and(|f| *f != key);
            if lost {
                learned.insert(key);
                FiftyFifty::Lost
            } else {
                if let Some(g) = g {
                    known.insert(g, key);
                }
                FiftyFifty::Won
            }
        };
        if result != FiftyFifty::Lost {
            if let Some(g) = g {
                featured_got.insert(g);
            }
        }
        guarantee = def.loss_guarantee && result == FiftyFifty::Lost;
        out.insert(r.id.clone(), result);
    }
    out
}

/// Walk one banner's records (oldest first). Calls `visit(record, number, pity_at_drop, 50/50)`.
fn walk(game: GameId, def: &BannerDef, pool: &StandardPool, records: &[Record], mut visit: impl FnMut(&Record, u32, u32, Option<FiftyFifty>)) -> (u32, u32, bool) {
    let (top, mid, ..) = ranks(game);
    let (mut since_top, mut since_mid) = (0u32, 0u32);
    let mut lost_last = false;
    let mut number = 0;
    let decided = if def.odds.is_some() { resolve_odds(game, def, pool, records) } else { HashMap::new() };
    // Per-instance counters (Endfield Arsenal): (since_top, since_mid) for every banner instance.
    let mut per: HashMap<String, (u32, u32)> = HashMap::new();
    let mut current: Option<String> = None;
    for r in records {
        if r.free {
            visit(r, number, 0, None);
            continue;
        }
        if def.per_instance_pity {
            let g = r.gacha_id.clone().unwrap_or_default();
            if current.as_ref() != Some(&g) {
                if let Some(prev) = current.take() {
                    per.insert(prev, (since_top, since_mid));
                }
                (since_top, since_mid) = per.get(&g).copied().unwrap_or((0, 0));
                current = Some(g);
            }
        }
        number += 1;
        since_top += 1;
        since_mid += 1;
        let mut pity = 0;
        let mut ff = None;
        if r.rank >= top {
            pity = since_top;
            if let Some(&result) = decided.get(&r.id) {
                lost_last = def.loss_guarantee && result == FiftyFifty::Lost;
                ff = Some(result);
            }
            since_top = 0;
            since_mid = 0; // "4★ or higher" guarantee is satisfied by a top drop too
        } else if r.rank >= mid {
            pity = since_mid;
            since_mid = 0;
        }
        visit(r, number, pity, ff);
    }
    (since_top, since_mid, lost_last)
}

pub fn banner_stats(game: GameId, key: &str, pool: &StandardPool, records: &[Record]) -> BannerStats {
    let def = banner_def(game, key);
    let (top, mid, ..) = ranks(game);
    let mut drops = Vec::new();
    let (mut total, mut free, mut top_count, mut mid_count, mut won, mut lost) = (0, 0, 0, 0, 0, 0);
    let (pity_top, pity_mid, guaranteed) = walk(game, &def, pool, records, |r, _n, pity, ff| {
        if r.free {
            free += 1;
            return;
        }
        total += 1;
        if r.rank >= top {
            top_count += 1;
            match ff {
                Some(FiftyFifty::Won) => won += 1,
                Some(FiftyFifty::Lost) => lost += 1,
                _ => {}
            }
            drops.push(TopDrop {
                id: r.id.clone(),
                name: r.name.clone(),
                item_id: r.item_id.clone(),
                item_type: r.item_type.clone(),
                time: r.time.clone(),
                pity,
                fifty_fifty: ff,
            });
        } else if r.rank == mid {
            mid_count += 1;
        }
    });
    let featured = def.featured_cap.and_then(|cap| {
        let current = records.iter().rev().find_map(|r| instance(r).map(String::from))?;
        let mine: Vec<&Record> = records.iter().filter(|r| r.gacha_id.as_deref() == Some(current.as_str())).collect();
        let pool_name = mine.iter().rev().find_map(|r| {
            let raw: serde_json::Value = serde_json::from_str(r.raw.as_deref()?).ok()?;
            raw["poolName"].as_str().filter(|n| !n.is_empty()).map(String::from)
        });
        let ids: HashSet<&str> = mine.iter().map(|r| r.id.as_str()).collect();
        Some(FeaturedProgress {
            pool_name,
            pulls: mine.iter().filter(|r| !r.free).count() as u32,
            cap,
            obtained: drops.iter().any(|d| {
                ids.contains(d.id.as_str()) && matches!(d.fifty_fifty, Some(FiftyFifty::Won | FiftyFifty::Guaranteed))
            }),
            supply: def.supply,
            milestones: def.milestones.iter().map(|&(label, at)| Milestone { label: label.into(), at }).collect(),
        })
    });
    let avg = (!drops.is_empty()).then(|| drops.iter().map(|d| d.pity as f64).sum::<f64>() / drops.len() as f64);
    drops.reverse();
    BannerStats {
        key: key.to_string(),
        name: if def.key.is_empty() { format!("Баннер {key}") } else { def.name.to_string() },
        total,
        free,
        top_count,
        mid_count,
        pity_top,
        pity_mid,
        hard_pity: def.hard,
        soft_pity: def.soft,
        mid_hard_pity: def.mid_hard,
        avg_top_pity: avg,
        top_drops: drops,
        has_fifty_fifty: def.odds.is_some(),
        odds: def.odds,
        featured,
        won,
        lost,
        guaranteed: def.odds.is_some() && guaranteed,
        first_time: records.first().map(|r| r.time.clone()),
        last_time: records.last().map(|r| r.time.clone()),
    }
}

/// Stats for every banner with records, in the table order; unknown banners at the end.
pub fn account_stats(
    game: GameId,
    records: &[Record],
    release: HashMap<String, i64>,
    featured: HashMap<String, String>,
) -> GachaStats {
    let (top, mid, tl, ml) = ranks(game);
    let pool = StandardPool::new(game, records).with_release(release).with_featured(featured);
    let mut keys: Vec<String> = banners(game).iter().map(|d| d.key.to_string()).collect();
    for r in records {
        if !keys.contains(&r.banner_type) {
            keys.push(r.banner_type.clone());
        }
    }
    let banners: Vec<BannerStats> = keys
        .iter()
        .filter_map(|k| {
            let recs: Vec<Record> = records.iter().filter(|r| &r.banner_type == k).cloned().collect();
            (!recs.is_empty()).then(|| banner_stats(game, k, &pool, &recs))
        })
        .collect();
    GachaStats {
        top_rank: top,
        mid_rank: mid,
        top_label: tl.into(),
        mid_label: ml.into(),
        total: banners.iter().map(|b| b.total).sum(),
        banners,
    }
}

/// Records of one banner newest first, with pity annotations.
/// `all_records` = every record of the account (for the standard pool), `records` = this banner's.
pub fn record_views(
    game: GameId,
    key: &str,
    all_records: &[Record],
    records: &[Record],
    release: HashMap<String, i64>,
    featured: HashMap<String, String>,
) -> Vec<RecordView> {
    let def = banner_def(game, key);
    let pool = StandardPool::new(game, all_records).with_release(release).with_featured(featured);
    let mut out = Vec::with_capacity(records.len());
    walk(game, &def, &pool, records, |r, number, pity, ff| {
        out.push(RecordView {
            id: r.id.clone(),
            name: r.name.clone(),
            item_type: r.item_type.clone(),
            rank: r.rank,
            time: r.time.clone(),
            pity,
            free: r.free,
            number,
            fifty_fifty: ff,
        })
    });
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(i: i64, rank: u8, name: &str) -> Record {
        Record {
            id: i.to_string(),
            ord: i,
            banner_type: "11".into(),
            gacha_type: "11".into(),
            gacha_id: None,
            item_id: None,
            name: name.into(),
            item_type: None,
            rank,
            time: format!("2024-01-01 00:{:02}:{:02}", i / 60, i % 60),
            free: false,
            raw: None,
        }
    }

    /// Build a banner: `pattern` = list of (pulls_until_drop, rank, name).
    fn build(pattern: &[(u32, u8, &str)]) -> Vec<Record> {
        let mut out = Vec::new();
        let mut i = 0;
        for &(n, rank, name) in pattern {
            for _ in 1..n {
                i += 1;
                out.push(r(i, 3, "Junk"));
            }
            i += 1;
            out.push(r(i, rank, name));
        }
        out
    }

    #[test]
    fn computes_pity_counters_and_averages() {
        let mut recs = build(&[(10, 4, "A"), (70, 5, "Seele"), (5, 4, "B")]);
        for k in 0..3 {
            recs.push(r(1000 + k, 3, "Junk"));
        }
        let s = banner_stats(GameId::Hsr, "11", &StandardPool::new(GameId::Hsr, &recs), &recs);
        assert_eq!(s.total, 88);
        assert_eq!(s.top_count, 1);
        assert_eq!(s.mid_count, 2);
        assert_eq!(s.top_drops[0].pity, 80);
        assert_eq!(s.pity_top, 8, "5 to the 4★ + 3 more since the 5★");
        assert_eq!(s.pity_mid, 3);
        assert_eq!(s.avg_top_pity, Some(80.0));
        assert_eq!(s.hard_pity, 90);
    }

    #[test]
    fn detects_fifty_fifty_and_guarantee() {
        // win, lose (Bailu = standard), guaranteed, then lose again -> next is guaranteed
        let recs = build(&[(50, 5, "Seele"), (60, 5, "Bailu"), (30, 5, "Acheron"), (75, 5, "Himeko")]);
        let s = banner_stats(GameId::Hsr, "11", &StandardPool::new(GameId::Hsr, &recs), &recs);
        let res: Vec<_> = s.top_drops.iter().rev().map(|d| d.fifty_fifty).collect();
        assert_eq!(
            res,
            vec![Some(FiftyFifty::Won), Some(FiftyFifty::Lost), Some(FiftyFifty::Guaranteed), Some(FiftyFifty::Lost)]
        );
        assert_eq!((s.won, s.lost), (1, 2));
        assert!(s.guaranteed);
        assert_eq!(s.pity_top, 0);
        let pities: Vec<u32> = s.top_drops.iter().rev().map(|d| d.pity).collect();
        assert_eq!(pities, vec![50, 60, 30, 75]);
        // standard banners have no 50/50
        let st = banner_stats(GameId::Hsr, "1", &StandardPool::default(), &recs);
        assert!(st.top_drops.iter().all(|d| d.fifty_fifty.is_none()) && !st.guaranteed && st.odds.is_none());
    }

    #[test]
    fn standard_pool_respects_join_date_and_standard_banner() {
        // Silver Wolf (1006) joined the HSR off-rate pool in 4.2: before that she was a win.
        let mut early = r(1, 5, "Серебряный Волк");
        early.item_id = Some("1006".into());
        early.time = "2024-01-01 00:00:01".into();
        let mut late = early.clone();
        late.id = "2".into();
        late.time = "2026-05-20 17:51:18".into();
        let pool = StandardPool::new(GameId::Hsr, &[]);
        assert!(!pool.contains(&early));
        assert!(pool.contains(&late));
        // An item the account pulled on the standard banner counts as standard everywhere.
        let mut odd = r(3, 5, "Новый стандартный");
        odd.banner_type = "1".into();
        let mut on_event = odd.clone();
        on_event.banner_type = "11".into();
        assert!(StandardPool::new(GameId::Hsr, &[odd]).contains(&on_event));
        assert!(!pool.contains(&on_event));
    }

    #[test]
    fn debut_banner_is_not_a_lost_fifty_fifty() {
        // Mizuki debuted on her own 5.4 banner and joined the standard pool only in 5.5.
        let mut own = r(1, 5, "Юмэмидзуки Мидзуки");
        own.item_id = Some("10000109".into());
        own.time = "2025-02-20 12:00:00".into();
        let mut later = own.clone();
        later.id = "2".into();
        later.time = "2025-04-01 12:00:00".into();
        let pool = StandardPool::new(GameId::Genshin, &[]);
        assert!(!pool.contains(&own));
        assert!(pool.contains(&later));
        // HSR: Seele, Blade and Fu Xuan are off-rate drops from 3.2, Argenti only from 4.2.
        let hsr = StandardPool::new(GameId::Hsr, &[]);
        for (id, time, standard) in [
            ("1102", "2025-05-01 00:00:00", true),
            ("1205", "2025-05-01 00:00:00", true),
            ("1208", "2025-05-01 00:00:00", true),
            ("1205", "2025-01-01 00:00:00", false),
            ("1302", "2025-05-01 00:00:00", false),
            ("1302", "2026-05-01 00:00:00", true),
        ] {
            let mut x = r(3, 5, "x");
            x.item_id = Some(id.into());
            x.time = time.into();
            assert_eq!(hsr.contains(&x), standard, "{id} at {time}");
        }
    }

    #[test]
    fn infers_featured_item_per_banner_instance() {
        // Collab banner: Fu Xuan (old, not in the built-in list) then Saber on the same gacha_id.
        // Saber is newer, so she is the rate-up and Fu Xuan is a lost 50/50.
        let mut recs = build(&[(12, 5, "Fu Xuan"), (78, 5, "Saber")]);
        for x in &mut recs {
            x.banner_type = "21".into();
            x.gacha_id = Some("4001".into());
        }
        recs[11].item_id = Some("1208".into());
        recs[89].item_id = Some("1014".into());
        let release = HashMap::from([("1208".to_string(), 1_695_200_400), ("1014".to_string(), 1_752_224_400)]);
        let pool = StandardPool::new(GameId::Hsr, &recs).with_release(release);
        let s = banner_stats(GameId::Hsr, "21", &pool, &recs);
        let res: Vec<_> = s.top_drops.iter().rev().map(|d| d.fifty_fifty).collect();
        assert_eq!(res, vec![Some(FiftyFifty::Lost), Some(FiftyFifty::Guaranteed)]);
        assert!(!s.guaranteed);

        // Without release data the same pair stays a win (nothing to tell them apart)...
        let s = banner_stats(GameId::Hsr, "21", &StandardPool::new(GameId::Hsr, &recs), &recs);
        assert_eq!(s.top_drops.last().unwrap().fifty_fifty, Some(FiftyFifty::Won));

        // Without release data, the item that dropped more often on one banner is the featured one.
        let mut seq = build(&[(10, 5, "Unknown"), (20, 5, "Rate-up"), (30, 5, "Rate-up"), (40, 5, "Other")]);
        for x in &mut seq {
            x.gacha_id = Some("7".into());
        }
        let s = banner_stats(GameId::Hsr, "11", &StandardPool::default(), &seq);
        let res: Vec<_> = s.top_drops.iter().rev().map(|d| d.fifty_fifty).collect();
        // "Rate-up" dropped twice there, so it is taken as the featured item.
        use FiftyFifty::*;
        assert_eq!(res, vec![Some(Lost), Some(Guaranteed), Some(Won), Some(Lost)]);
    }

    #[test]
    fn endfield_loss_gives_no_guarantee_and_120_is_per_banner() {
        use FiftyFifty::*;
        let mut recs = build(&[(70, 6, "Ardelia"), (60, 6, "Ardelia"), (2, 6, "Featured")]);
        for (i, x) in recs.iter_mut().enumerate() {
            x.banner_type = "special".into();
            x.gacha_id = Some(if i < 125 { "special_1_6_1" } else { "special_1_7_1" }.into());
            x.rank = if x.name == "Junk" { 4 } else { 6 };
        }
        recs[69].item_id = Some("chr_0025_ardelia".into());
        recs[129].item_id = Some("chr_0025_ardelia".into());
        let pool = StandardPool::new(GameId::Endfield, &recs);
        let s = banner_stats(GameId::Endfield, "special", &pool, &recs);
        let res: Vec<_> = s.top_drops.iter().rev().map(|d| d.fifty_fifty).collect();
        // A loss does not make the next 6★ guaranteed.
        assert_eq!(res, vec![Some(Lost), Some(Lost), Some(Won)]);
        assert!(!s.guaranteed);
        let f = s.featured.unwrap();
        assert_eq!((f.pulls, f.cap, f.obtained), (7, 120, true));

        // 120th paid pull on one banner instance: the featured operator is guaranteed there.
        let mut long = build(&[(70, 6, "Ardelia"), (50, 6, "Featured")]);
        for x in &mut long {
            x.banner_type = "special".into();
            x.gacha_id = Some("special_1_7_1".into());
            x.rank = if x.name == "Junk" { 4 } else { 6 };
        }
        long[69].item_id = Some("chr_0025_ardelia".into());
        let s = banner_stats(GameId::Endfield, "special", &StandardPool::new(GameId::Endfield, &long), &long);
        let res: Vec<_> = s.top_drops.iter().rev().map(|d| d.fifty_fifty).collect();
        assert_eq!(res, vec![Some(Lost), Some(Guaranteed)]);
    }

    #[test]
    fn endfield_arsenal_uses_banner_table_and_per_banner_pity() {
        use FiftyFifty::*;
        // Two weapon banners interleaved: counters do not mix.
        let mut recs = build(&[(30, 6, "Off"), (10, 6, "Feat"), (5, 6, "Feat")]);
        for (i, x) in recs.iter_mut().enumerate() {
            x.banner_type = "weapon".into();
            x.rank = if x.name == "Junk" { 4 } else { 6 };
            x.gacha_id = Some(if i < 40 { "rerun_wpn_a" } else { "rerun_wpn_b" }.into());
            x.item_id = Some(match x.name.as_str() { "Off" => "wpn_off", "Feat" => "wpn_feat", _ => "junk" }.into());
        }
        let table = HashMap::from([
            ("rerun_wpn_a".to_string(), "wpn_feat".to_string()),
            ("rerun_wpn_b".to_string(), "wpn_other".to_string()),
        ]);
        let pool = StandardPool::new(GameId::Endfield, &recs).with_featured(table);
        let s = banner_stats(GameId::Endfield, "weapon", &pool, &recs);
        assert_eq!(s.odds, Some("25/75"));
        let res: Vec<_> = s.top_drops.iter().rev().map(|d| d.fifty_fifty).collect();
        // Off on A lost, Feat on A won (no guarantee from the loss), Feat on B is not B's featured.
        assert_eq!(res, vec![Some(Lost), Some(Won), Some(Lost)]);
        let pities: Vec<u32> = s.top_drops.iter().rev().map(|d| d.pity).collect();
        assert_eq!(pities, vec![30, 10, 5], "pity restarts on the second banner");
        assert_eq!(s.pity_top, 0);
        let f = s.featured.unwrap();
        assert_eq!((f.pulls, f.cap, f.obtained, f.supply), (5, 80, false, Some(10)));
        assert_eq!(f.milestones.iter().map(|m| m.at).collect::<Vec<_>>(), vec![100, 180]);
    }

    #[test]
    fn zzz_zero_gacha_id_is_not_one_shared_banner() {
        use FiftyFifty::*;
        // ZZZ: every record has gacha_id "0". Nekomata (standard) lost, Remiella guaranteed,
        // then a different limited agent is a won 50/50, not a loss against Remiella.
        let mut recs = build(&[(63, 4, "Нэкомата"), (82, 4, "Ремиэлла"), (82, 4, "Рассвет")]);
        for x in &mut recs {
            x.banner_type = "2".into();
            x.gacha_id = Some("0".into());
            if x.name == "Junk" {
                x.rank = 2;
            }
        }
        recs[62].item_id = Some("1021".into());
        recs[144].item_id = Some("1581".into());
        recs[226].item_id = Some("1601".into());
        let s = banner_stats(GameId::Zzz, "2", &StandardPool::new(GameId::Zzz, &recs), &recs);
        let res: Vec<_> = s.top_drops.iter().rev().map(|d| d.fifty_fifty).collect();
        assert_eq!(res, vec![Some(Lost), Some(Guaranteed), Some(Won)]);
    }

    #[test]
    fn light_cone_banner_reports_75_25() {
        let mut recs = build(&[(40, 5, "Signature LC"), (50, 5, "Something Irreplaceable"), (20, 5, "Signature LC")]);
        for x in &mut recs {
            x.banner_type = "12".into();
        }
        let s = banner_stats(GameId::Hsr, "12", &StandardPool::new(GameId::Hsr, &[]), &recs);
        assert_eq!(s.odds, Some("75/25"));
        let res: Vec<_> = s.top_drops.iter().rev().map(|d| d.fifty_fifty).collect();
        assert_eq!(res, vec![Some(FiftyFifty::Won), Some(FiftyFifty::Lost), Some(FiftyFifty::Guaranteed)]);
    }

    #[test]
    fn zzz_ranks_and_free_pulls() {
        let mut recs = build(&[(3, 3, "A-rank"), (2, 4, "Ellen")]);
        for x in recs.iter_mut().filter(|x| x.name == "Junk") {
            x.rank = 2; // ZZZ B-rank filler
        }
        let mut free = r(500, 4, "Free S");
        free.free = true;
        recs.insert(1, free);
        let s = banner_stats(GameId::Zzz, "2", &StandardPool::new(GameId::Zzz, &recs), &recs);
        assert_eq!((s.total, s.free, s.top_count, s.mid_count), (5, 1, 1, 1));
        assert_eq!(s.top_drops[0].pity, 5, "free pull does not advance pity");
        let views = record_views(GameId::Zzz, "2", &recs, &recs, HashMap::new(), HashMap::new());
        assert_eq!(views[0].name, "Ellen");
        assert_eq!(views[0].number, 5);
        assert_eq!(views[0].pity, 5);
    }

    #[test]
    fn account_stats_orders_banners_and_keeps_unknown() {
        let mut recs = build(&[(5, 5, "Keqing")]);
        for x in &mut recs {
            x.banner_type = "200".into();
        }
        let mut odd = r(900, 3, "x");
        odd.banner_type = "999".into();
        recs.push(odd);
        let s = account_stats(GameId::Genshin, &recs, HashMap::new(), HashMap::new());
        assert_eq!(s.banners.iter().map(|b| b.key.as_str()).collect::<Vec<_>>(), vec!["200", "999"]);
        assert_eq!(s.banners[1].name, "Баннер 999");
        assert_eq!(s.total, 6);
    }
}
