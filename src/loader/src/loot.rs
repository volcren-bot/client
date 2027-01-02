use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

const FORMAT: u32 = 4;
const WIKI_API: &str = "https://oldschool.runescape.wiki/api.php";
const TIMEOUT: Duration = Duration::from_secs(30);
const MAX_BODY: u64 = 32 * 1024 * 1024;
const NOTED: &str = " (noted)";
const PAGE: usize = 5000;
const MAX_PAGES: usize = 20;
const PRICES_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub noted: bool,
    pub rarity: String,
    pub qty_low: u64,
    pub qty_high: u64,
    pub wiki_value: u64,
    pub monsters: Vec<String>,
}

impl Row {
    fn custom(name: &str) -> Self {
        Self {
            id: injector::form::loot_row_id(name),
            name: name.to_owned(),
            noted: name.ends_with(NOTED),
            rarity: String::new(),
            qty_low: 0,
            qty_high: 0,
            wiki_value: 0,
            monsters: Vec::new(),
        }
    }

    pub fn is_custom(&self) -> bool {
        self.monsters.is_empty()
    }

    fn mean_qty(&self) -> f64 {
        (self.qty_low + self.qty_high) as f64 / 2.0
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Table {
    pub npcs: Vec<u32>,
    pub fetched: String,
    pub rows: Vec<Row>,
}

pub type Fetch<'a> = &'a mut dyn FnMut(&str) -> Result<String, String>;

pub fn sorted(npcs: &[u32]) -> Vec<u32> {
    let mut ids = npcs.to_vec();
    ids.sort_unstable();
    ids.dedup();
    ids
}

pub fn file_name(npcs: &[u32]) -> String {
    let ids = sorted(npcs);
    let joined = ids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let hash = Sha256::digest(joined.as_bytes());
    let hex: String = hash[..8].iter().map(|b| format!("{b:02x}")).collect();
    format!("{FORMAT}-{}-{hex}.json", ids.first().copied().unwrap_or(0))
}

fn dir() -> Result<PathBuf, String> {
    crate::paths::project_dirs()
        .map(|dirs| dirs.data_dir().join("loot"))
        .ok_or_else(|| "no data folder for loot tables".to_owned())
}

pub fn cached(dir: &Path, npcs: &[u32]) -> Option<Table> {
    let text = std::fs::read_to_string(dir.join(file_name(npcs))).ok()?;
    let table: Table = serde_json::from_str(&text).ok()?;
    (table.npcs == sorted(npcs)).then_some(table)
}

fn save(dir: &Path, table: &Table) -> Result<(), String> {
    let text = serde_json::to_string(table).map_err(|e| e.to_string())?;
    injector::files::write_atomic(&dir.join(file_name(&table.npcs)), text.as_bytes())
        .map_err(|e| format!("Couldn't save the loot table: {e}"))
}

pub fn table(npcs: &[u32]) -> Result<Table, String> {
    table_in(&dir()?, npcs, &mut wiki_fetch(), &today())
}

pub fn update(npcs: &[u32]) -> Result<Table, String> {
    update_in(&dir()?, npcs, &mut wiki_fetch(), &today())
}

pub fn table_in(dir: &Path, npcs: &[u32], fetch: Fetch, today: &str) -> Result<Table, String> {
    match cached(dir, npcs) {
        Some(table) => Ok(table),
        None => update_in(dir, npcs, fetch, today),
    }
}

pub fn update_in(dir: &Path, npcs: &[u32], fetch: Fetch, today: &str) -> Result<Table, String> {
    let table = fetch_table(npcs, fetch, today)?;
    save(dir, &table)?;
    Ok(table)
}

fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
}

fn any_of(key: &str, values: &[String]) -> String {
    let terms: Vec<String> = values
        .iter()
        .map(|v| format!("{{{},{}}}", quoted(key), quoted(v)))
        .collect();
    format!("bucket.Or({})", terms.join(","))
}

fn all_rows(fetch: Fetch, query: &str) -> Result<Vec<Value>, String> {
    let mut rows = Vec::new();
    for _ in 0..MAX_PAGES {
        let body = fetch(&format!(
            "{query}.limit({PAGE}).offset({}).run()",
            rows.len()
        ))?;
        let mut reply: Value =
            serde_json::from_str(&body).map_err(|e| format!("bad answer from the wiki: {e}"))?;
        if let Some(error) = reply.get("error") {
            return Err(format!("the wiki refused the query: {error}"));
        }
        let Some(Value::Array(page)) = reply.get_mut("bucket").map(Value::take) else {
            return Err("the wiki's answer has no rows".into());
        };
        let full = page.len() == PAGE;
        rows.extend(page);
        if !full {
            return Ok(rows);
        }
    }
    Err(format!(
        "the wiki's answer runs past {} rows",
        MAX_PAGES * PAGE
    ))
}

fn ids_of(row: &Value) -> Vec<String> {
    match row.get("id") {
        Some(Value::Array(ids)) => ids
            .iter()
            .filter_map(|id| {
                id.as_str()
                    .map(str::to_owned)
                    .or(id.as_u64().map(|n| n.to_string()))
            })
            .collect(),
        Some(Value::String(id)) => vec![id.clone()],
        Some(Value::Number(id)) => vec![id.to_string()],
        _ => Vec::new(),
    }
}

pub fn pages(npcs: &[u32], monsters: &[Value]) -> Result<Vec<String>, String> {
    let mut pages: Vec<String> = Vec::new();
    for npc in sorted(npcs) {
        let wanted = npc.to_string();
        let mut found = false;
        for row in monsters.iter().filter(|row| ids_of(row).contains(&wanted)) {
            if let Some(page) = row.get("page_name").and_then(Value::as_str) {
                found = true;
                if !pages.iter().any(|p| p == page) {
                    pages.push(page.to_owned());
                }
            }
        }
        if !found {
            return Err(format!("NPC {npc} has no page on the wiki"));
        }
    }
    Ok(pages)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    page: String,
    item: String,
    rarity: String,
    noted: bool,
    low: u64,
    high: u64,
    value: u64,
}

pub fn item_of(row_name: &str) -> &str {
    row_name.strip_suffix(NOTED).unwrap_or(row_name)
}

fn item_name(listed: &str) -> &str {
    listed.split('#').next().unwrap_or(listed).trim()
}

pub fn lines(rows: &[Value]) -> Result<Vec<Line>, String> {
    rows.iter()
        .map(|row| {
            let text = |key: &str| {
                row.get(key)
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .ok_or_else(|| format!("a wiki drop line has no {key}"))
            };
            let drop: Value = serde_json::from_str(&text("drop_json")?)
                .map_err(|e| format!("bad drop line on the wiki: {e}"))?;
            let number = |key: &str| {
                drop.get(key)
                    .and_then(Value::as_f64)
                    .map(|n| n.max(0.0).round() as u64)
            };
            let low = number("Quantity Low").unwrap_or(1);
            Ok(Line {
                page: text("page_name")?,
                item: item_name(&text("item_name")?).to_owned(),
                rarity: drop
                    .get("Rarity")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                noted: drop
                    .get("Drop Quantity")
                    .and_then(Value::as_str)
                    .is_some_and(|quantity| quantity.contains(NOTED.trim_start())),
                low,
                high: number("Quantity High").unwrap_or(low).max(low),
                value: number("Drop Value").unwrap_or(0),
            })
        })
        .collect()
}

fn chance(rarity: &str) -> f64 {
    if rarity.eq_ignore_ascii_case("always") {
        return 1.0;
    }
    let digits = rarity.replace(',', "");
    let Some((top, bottom)) = digits.split_once('/') else {
        return 0.0;
    };
    match (top.trim().parse::<f64>(), bottom.trim().parse::<f64>()) {
        (Ok(top), Ok(bottom)) if bottom > 0.0 => top / bottom,
        _ => 0.0,
    }
}

fn row_name(line: &Line, lines: &[Line]) -> String {
    let both = line.noted && lines.iter().any(|l| !l.noted && l.item == line.item);
    let suffix = if both { NOTED } else { "" };
    format!("{}{suffix}", line.item)
}

pub fn merge(lines: &[Line]) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    let mut best: Vec<(u64, f64)> = Vec::new();
    for line in lines {
        let name = row_name(line, lines);
        let id = injector::form::loot_row_id(&name);
        let stack = (line.low + line.high, chance(&line.rarity));
        match rows.iter().position(|row| row.id == id) {
            Some(at) => {
                let row = &mut rows[at];
                if !row.monsters.contains(&line.page) {
                    row.monsters.push(line.page.clone());
                }
                row.wiki_value = row.wiki_value.max(line.value);
                if stack.0 > best[at].0 || (stack.0 == best[at].0 && stack.1 > best[at].1) {
                    best[at] = stack;
                    row.qty_low = line.low;
                    row.qty_high = line.high;
                    row.rarity.clone_from(&line.rarity);
                }
            }
            None => {
                best.push(stack);
                rows.push(Row {
                    id,
                    name,
                    noted: line.noted,
                    rarity: line.rarity.clone(),
                    qty_low: line.low,
                    qty_high: line.high,
                    wiki_value: line.value,
                    monsters: vec![line.page.clone()],
                });
            }
        }
    }
    for row in &mut rows {
        row.monsters.sort();
    }
    rows.sort_by_key(|row| row.name.to_lowercase());
    rows
}

pub fn fetch_table(npcs: &[u32], fetch: Fetch, today: &str) -> Result<Table, String> {
    let ids: Vec<String> = sorted(npcs).iter().map(u32::to_string).collect();
    let monsters = all_rows(
        fetch,
        &format!(
            "bucket('infobox_monster').select('page_name','id').where({})",
            any_of("id", &ids)
        ),
    )?;
    let pages = pages(npcs, &monsters)?;
    let drops = all_rows(
        fetch,
        &format!(
            "bucket('dropsline').select('item_name','page_name','drop_json').where({})",
            any_of("page_name", &pages)
        ),
    )?;
    let lines = lines(&drops)?;
    if let Some(page) = pages.iter().find(|p| !lines.iter().any(|l| &l.page == *p)) {
        return Err(format!("the wiki lists no drops for {page}"));
    }
    Ok(Table {
        npcs: sorted(npcs),
        fetched: today.to_owned(),
        rows: merge(&lines),
    })
}

pub fn with_items(rows: &[Row], items: &[String]) -> Vec<Row> {
    let mut all = rows.to_vec();
    for name in items {
        let custom = Row::custom(name);
        match all.iter_mut().find(|row| row.id == custom.id) {
            Some(row) => row.name.clone_from(name),
            None => all.push(custom),
        }
    }
    all
}

fn get(agent: &ureq::Agent, url: &str, query: &[(&str, &str)]) -> Result<String, String> {
    agent
        .get(url)
        .query_pairs(query.iter().copied())
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .with_config()
        .limit(MAX_BODY)
        .read_to_string()
        .map_err(|e| e.to_string())
}

fn agent() -> ureq::Agent {
    crate::http::user_agent_builder(TIMEOUT).build().into()
}

fn wiki_fetch() -> impl FnMut(&str) -> Result<String, String> {
    let agent = agent();
    move |query| {
        get(
            &agent,
            WIKI_API,
            &[("action", "bucket"), ("format", "json"), ("query", query)],
        )
        .map_err(|e| format!("couldn't reach the wiki: {e}"))
    }
}

pub fn today() -> String {
    date(injector::files::unix_secs())
}

pub fn date(unix: u64) -> String {
    let days = (unix / 86_400) as i64 + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Prices {
    ids: HashMap<String, i32>,
    prices: HashMap<i32, u64>,
}

impl Prices {
    pub fn parse(mapping: &str, latest: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Item {
            id: i32,
            name: String,
        }
        #[derive(Deserialize)]
        struct Trade {
            high: Option<u64>,
            low: Option<u64>,
        }
        #[derive(Deserialize)]
        struct Latest {
            data: HashMap<i32, Trade>,
        }
        let items: Vec<Item> = serde_json::from_str(mapping)
            .map_err(|e| format!("bad item list from the price API: {e}"))?;
        let latest: Latest = serde_json::from_str(latest)
            .map_err(|e| format!("bad latest prices from the price API: {e}"))?;
        let mut ids: HashMap<String, i32> = HashMap::new();
        for item in items {
            ids.entry(item.name.trim().to_lowercase())
                .and_modify(|id| *id = (*id).min(item.id))
                .or_insert(item.id);
        }
        let prices = latest
            .data
            .into_iter()
            .filter_map(|(id, trade)| {
                let price = match (trade.high, trade.low) {
                    (Some(high), Some(low)) => (high + low) / 2,
                    (Some(one), None) | (None, Some(one)) => one,
                    (None, None) => return None,
                };
                Some((id, price))
            })
            .collect();
        Ok(Self { ids, prices })
    }

    #[cfg(test)]
    pub fn of(items: &[(&str, Option<u64>)]) -> Self {
        let mut prices = Self::default();
        for (id, (name, price)) in (1..).zip(items) {
            prices.ids.insert(name.to_lowercase(), id);
            if let Some(price) = price {
                prices.prices.insert(id, *price);
            }
        }
        prices
    }

    fn tradeable(&self, name: &str) -> bool {
        self.ids.contains_key(&name.trim().to_lowercase())
    }

    pub fn of_item(&self, id: i32) -> Option<u64> {
        self.prices.get(&id).copied()
    }

    fn price(&self, name: &str) -> Option<u64> {
        let id = self.ids.get(&name.trim().to_lowercase())?;
        self.prices.get(id).copied()
    }
}

pub fn worth(row: &Row, prices: Option<&Prices>) -> Option<u64> {
    if row.is_custom() || prices.is_some_and(|p| !p.tradeable(item_of(&row.name))) {
        return None;
    }
    let each = prices
        .and_then(|p| p.price(item_of(&row.name)))
        .unwrap_or(row.wiki_value);
    Some((each as f64 * row.mean_qty()).round() as u64)
}

static PRICES: Mutex<Option<(Instant, Arc<Prices>)>> = Mutex::new(None);

pub fn prices() -> Result<Arc<Prices>, String> {
    let mut held = PRICES.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((at, prices)) = held.as_ref()
        && at.elapsed() < PRICES_EVERY
    {
        return Ok(prices.clone());
    }
    let url = crate::api::config::Config::from_env().prices_url;
    if url.is_empty() {
        return Err("no price API is set".into());
    }
    let agent = agent();
    let fetch = |path: &str| {
        get(&agent, &format!("{url}/{path}"), &[])
            .map_err(|e| format!("couldn't reach the price API: {e}"))
    };
    let prices = Arc::new(Prices::parse(&fetch("mapping")?, &fetch("latest")?)?);
    *held = Some((Instant::now(), prices.clone()));
    Ok(prices)
}

pub fn column(row: &Row, prices: Option<&Prices>, spec: &injector::form::LootTable) -> usize {
    if worth(row, prices).is_none_or(|value| value >= spec.worth) {
        spec.above
    } else {
        spec.below
    }
}

pub fn picks(spec: &injector::form::LootTable) -> Result<Value, String> {
    let (rows, prices) = if spec.npcs.is_empty() {
        (Vec::new(), None)
    } else {
        (table(&spec.npcs)?.rows, prices().ok())
    };
    Ok(Value::Object(
        with_items(&rows, &spec.items)
            .iter()
            .map(|row| {
                let column = column(row, prices.as_deref(), spec);
                (
                    row.id.clone(),
                    Value::from(spec.columns[column].id.as_str()),
                )
            })
            .collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(
        page: &str,
        item: &str,
        rarity: &str,
        low: Option<u64>,
        high: u64,
        value: u64,
    ) -> Value {
        let mut drop =
            serde_json::json!({ "Rarity": rarity, "Quantity High": high, "Drop Value": value });
        if let Some(low) = low {
            drop["Quantity Low"] = low.into();
        }
        serde_json::json!({ "page_name": page, "item_name": item, "drop_json": drop.to_string() })
    }

    fn page_a() -> Vec<Value> {
        vec![
            line("Monster A", "Item A", "Always", Some(1), 2, 1),
            line("Monster A", "Item B", "1/128", Some(10), 20, 3),
            line("Monster A", "Item B", "1/64", Some(30), 30, 3),
            line("Monster A", "Item B", "1/32", Some(25), 35, 3),
            line("Monster A", "Item C", "1/512", Some(1), 1, 900),
            line("Monster A", "Item D", "Common", None, 5, 2),
        ]
    }

    fn page_b() -> Vec<Value> {
        vec![
            line("Monster B", "Item A", "Always", Some(1), 1, 1),
            line("Monster B", "Item E", "1/16", Some(50), 50, 40),
        ]
    }

    fn rows_of(lines_of: &[Value]) -> Vec<Row> {
        merge(&lines(lines_of).unwrap())
    }

    fn row<'a>(rows: &'a [Row], name: &str) -> &'a Row {
        rows.iter().find(|r| r.name == name).unwrap()
    }

    fn reply(rows: &[Value]) -> String {
        serde_json::json!({ "bucket": rows }).to_string()
    }

    struct Wiki {
        monsters: Vec<Value>,
        drops: Vec<Value>,
        asked: Vec<String>,
        fail_drops: bool,
    }

    impl Wiki {
        fn new() -> Self {
            Self {
                monsters: vec![
                    serde_json::json!({ "page_name": "Monster A", "id": ["101", "102"] }),
                    serde_json::json!({ "page_name": "Monster B", "id": ["201"] }),
                ],
                drops: [page_a(), page_b()].concat(),
                asked: Vec::new(),
                fail_drops: false,
            }
        }

        fn answer(&mut self, query: &str) -> Result<String, String> {
            self.asked.push(query.to_owned());
            let wanted = |key: &str, value: &str| query.contains(&format!("{{'{key}','{value}'}}"));
            if query.starts_with("bucket('infobox_monster')") {
                let rows: Vec<Value> = self
                    .monsters
                    .iter()
                    .filter(|row| ids_of(row).iter().any(|id| wanted("id", id)))
                    .cloned()
                    .collect();
                return Ok(reply(&rows));
            }
            if self.fail_drops {
                return Err("couldn't reach the wiki: timed out".into());
            }
            let rows: Vec<Value> = self
                .drops
                .iter()
                .filter(|row| wanted("page_name", row["page_name"].as_str().unwrap()))
                .cloned()
                .collect();
            Ok(reply(&rows))
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("loot-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn lines_of_one_item_are_one_row_with_the_biggest_stack() {
        let rows = rows_of(&page_a());
        assert_eq!(rows.len(), 4);
        let b = row(&rows, "Item B");
        assert_eq!((b.qty_low, b.qty_high, b.rarity.as_str()), (25, 35, "1/32"));
        assert_eq!(b.monsters, ["Monster A"]);
        let d = row(&rows, "Item D");
        assert_eq!((d.qty_low, d.qty_high), (1, 5));
    }

    #[test]
    fn noted_and_loose_drops_of_one_item_are_two_rows() {
        let noted = |item: &str, low: u64, high: u64| {
            let mut row = line("Monster A", item, "1/10", Some(low), high, 20);
            let mut drop: Value = serde_json::from_str(row["drop_json"].as_str().unwrap()).unwrap();
            drop["Drop Quantity"] = format!("{low}\u{2013}{high} (noted)").into();
            row["drop_json"] = drop.to_string().into();
            row
        };
        let rows = rows_of(&[
            line("Monster A", "Item A", "1/5", Some(1), 1, 20),
            noted("Item A", 5, 10),
            noted("Item B", 10, 20),
        ]);
        let found: Vec<_> = rows
            .iter()
            .map(|r| {
                (
                    r.id.as_str(),
                    r.name.as_str(),
                    r.noted,
                    r.qty_low,
                    r.qty_high,
                )
            })
            .collect();
        assert_eq!(
            found,
            [
                ("item_a", "Item A", false, 1, 1),
                ("item_a_noted_", "Item A (noted)", true, 5, 10),
                ("item_b", "Item B", true, 10, 20),
            ]
        );
        let prices = Prices::of(&[("Item A", Some(100)), ("Item B", Some(7))]);
        let worths: Vec<_> = rows.iter().map(|r| worth(r, Some(&prices))).collect();
        assert_eq!(worths, [Some(100), Some(750), Some(105)]);
    }

    #[test]
    fn an_item_two_monsters_drop_is_one_row_naming_both() {
        let rows = rows_of(&[page_a(), page_b()].concat());
        assert_eq!(rows.len(), 5);
        let a = row(&rows, "Item A");
        assert_eq!(a.monsters, ["Monster A", "Monster B"]);
        assert_eq!((a.qty_low, a.qty_high), (1, 2));
    }

    #[test]
    fn ids_in_any_order_share_a_file_and_other_lists_do_not() {
        assert_eq!(file_name(&[301, 8, 11]), file_name(&[11, 8, 301, 8]));
        assert_ne!(file_name(&[8, 11]), file_name(&[8, 11, 301]));
        let hash = Sha256::digest(b"8,11");
        let hex: String = hash[..8].iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(file_name(&[11, 8]), format!("{FORMAT}-8-{hex}.json"));
    }

    #[test]
    fn a_file_for_other_ids_is_not_cached() {
        let dir = temp_dir("mismatch");
        let table = Table {
            npcs: vec![8, 11],
            fetched: "2026-12-05".into(),
            rows: rows_of(&page_b()),
        };
        save(&dir, &table).unwrap();
        assert_eq!(cached(&dir, &[11, 8]), Some(table.clone()));
        let other = Table {
            npcs: vec![8, 12],
            ..table
        };
        std::fs::write(
            dir.join(file_name(&[8, 11])),
            serde_json::to_string(&other).unwrap(),
        )
        .unwrap();
        assert_eq!(cached(&dir, &[8, 11]), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_table_is_fetched_once_then_read_from_disk() {
        let dir = temp_dir("once");
        let mut wiki = Wiki::new();
        let table = table_in(
            &dir,
            &[201, 102, 101],
            &mut |q| wiki.answer(q),
            "2026-12-05",
        )
        .unwrap();
        assert_eq!(table.npcs, [101, 102, 201]);
        assert_eq!(table.fetched, "2026-12-05");
        assert_eq!(table.rows.len(), 5);
        assert_eq!(wiki.asked.len(), 2);
        assert!(wiki.asked[1].contains(".limit(5000).offset(0).run()"));
        let again = table_in(
            &dir,
            &[101, 102, 201],
            &mut |q| wiki.answer(q),
            "2026-12-06",
        )
        .unwrap();
        assert_eq!(again, table);
        assert_eq!(wiki.asked.len(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn several_ids_on_one_page_and_unknown_ids() {
        let monsters = Wiki::new().monsters;
        assert_eq!(
            pages(&[201, 102, 101], &monsters).unwrap(),
            ["Monster A", "Monster B"]
        );
        assert_eq!(
            pages(&[101, 999_999], &monsters).unwrap_err(),
            "NPC 999999 has no page on the wiki"
        );
    }

    #[test]
    fn a_page_without_drops_fails_the_table() {
        let mut wiki = Wiki::new();
        wiki.drops = page_a();
        let error = fetch_table(&[101, 201], &mut |q| wiki.answer(q), "2026-12-05").unwrap_err();
        assert_eq!(error, "the wiki lists no drops for Monster B");
    }

    #[test]
    fn a_failed_update_leaves_the_old_file() {
        let dir = temp_dir("failed-update");
        let mut wiki = Wiki::new();
        let old = update_in(&dir, &[201], &mut |q| wiki.answer(q), "2026-12-01").unwrap();
        wiki.fail_drops = true;
        let error = update_in(&dir, &[201], &mut |q| wiki.answer(q), "2026-12-05").unwrap_err();
        assert!(error.contains("timed out"));
        assert_eq!(cached(&dir, &[201]), Some(old));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rows_page_past_the_limit() {
        let mut offsets = Vec::new();
        let rows = all_rows(
            &mut |query| {
                let offset: usize = query
                    .split(".offset(")
                    .nth(1)
                    .and_then(|rest| rest.split(')').next())
                    .unwrap()
                    .parse()
                    .unwrap();
                offsets.push(offset);
                let count = if offset == 0 { PAGE } else { 3 };
                let page: Vec<Value> = (offset..offset + count)
                    .map(|n| line("Monster A", &format!("Item {n}"), "1/2", Some(1), 1, 5))
                    .collect();
                Ok(reply(&page))
            },
            "bucket('dropsline')",
        )
        .unwrap();
        assert_eq!(rows.len(), PAGE + 3);
        assert_eq!(offsets, [0, PAGE]);
    }

    #[test]
    fn paging_gives_up_past_max_pages() {
        let mut asked = 0;
        let error = all_rows(
            &mut |_| {
                asked += 1;
                let page: Vec<Value> = (0..PAGE)
                    .map(|n| line("Monster A", &format!("Item {n}"), "1/2", Some(1), 1, 5))
                    .collect();
                Ok(reply(&page))
            },
            "bucket('dropsline')",
        )
        .unwrap_err();
        assert_eq!(asked, MAX_PAGES);
        assert!(error.contains("runs past"));
    }

    #[test]
    fn page_names_are_quoted_for_the_query() {
        assert_eq!(
            any_of(
                "page_name",
                &["Monster's page".into(), "Back\\slash".into()]
            ),
            "bucket.Or({'page_name','Monster\\'s page'},{'page_name','Back\\\\slash'})"
        );
    }

    #[test]
    fn variants_the_wiki_lists_apart_are_the_item_the_client_names() {
        let rows = rows_of(&[
            line("Monster A", "Item A#Old", "Always", Some(1), 1, 1),
            line("Monster A", "Item A", "1/64", Some(1), 1, 1),
        ]);
        assert_eq!(rows.len(), 1);
        assert_eq!(
            (rows[0].name.as_str(), rows[0].id.as_str()),
            ("Item A", "item_a")
        );
    }

    fn above(row: &Row, prices: Option<&Prices>, worth: u64) -> bool {
        let field = serde_json::json!({
            "npc": 1,
            "columns": [{ "id": "leave" }, { "id": "take" }],
            "default": { "worth": worth, "above": "take", "below": "leave" }
        });
        let spec = injector::form::LootTable::parse(&field).unwrap();
        column(row, prices, &spec) == spec.above
    }

    #[test]
    fn untradeable_items_take_and_tradeable_ones_use_the_ge_or_high_alch() {
        let rows = rows_of(&[page_a(), page_b()].concat());
        let prices = Prices::of(&[
            ("Item B", Some(4_000)),
            ("Item C", None),
            ("Item E", Some(10)),
        ]);
        let untradeable = row(&rows, "Item A");
        assert_eq!(worth(untradeable, Some(&prices)), None);
        assert!(above(untradeable, Some(&prices), u64::MAX));
        assert_eq!(worth(untradeable, None), Some(2));
        let mut b = row(&rows, "Item B").clone();
        assert_eq!(worth(&b, Some(&prices)), Some(120_000));
        assert!(above(&b, Some(&prices), 100_000));
        (b.qty_low, b.qty_high) = (10, 20);
        assert!(!above(&b, Some(&prices), 100_000));
        let untraded = row(&rows, "Item C");
        assert_eq!(worth(untraded, Some(&prices)), Some(900));
        assert_eq!(worth(row(&rows, "Item E"), Some(&prices)), Some(500));
    }

    #[test]
    fn offline_uses_the_wikis_drop_value() {
        let rows = rows_of(&page_b());
        let e = row(&rows, "Item E");
        assert_eq!(worth(e, None), Some(2_000));
        assert!(above(e, None, 2_000));
        assert!(!above(e, None, 2_001));
    }

    #[test]
    fn custom_items_join_the_wiki_rows() {
        let rows = with_items(&rows_of(&page_b()), &["item e".into(), "Item Z".into()]);
        assert_eq!(rows.len(), 3);
        assert_eq!(row(&rows, "item e").monsters, ["Monster B"]);
        let z = row(&rows, "Item Z");
        assert!(z.is_custom() && above(z, None, u64::MAX));
    }

    #[test]
    fn prices_come_from_the_item_list_and_latest_trades() {
        let prices = Prices::parse(
            r#"[{"id":7,"name":"Item A"},{"id":9,"name":"Item B"},{"id":11,"name":"Item C"}]"#,
            r#"{"data":{"7":{"high":200,"low":180},"9":{"high":null,"low":90}}}"#,
        )
        .unwrap();
        assert_eq!(prices.price("item a"), Some(190));
        assert_eq!(prices.price("Item B"), Some(90));
        assert!(prices.tradeable("Item C") && prices.price("Item C").is_none());
        assert!(!prices.tradeable("Item D"));
    }

    #[test]
    fn dates_read_well() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(1_796_485_155), "2026-12-05");
        assert_eq!(date(951_782_400), "2000-02-29");
    }
}
