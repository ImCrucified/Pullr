//! GameBanana API client and SQLite response cache.
use crate::games::game_def;
use crate::models::{
    err, CmdResult, GameId, GbCharacter, GbFile, GbMember, GbModDetail, GbModSummary, GbPage,
};
use crate::state::AppState;
use futures_util::{stream, StreamExt};
use reqwest::Url;
use rusqlite::{params, OptionalExtension};
use serde_json::Value;
use std::time::Duration;
use tauri::State;

const API: &str = "https://gamebanana.com/apiv11";
const PAGE_SIZE: u32 = 24;

fn endpoint(path: &str) -> CmdResult<Url> {
    Url::parse(&format!("{API}/{path}")).map_err(err)
}

pub(crate) async fn get_json(state: &AppState, url: Url, ttl_secs: i64) -> CmdResult<Value> {
    let key = url.as_str();
    let cached = state
        .db()
        .query_row(
            "SELECT body, fetched_at FROM gb_cache WHERE url = ?1",
            [key],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
        )
        .optional()
        .map_err(err)?
        .and_then(|(body, time)| {
            serde_json::from_str::<Value>(&body)
                .ok()
                .map(|value| (value, time))
        });
    if let Some((value, time)) = &cached {
        if chrono::Utc::now().timestamp().saturating_sub(*time) < ttl_secs {
            return Ok(value.clone());
        }
    }

    let mut delays = [1, 3].into_iter();
    let error = loop {
        let error = match state.http.get(url.clone()).send().await {
            Ok(response) if response.status().is_success() => match response.bytes().await {
                Ok(body) => {
                    let value: Value = serde_json::from_slice(&body)
                        .map_err(|e| format!("GameBanana вернул некорректный JSON: {e}"))?;
                    state
                        .db()
                        .execute(
                            "INSERT INTO gb_cache (url, body, fetched_at) VALUES (?1, ?2, ?3)
                             ON CONFLICT(url) DO UPDATE SET body=excluded.body, fetched_at=excluded.fetched_at",
                            params![key, value.to_string(), chrono::Utc::now().timestamp()],
                        )
                        .map_err(err)?;
                    return Ok(value);
                }
                Err(error) => err(error),
            },
            Ok(response) => {
                let status = response.status();
                if status.as_u16() != 429 && !status.is_server_error() {
                    return Err(format!("GameBanana вернул ошибку HTTP {status}"));
                }
                format!("HTTP {status}")
            }
            Err(error) => err(error),
        };

        let Some(delay) = delays.next() else {
            break error;
        };
        tokio::time::sleep(Duration::from_secs(delay)).await;
    };
    cached
        .map(|(value, _)| value)
        .ok_or_else(|| format!("GameBanana недоступен: {error}"))
}

fn string(value: &Value) -> Option<&str> {
    value.as_str().filter(|s| !s.trim().is_empty())
}

fn number(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

fn date(value: &Value) -> i64 {
    value
        .as_i64()
        .or_else(|| value.as_str()?.parse().ok())
        .unwrap_or_default()
}

fn flag(value: &Value) -> bool {
    value
        .as_bool()
        .or_else(|| value.as_str()?.parse().ok())
        .unwrap_or(number(value) == Some(1))
}

fn records(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn category_id(value: &Value) -> Option<u64> {
    number(&value["_idRow"]).or_else(|| {
        string(&value["_sUrl"])
            .or_else(|| string(&value["_sProfileUrl"]))?
            .trim_end_matches('/')
            .rsplit('/')
            .next()?
            .parse()
            .ok()
    })
}

fn preview_images(value: &Value) -> &[Value] {
    records(&value["_aPreviewMedia"]["_aImages"])
}

fn image_url(value: &Value, sizes: &[&str]) -> Option<String> {
    let base = string(&value["_sBaseUrl"])?;
    let file = sizes.iter().find_map(|size| string(&value[*size]))?;
    Some(format!(
        "{}/{}",
        base.trim_end_matches('/'),
        file.trim_start_matches('/')
    ))
}

fn summary(value: &Value) -> Option<GbModSummary> {
    let id = number(&value["_idRow"])?;
    // Mod/Index returns the leaf (character) as _aSubCategory and the generic
    // group (e.g. "Character Skins") as _aRootCategory, so prefer the leaf.
    let category_keys = [
        "_aSubCategory",
        "_aCategory",
        "_aRootCategory",
        "_aSuperCategory",
    ];
    let category = category_keys
        .into_iter()
        .map(|key| &value[key])
        .find(|row| category_id(row).is_some() || string(&row["_sName"]).is_some())
        .unwrap_or(&Value::Null);
    let added = date(&value["_tsDateAdded"]);
    let modified = date(&value["_tsDateModified"]);
    let submitter = &value["_aSubmitter"];
    Some(GbModSummary {
        id,
        name: string(&value["_sName"])
            .map(str::to_owned)
            .unwrap_or_else(|| format!("Мод #{id}")),
        author: string(&submitter["_sName"]).map(str::to_owned),
        author_id: number(&submitter["_idRow"]),
        author_avatar: string(&submitter["_sAvatarUrl"])
            .or_else(|| string(&submitter["_sAvi"]))
            .map(str::to_owned),
        thumbnail: preview_images(value)
            .first()
            .and_then(|image| image_url(image, &["_sFile530", "_sFile220", "_sFile"])),
        category_id: category_id(category),
        category_name: string(&category["_sName"]).map(str::to_owned),
        downloads: number(&value["_nDownloadCount"]).unwrap_or_default(),
        likes: number(&value["_nLikeCount"]).unwrap_or_default(),
        views: number(&value["_nViewCount"]).unwrap_or_default(),
        date_added: added,
        date_modified: if modified == 0 { added } else { modified },
        nsfw: flag(&value["_bHasContentRatings"])
            || flag(&value["_bIsNsfw"])
            || string(&value["_sInitialVisibility"]).is_some_and(|s| {
                let s = s.to_ascii_lowercase();
                s == "hide" || s.contains("nsfw") || s.contains("adult") || s.contains("sensitive")
            }),
        url: string(&value["_sProfileUrl"])
            .map(str::to_owned)
            .unwrap_or_else(|| format!("https://gamebanana.com/mods/{id}")),
    })
}

async fn mod_download_count(state: &AppState, id: u64) -> CmdResult<Option<u64>> {
    let mut url = endpoint(&format!("Mod/{id}"))?;
    url.query_pairs_mut().append_pair("_csvProperties", "_nDownloadCount");
    let value = get_json(state, url, 600).await?;
    Ok(number(&value["_nDownloadCount"]))
}

async fn list_mods(
    state: &AppState,
    game: GameId,
    page: u32,
    sort: &str,
    category: Option<u64>,
    query: Option<&str>,
    submitter: Option<u64>,
) -> CmdResult<GbPage> {
    let game_id = game_def(game).gb_game_id.to_string();
    let page = page.max(1);
    let query = query.map(str::trim).filter(|query| !query.is_empty());
    // "relevance" is not an Index sort: it is the ranking of the site-wide search
    // (Util/Search/Results, fixed 15 per page). It has no category filter, so with a
    // category selected we fall back to Index + name filter.
    let use_search =
        sort == "relevance" && query.is_some() && category.is_none() && submitter.is_none();
    let mut url;
    if use_search {
        url = endpoint("Util/Search/Results")?;
        url.query_pairs_mut()
            .append_pair("_sModelName", "Mod")
            .append_pair("_sSearchString", query.unwrap_or_default())
            .append_pair("_idGameRow", &game_id)
            .append_pair("_sOrder", "best_match")
            .append_pair("_nPage", &page.to_string());
    } else {
        url = endpoint("Mod/Index")?;
        let sort = match sort {
            "updated" => "Generic_LatestUpdated",
            "popular" => "Generic_MostDownloaded",
            "likes" => "Generic_MostLiked",
            "views" => "Generic_MostViewed",
            "comments" => "Generic_MostCommented",
            _ => "Generic_Newest",
        };
        let mut params = url.query_pairs_mut();
        params
            .append_pair("_nPage", &page.to_string())
            .append_pair("_nPerpage", &PAGE_SIZE.to_string())
            .append_pair("_aFilters[Generic_Game]", &game_id)
            .append_pair("_sSort", sort);
        if let Some(category) = category {
            params.append_pair("_aFilters[Generic_Category]", &category.to_string());
        }
        if let Some(submitter) = submitter {
            params.append_pair("_aFilters[Generic_Submitter]", &submitter.to_string());
        }
        if let Some(query) = query {
            params.append_pair("_aFilters[Generic_Name]", &format!("contains,{query}"));
        }
    }
    let value = get_json(state, url, 600).await?;
    // Index applies the requested sort before pagination, but omits download counts.
    // Fetch just the missing property and preserve the order returned by Index.
    let entries: Vec<_> = records(&value["_aRecords"])
        .iter()
        .filter_map(|row| Some((summary(row)?, number(&row["_nDownloadCount"]))))
        .collect();
    let mods: Vec<_> = stream::iter(entries)
        .map(|(mut entry, downloads)| async move {
            if downloads.is_none() {
                match mod_download_count(state, entry.id).await {
                    Ok(Some(count)) => entry.downloads = count,
                    Ok(None) => {}
                    Err(error) => log::debug!("GameBanana downloads for {}: {error}", entry.id),
                }
            }
            entry
        })
        .buffered(6)
        .collect()
        .await;
    let metadata = &value["_aMetadata"];
    Ok(GbPage {
        total: number(&metadata["_nRecordCount"]).unwrap_or(mods.len() as u64),
        page,
        per_page: number(&metadata["_nPerpage"])
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(PAGE_SIZE),
        is_complete: metadata
            .get("_bIsComplete")
            .map(flag)
            .unwrap_or(mods.len() < PAGE_SIZE as usize),
        records: mods,
    })
}

pub async fn search(state: &AppState, game: GameId, query: &str) -> CmdResult<Vec<GbModSummary>> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let mut url = endpoint("Util/Search/Results")?;
    url.query_pairs_mut()
        .append_pair("_sModelName", "Mod")
        .append_pair("_sSearchString", query)
        .append_pair("_idGameRow", &game_def(game).gb_game_id.to_string())
        .append_pair("_nPage", "1")
        .append_pair("_nPerpage", "10");
    let value = get_json(state, url, 600).await?;
    Ok(records(&value["_aRecords"])
        .iter()
        .filter_map(|row| summary(row))
        .take(10)
        .collect())
}

fn category_rows(value: &Value) -> &[Value] {
    if let Some(rows) = value.as_array().or_else(|| value["_aRecords"].as_array()) {
        rows
    } else if string(&value["_sName"]).is_some() {
        std::slice::from_ref(value)
    } else {
        &[]
    }
}

fn item_count(value: &Value) -> u64 {
    number(&value["_nItemCount"])
        .or_else(|| number(&value["_nSubmissionCount"]))
        .unwrap_or_default()
}

async fn categories(state: &AppState, scope: &str, id: u64) -> CmdResult<Value> {
    let mut url = endpoint("Mod/Categories")?;
    url.query_pairs_mut()
        .append_pair(scope, &id.to_string())
        .append_pair("_sSort", "a_to_z")
        .append_pair("_bShowEmpty", "true");
    get_json(state, url, 6 * 60 * 60).await
}

fn is_character_category(name: &str) -> bool {
    name.bytes().any(|byte| byte.is_ascii_alphabetic())
        && !matches!(
            name.trim().to_ascii_lowercase().as_str(),
            "other" | "other/misc" | "other/misc (skins)" | "misc" | "ui" | "hud"
                | "weapon" | "weapons" | "panel" | "panels" | "w-engines"
                | "light cones" | "effects" | "audio" | "tools" | "npc" | "npcs"
                | "enemies" | "maps"
        )
}

pub async fn characters(state: &AppState, game: GameId) -> CmdResult<Vec<GbCharacter>> {
    let roots = categories(state, "_idGameRow", game_def(game).gb_game_id).await?;
    let Some((_, _, root_id)) = category_rows(&roots)
        .iter()
        .filter_map(|row| {
            let name = string(&row["_sName"])?.to_ascii_lowercase();
            let priority = if name.contains("skins") && name.contains("character") {
                2
            } else if name == "skins" {
                1
            } else {
                return None;
            };
            Some((priority, item_count(row), category_id(row)?))
        })
        .max()
    else {
        return Ok(Vec::new());
    };
    let mut children = categories(state, "_idCategoryRow", root_id).await?;
    // Some games group playable characters below Skins/Characters or Skins/Operators.
    let group = category_rows(&children).iter().find(|row| {
        string(&row["_sName"]).is_some_and(|s| {
            s.eq_ignore_ascii_case("characters") || s.eq_ignore_ascii_case("operators")
        }) && number(&row["_nCategoryCount"]) != Some(0)
    });
    if let Some(id) = group.and_then(category_id) {
        children = categories(state, "_idCategoryRow", id).await?;
    }
    let mut result: Vec<_> = category_rows(&children)
        .iter()
        .filter_map(|row| {
            let name = string(&row["_sName"]).filter(|name| is_character_category(name))?;
            Some(GbCharacter {
                category_id: category_id(row)?,
                name: name.to_owned(),
                icon_url: string(&row["_sIconUrl"])
                    .or_else(|| string(&row["_sIcon"]))
                    .map(str::to_owned),
                item_count: item_count(row),
            })
        })
        .collect();
    result.sort_by_cached_key(|row| row.name.to_lowercase());
    Ok(result)
}

async fn profile(state: &AppState, gb_id: u64) -> CmdResult<Value> {
    get_json(state, endpoint(&format!("Mod/{gb_id}/ProfilePage"))?, 300).await
}

pub async fn game_of(state: &AppState, gb_id: u64) -> CmdResult<GameId> {
    let value = profile(state, gb_id).await?;
    let game_id = number(&value["_aGame"]["_idRow"]);
    GameId::ALL
        .into_iter()
        .find(|&game| Some(game_def(game).gb_game_id) == game_id)
        .ok_or_else(|| format!("Мод #{gb_id} относится к неподдерживаемой игре"))
}

fn file(value: &Value) -> Option<GbFile> {
    Some(GbFile {
        id: number(&value["_idRow"])?,
        filename: string(&value["_sFile"])?.to_owned(),
        download_url: string(&value["_sDownloadUrl"])?.to_owned(),
        size: number(&value["_nFilesize"]).unwrap_or_default(),
        description: string(&value["_sDescription"]).map(str::to_owned),
        date_added: date(&value["_tsDateAdded"]),
        download_count: number(&value["_nDownloadCount"]).unwrap_or_default(),
    })
}

pub async fn fetch_detail(state: &AppState, gb_id: u64) -> CmdResult<GbModDetail> {
    let value = profile(state, gb_id).await?;
    let summary = summary(&value)
        .ok_or_else(|| format!("Не удалось прочитать данные мода #{gb_id}"))?;
    let remote_updates = if value["_aUpdates"].is_null() && flag(&value["_bHasUpdates"]) {
        get_json(state, endpoint(&format!("Mod/{gb_id}/Updates"))?, 300)
            .await
            .ok()
    } else {
        None
    };
    let updates = remote_updates
        .as_ref()
        .map(|updates| &updates["_aRecords"])
        .unwrap_or(&value["_aUpdates"]);
    let mut updates: Vec<_> = records(updates)
        .iter()
        .filter_map(|update| {
            let text = string(update)
                .or_else(|| string(&update["_sTitle"]))
                .or_else(|| string(&update["_sName"]))
                .or_else(|| string(&update["_sVersion"]))?;
            let changes = records(&update["_aChangeLog"])
                .iter()
                .filter_map(|change| string(&change["text"]))
                .collect::<Vec<_>>()
                .join("\n");
            let entry = if changes.is_empty() {
                text.to_owned()
            } else {
                format!("{text}\n{changes}")
            };
            Some((date(&update["_tsDateAdded"]), entry))
        })
        .collect();
    updates.sort_by_key(|(date, _)| std::cmp::Reverse(*date));
    let tags = records(&value["_aTags"])
        .iter()
        .filter_map(|tag| {
            if let (Some(title), Some(value)) = (string(&tag["_sTitle"]), string(&tag["_sValue"])) {
                return Some(format!("{title} — {value}"));
            }
            string(tag)
                .or_else(|| string(&tag["_sName"]))
                .or_else(|| string(&tag["_sTag"]))
                .map(str::to_owned)
        })
        .collect();
    Ok(GbModDetail {
        summary,
        description_html: string(&value["_sText"]).unwrap_or_default().into(),
        images: preview_images(&value)
            .iter()
            .filter_map(|image| image_url(image, &["_sFile"]))
            .collect(),
        files: records(&value["_aFiles"]).iter().filter_map(file).collect(),
        changelog: updates.into_iter().map(|(_, text)| text).collect(),
        tags,
    })
}

/// sort: "new" | "updated" | "popular" | "likes" | "views" | "comments" | "relevance"
/// `author_id`: only mods uploaded by this GameBanana member.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn gb_list_mods(
    state: State<'_, AppState>,
    game: GameId,
    page: u32,
    sort: String,
    category_id: Option<u64>,
    search: Option<String>,
    author_id: Option<u64>,
) -> CmdResult<GbPage> {
    list_mods(&state, game, page, &sort, category_id, search.as_deref(), author_id).await
}

fn member(id: u64, value: &Value) -> GbMember {
    GbMember {
        id,
        name: string(&value["_sName"])
            .map(str::to_owned)
            .unwrap_or_else(|| format!("Автор #{id}")),
        title: string(&value["_sUserTitle"]).map(str::to_owned),
        avatar: string(&value["_sHdAvatarUrl"])
            .or_else(|| string(&value["_sAvatarUrl"]))
            .map(str::to_owned),
        banner: string(&value["_sUpicUrl"]).map(str::to_owned),
        profile_url: string(&value["_sProfileUrl"])
            .map(str::to_owned)
            .unwrap_or_else(|| format!("https://gamebanana.com/members/{id}")),
        join_date: Some(date(&value["_tsJoinDate"])).filter(|&ts| ts > 0),
        subscribers: number(&value["_nSubscriberCount"]).unwrap_or_default(),
        online: flag(&value["_bIsOnline"]),
    }
}

/// Public profile of a GameBanana member (mod author).
#[tauri::command]
pub async fn gb_member(state: State<'_, AppState>, member_id: u64) -> CmdResult<GbMember> {
    let value = get_json(&state, endpoint(&format!("Member/{member_id}/ProfilePage"))?, 60 * 60).await?;
    Ok(member(member_id, &value))
}

#[tauri::command]
pub async fn gb_characters(
    state: State<'_, AppState>,
    game: GameId,
) -> CmdResult<Vec<GbCharacter>> {
    characters(&state, game).await
}

#[tauri::command]
pub async fn gb_mod_detail(state: State<'_, AppState>, gb_id: u64) -> CmdResult<GbModDetail> {
    fetch_detail(&state, gb_id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excludes_generic_and_non_latin_categories() {
        for name in [
            "武器和面板", " 123 ", "Other", " other/MISC ", "MISC", "UI", "hud", "Weapons",
            "weapon", "Panel", "W-Engines", "Light Cones", "Effects", "Audio", "Tools",
            "NPC", "NPCs", "Enemies", "Maps",
        ] {
            assert!(!is_character_category(name), "{name}");
        }
        for name in ["Ellen Joe", "Dan Heng • Imbibitor Lunae", "Bangboo", "Other Ellen"] {
            assert!(is_character_category(name), "{name}");
        }
    }

    #[tokio::test]
    #[ignore = "требуется доступ к GameBanana"]
    async fn gb_live() {
        let temp = tempfile::tempdir().expect("временная папка");
        let state = AppState::new(temp.path().to_owned()).expect("состояние приложения");
        let results = futures_util::future::join_all(GameId::ALL.into_iter().map(|game| {
            let state = &state;
            async move {
                let (page, chars) = tokio::join!(
                    list_mods(state, game, 1, "new", None, None, None),
                    characters(state, game),
                );
                println!(
                    "{}: моды {:?}, персонажи {:?}",
                    game.as_str(),
                    page.as_ref().map(|p| p.records.len()),
                    chars.as_ref().map(Vec::len)
                );
                (page, chars)
            }
        }))
        .await;
        for (page, chars) in results {
            assert!(!page.expect("страница модов").records.is_empty());
            assert!(!chars.expect("категории персонажей").is_empty());
        }
    }

    #[tokio::test]
    #[ignore = "требуется доступ к GameBanana"]
    async fn character_downloads_are_populated_in_api_sort_order() {
        let temp = tempfile::tempdir().unwrap();
        let state = AppState::new(temp.path().to_owned()).unwrap();
        let belle_category = 30334;
        let page = list_mods(&state, GameId::Zzz, 1, "popular", Some(belle_category), None, None)
            .await
            .unwrap();
        assert!(page.records.len() >= 2);
        assert!(page.records.iter().all(|entry| entry.downloads > 0));
        assert!(page.records.windows(2).all(|pair| pair[0].downloads >= pair[1].downloads));
    }
}
