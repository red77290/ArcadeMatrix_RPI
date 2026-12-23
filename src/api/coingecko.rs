use crate::api::{CryptoProvider, PriceHistory, Timeframe};
use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};
use tracing::info;

const MAX_SYMBOL_ID_CACHE: usize = 128;

static SYMBOL_TO_ID_CACHE: OnceLock<RwLock<HashMap<String, String>>> = OnceLock::new();

fn id_cache() -> &'static RwLock<HashMap<String, String>> {
    SYMBOL_TO_ID_CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

#[derive(Debug, Clone)]
pub struct MarketQuoteData {
    pub price: f64,
    pub change_24h: f64,
    pub image_url: Option<String>,
    pub market_cap_rank: Option<u32>,
    pub coin_id: Option<String>,
}

pub struct CoinGeckoProvider;

impl CoinGeckoProvider {
    pub fn resolve_cached_id(symbol: &str) -> Option<String> {
        let key = symbol.trim().to_uppercase();
        if key.is_empty() {
            return None;
        }
        id_cache()
            .read()
            .ok()
            .and_then(|map| map.get(&key).cloned())
    }

    pub fn cache_symbol_id(symbol: &str, coin_id: &str) {
        let key = symbol.trim().to_uppercase();
        let val = coin_id.trim().to_lowercase();
        if key.is_empty() || val.is_empty() {
            return;
        }
        if let Ok(mut map) = id_cache().write() {
            if !map.contains_key(&key) && map.len() >= MAX_SYMBOL_ID_CACHE {
                if let Some(evict_key) = map.keys().next().cloned() {
                    map.remove(&evict_key);
                }
            }
            map.insert(key, val);
        }
    }

    #[cfg(test)]
    pub fn clear_id_cache() {
        if let Ok(mut map) = id_cache().write() {
            map.clear();
        }
    }

    /// Batch-fetches quotes (with market-cap rank and icon URLs) for arbitrary tickers
    /// and/or free-text CoinGecko IDs (e.g. `XNO`, `KAS`, `TAO`, `zelcash`, `ergo`)
    /// without any hardcoded coin table.
    pub fn fetch_quotes_batch(
        &self,
        symbols: &[String],
        currency: &str,
    ) -> HashMap<String, MarketQuoteData> {
        let mut out: HashMap<String, MarketQuoteData> = HashMap::new();
        if symbols.is_empty() {
            return out;
        }

        let client = crate::core::memory::fast_http_client();
        let vs_curr = {
            let c = currency.trim().to_lowercase();
            if c.is_empty() {
                "usd".to_string()
            } else {
                c
            }
        };

        let mut unique_upper: Vec<String> = Vec::with_capacity(symbols.len());
        for s in symbols {
            let u = s.trim().to_uppercase();
            if !u.is_empty() && !unique_upper.contains(&u) {
                unique_upper.push(u);
            }
        }
        if unique_upper.is_empty() {
            return out;
        }

        let joined_symbols = unique_upper
            .iter()
            .map(|s| s.to_lowercase())
            .collect::<Vec<_>>()
            .join(",");

        let mut rate_limited = false;

        // Pass 1: Batch query by ticker symbols (/coins/markets?symbols=...)
        let cg_url = format!(
            "https://api.coingecko.com/api/v3/coins/markets?vs_currency={}&symbols={}",
            vs_curr, joined_symbols
        );
        match client.get(&cg_url).send() {
            Ok(res) => {
                let status = res.status();
                if status.as_u16() == 429 {
                    rate_limited = true;
                    tracing::warn!("[CoinGecko Batch] HTTP 429 rate limited");
                } else if status.is_success() {
                    if let Ok(json) = res.json::<serde_json::Value>() {
                        let parsed = Self::parse_primary_batch(&json);
                        for (sym, data) in parsed {
                            if let Some(ref cid) = data.coin_id {
                                Self::cache_symbol_id(&sym, cid);
                            }
                            out.insert(sym, data);
                        }
                    }
                } else {
                    tracing::warn!(
                        "[CoinGecko Batch] HTTP {} for {}",
                        status.as_u16(),
                        joined_symbols
                    );
                }
            }
            Err(_) => {
                tracing::warn!(
                    "[CoinGecko Batch] Request failed for {} (network/DNS/TLS?)",
                    joined_symbols
                );
            }
        }

        if rate_limited {
            return out;
        }

        // Pass 2: Query missing items by CoinGecko IDs (cached IDs or direct IDs like zelcash/ergo/nano)
        let missing: Vec<String> = unique_upper
            .iter()
            .filter(|s| !out.contains_key(*s))
            .cloned()
            .collect();

        if !missing.is_empty() {
            let mut id_to_requested: HashMap<String, String> = HashMap::new();
            let mut candidate_ids: Vec<String> = Vec::new();
            for sym in &missing {
                let cid = Self::resolve_cached_id(sym).unwrap_or_else(|| sym.to_lowercase());
                if !cid.is_empty() && !id_to_requested.contains_key(&cid) {
                    id_to_requested.insert(cid.clone(), sym.clone());
                    candidate_ids.push(cid);
                }
            }

            if !candidate_ids.is_empty() {
                let joined_ids = candidate_ids.join(",");
                let ids_url = format!(
                    "https://api.coingecko.com/api/v3/coins/markets?vs_currency={}&ids={}",
                    vs_curr, joined_ids
                );
                if let Ok(res) = client.get(&ids_url).send() {
                    let status = res.status();
                    if status.as_u16() == 429 {
                        rate_limited = true;
                        tracing::warn!("[CoinGecko IDs] HTTP 429 rate limited");
                    } else if status.is_success() {
                        if let Ok(json) = res.json::<serde_json::Value>() {
                            let parsed = Self::parse_primary_batch_by_ids(&json, &id_to_requested);
                            for (req_key, data) in parsed {
                                if let Some(ref cid) = data.coin_id {
                                    Self::cache_symbol_id(&req_key, cid);
                                }
                                out.entry(req_key).or_insert(data);
                            }
                        }
                    }
                }

                // Pass 3 (lightweight fallback): /simple/price for any still-missing IDs
                if !rate_limited {
                    let still_missing: Vec<(String, String)> = missing
                        .iter()
                        .filter(|s| !out.contains_key(*s))
                        .map(|s| {
                            let cid =
                                Self::resolve_cached_id(s).unwrap_or_else(|| s.to_lowercase());
                            (s.clone(), cid)
                        })
                        .filter(|(_, cid)| !cid.is_empty())
                        .collect();

                    if !still_missing.is_empty() {
                        let simple_ids = still_missing
                            .iter()
                            .map(|(_, cid)| cid.as_str())
                            .collect::<Vec<_>>()
                            .join(",");
                        let simple_url = format!(
                            "https://api.coingecko.com/api/v3/simple/price?ids={}&vs_currencies={}&include_24hr_change=true",
                            simple_ids, vs_curr
                        );
                        if let Ok(res) = client.get(&simple_url).send() {
                            if res.status().is_success() {
                                if let Ok(json) = res.json::<serde_json::Value>() {
                                    for (sym, cid) in &still_missing {
                                        if let Some((price, change)) =
                                            Self::parse_simple(&json, cid, &vs_curr)
                                        {
                                            Self::cache_symbol_id(sym, cid);
                                            out.insert(
                                                sym.clone(),
                                                MarketQuoteData {
                                                    price,
                                                    change_24h: change,
                                                    image_url: None,
                                                    market_cap_rank: None,
                                                    coin_id: Some(cid.clone()),
                                                },
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        out
    }

    pub fn parse_primary(json: &serde_json::Value) -> Option<(f64, f64, Option<String>)> {
        let arr = json.as_array()?;
        let coin = arr.first()?;
        let price = coin["current_price"].as_f64().unwrap_or(0.0);
        let change = coin["price_change_percentage_24h"].as_f64().unwrap_or(0.0);
        let image = coin["image"].as_str().map(|s| s.to_string());
        if price > 0.0 {
            if let (Some(sym), Some(cid)) = (coin["symbol"].as_str(), coin["id"].as_str()) {
                Self::cache_symbol_id(sym, cid);
            }
            Some((price, change, image))
        } else {
            None
        }
    }

    pub fn parse_primary_batch(json: &serde_json::Value) -> HashMap<String, MarketQuoteData> {
        let mut out = HashMap::new();
        let Some(arr) = json.as_array() else {
            return out;
        };
        for coin in arr {
            let Some(sym_raw) = coin["symbol"].as_str() else {
                continue;
            };
            let sym = sym_raw.trim().to_uppercase();
            if sym.is_empty() || out.contains_key(&sym) {
                // CoinGecko returns coins ordered by market_cap_desc; never overwrite top-ranked match.
                continue;
            }
            let price = coin["current_price"].as_f64().unwrap_or(0.0);
            if price <= 0.0 {
                continue;
            }
            let change_24h = coin["price_change_percentage_24h"].as_f64().unwrap_or(0.0);
            let image_url = coin["image"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string());
            let market_cap_rank = coin["market_cap_rank"]
                .as_u64()
                .and_then(|r| u32::try_from(r).ok());
            let coin_id = coin["id"]
                .as_str()
                .map(|s| s.trim().to_lowercase())
                .filter(|s| !s.is_empty());

            out.insert(
                sym,
                MarketQuoteData {
                    price,
                    change_24h,
                    image_url,
                    market_cap_rank,
                    coin_id,
                },
            );
        }
        out
    }

    pub fn parse_primary_batch_by_ids(
        json: &serde_json::Value,
        id_to_requested: &HashMap<String, String>,
    ) -> HashMap<String, MarketQuoteData> {
        let mut out = HashMap::new();
        let Some(arr) = json.as_array() else {
            return out;
        };
        for coin in arr {
            let Some(cid_raw) = coin["id"].as_str() else {
                continue;
            };
            let cid = cid_raw.trim().to_lowercase();
            if cid.is_empty() {
                continue;
            }
            let price = coin["current_price"].as_f64().unwrap_or(0.0);
            if price <= 0.0 {
                continue;
            }
            let change_24h = coin["price_change_percentage_24h"].as_f64().unwrap_or(0.0);
            let image_url = coin["image"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string());
            let market_cap_rank = coin["market_cap_rank"]
                .as_u64()
                .and_then(|r| u32::try_from(r).ok());

            if let Some(sym) = coin["symbol"].as_str() {
                Self::cache_symbol_id(sym, &cid);
            }

            let target_key = id_to_requested
                .get(&cid)
                .cloned()
                .unwrap_or_else(|| cid.to_uppercase());
            out.entry(target_key).or_insert(MarketQuoteData {
                price,
                change_24h,
                image_url,
                market_cap_rank,
                coin_id: Some(cid),
            });
        }
        out
    }

    pub fn parse_coin_id(json: &serde_json::Value, symbol: &str) -> Option<String> {
        let arr = json.as_array()?;
        let target = symbol.trim().to_uppercase();
        let mut first_id: Option<String> = None;
        for coin in arr {
            let Some(cid) = coin["id"]
                .as_str()
                .map(|s| s.trim().to_lowercase())
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            if first_id.is_none() {
                first_id = Some(cid.clone());
            }
            if let Some(sym) = coin["symbol"].as_str() {
                if !target.is_empty() && sym.trim().to_uppercase() == target {
                    return Some(cid);
                }
            }
        }
        first_id
    }

    pub fn parse_simple(
        json: &serde_json::Value,
        coin_id: &str,
        vs_curr: &str,
    ) -> Option<(f64, f64)> {
        if let Some(coin) = json.get(coin_id) {
            let curr = vs_curr.to_lowercase();
            let change_key = format!("{}_24h_change", curr);
            let price = coin
                .get(&curr)
                .and_then(|v| v.as_f64())
                .or_else(|| coin.get("usd").and_then(|v| v.as_f64()))
                .unwrap_or(0.0);
            let change = coin
                .get(&change_key)
                .and_then(|v| v.as_f64())
                .or_else(|| coin.get("usd_24h_change").and_then(|v| v.as_f64()))
                .unwrap_or(0.0);
            if price > 0.0 {
                return Some((price, change));
            }
        }
        None
    }

    pub fn parse_market_chart(json: &serde_json::Value) -> Option<PriceHistory> {
        if let Some(prices_arr) = json["prices"].as_array() {
            let mut raw_points = Vec::with_capacity(prices_arr.len());
            for item in prices_arr {
                if let Some(p) = item.get(1).and_then(|v| v.as_f64()) {
                    if p > 0.0 {
                        raw_points.push(p);
                    }
                }
            }
            return PriceHistory::from_raw(&raw_points);
        }
        None
    }
}

impl CryptoProvider for CoinGeckoProvider {
    fn fetch_quote(&self, symbol: &str) -> Option<(f64, f64, Option<String>)> {
        self.fetch_quote_currency(symbol, "USD")
    }

    fn fetch_quote_currency(
        &self,
        symbol: &str,
        currency: &str,
    ) -> Option<(f64, f64, Option<String>)> {
        let key = symbol.trim().to_uppercase();
        if key.is_empty() {
            return None;
        }
        let batch = self.fetch_quotes_batch(std::slice::from_ref(&key), currency);
        if let Some(q) = batch.get(&key) {
            info!(
                "[CoinGecko] Quote for {} ({}): {:.4} ({:.2}%)",
                symbol, currency, q.price, q.change_24h
            );
            return Some((q.price, q.change_24h, q.image_url.clone()));
        }
        None
    }

    fn fetch_history(&self, symbol: &str, tf: Timeframe) -> Option<PriceHistory> {
        self.fetch_history_currency(symbol, tf, "USD")
    }

    fn fetch_history_currency(
        &self,
        symbol: &str,
        tf: Timeframe,
        currency: &str,
    ) -> Option<PriceHistory> {
        let client = crate::core::memory::fast_http_client();
        let upper = symbol.trim().to_uppercase();
        let lower = symbol.trim().to_lowercase();
        if upper.is_empty() {
            return None;
        }
        let vs_curr = currency.trim().to_lowercase();

        // Dynamically resolve CoinGecko ID from cache or a 1-shot lookup (no hardcoded coin table).
        let coin_id = match Self::resolve_cached_id(&upper) {
            Some(cached) => cached,
            None => {
                let lookup_url = format!(
                    "https://api.coingecko.com/api/v3/coins/markets?vs_currency=usd&symbols={}&per_page=1",
                    lower
                );
                let mut resolved: Option<String> = None;
                if let Ok(res) = client.get(&lookup_url).send() {
                    if res.status().as_u16() == 429 {
                        tracing::warn!(
                            "[CoinGecko] History ID lookup HTTP 429 rate limited for {}",
                            symbol
                        );
                        return None;
                    }
                    if res.status().is_success() {
                        if let Ok(json) = res.json::<serde_json::Value>() {
                            resolved = Self::parse_coin_id(&json, &upper);
                        }
                    }
                }
                if let Some(id) = resolved {
                    Self::cache_symbol_id(&upper, &id);
                    id
                } else {
                    // Fallback to raw lowercased token so direct CoinGecko IDs (zelcash, ergo, nano) work.
                    lower
                }
            }
        };

        let days = match tf {
            Timeframe::Hourly => "1",
            Timeframe::Daily => "1",
            Timeframe::Weekly => "7",
            Timeframe::Monthly => "30",
        };

        let url = format!(
            "https://api.coingecko.com/api/v3/coins/{}/market_chart?vs_currency={}&days={}",
            coin_id, vs_curr, days
        );

        if let Ok(res) = client.get(&url).send() {
            if res.status().is_success() {
                if let Ok(json) = res.json::<serde_json::Value>() {
                    if let Some(hist) = Self::parse_market_chart(&json) {
                        Self::cache_symbol_id(&upper, &coin_id);
                        info!(
                            "[CoinGecko] Fetched {} history points for {} ({:?})",
                            hist.points.len(),
                            symbol,
                            tf
                        );
                        return Some(hist);
                    }
                }
            } else {
                tracing::warn!(
                    "[CoinGecko] History HTTP {} for {} (id={})",
                    res.status().as_u16(),
                    symbol,
                    coin_id
                );
            }
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_parse_primary() {
        let payload = json!([{"id": "bitcoin", "symbol": "btc", "current_price": 61234.56, "price_change_percentage_24h": 2.45, "image": "http://img"}]);
        let (price, change, img) = CoinGeckoProvider::parse_primary(&payload).unwrap();
        assert_eq!(price, 61234.56);
        assert_eq!(change, 2.45);
        assert_eq!(img.unwrap(), "http://img");
        assert_eq!(
            CoinGeckoProvider::resolve_cached_id("BTC").as_deref(),
            Some("bitcoin")
        );
    }

    #[test]
    fn test_parse_primary_batch_preserves_top_market_cap_and_rank() {
        let payload = json!([
            {"id": "nano", "symbol": "xno", "current_price": 0.85, "price_change_percentage_24h": 3.1, "image": "https://img/xno.png", "market_cap_rank": 528},
            {"id": "fake-xno-copy", "symbol": "xno", "current_price": 0.0001, "price_change_percentage_24h": -90.0, "image": "https://img/fake.png", "market_cap_rank": 9999}
        ]);
        let map = CoinGeckoProvider::parse_primary_batch(&payload);
        let xno = map.get("XNO").expect("XNO should be parsed");
        assert_eq!(xno.price, 0.85);
        assert_eq!(xno.market_cap_rank, Some(528));
        assert_eq!(xno.coin_id.as_deref(), Some("nano"));
        assert_eq!(xno.image_url.as_deref(), Some("https://img/xno.png"));
    }

    #[test]
    fn test_parse_primary_batch_by_ids_free_text_coingecko_ids() {
        let payload = json!([
            {"id": "zelcash", "symbol": "flux", "current_price": 0.55, "price_change_percentage_24h": 1.2, "image": "https://img/flux.png", "market_cap_rank": 350}
        ]);
        let mut id_map = HashMap::new();
        id_map.insert("zelcash".to_string(), "ZELCASH".to_string());
        let quotes = CoinGeckoProvider::parse_primary_batch_by_ids(&payload, &id_map);
        let z = quotes.get("ZELCASH").expect("ZELCASH should resolve");
        assert_eq!(z.price, 0.55);
        assert_eq!(z.image_url.as_deref(), Some("https://img/flux.png"));
        assert_eq!(
            CoinGeckoProvider::resolve_cached_id("FLUX").as_deref(),
            Some("zelcash")
        );
    }

    #[test]
    fn test_parse_coin_id_lookup() {
        let payload = json!([{"id": "kaspa", "symbol": "kas"}]);
        assert_eq!(
            CoinGeckoProvider::parse_coin_id(&payload, "KAS").as_deref(),
            Some("kaspa")
        );
        assert_eq!(CoinGeckoProvider::parse_coin_id(&json!([]), "ERG"), None);
    }

    #[test]
    fn test_parse_simple() {
        let payload = json!({"ergo": {"usd": 1.23, "usd_24h_change": -5.12}});
        let (price, change) = CoinGeckoProvider::parse_simple(&payload, "ergo", "usd").unwrap();
        assert_eq!(price, 1.23);
        assert_eq!(change, -5.12);
    }

    #[test]
    fn test_parse_market_chart() {
        let payload = json!({
            "prices": [
                [1610000000000u64, 100.0],
                [1610003600000u64, 105.5],
                [1610007200000u64, 98.2]
            ]
        });
        let hist = CoinGeckoProvider::parse_market_chart(&payload).unwrap();
        assert_eq!(hist.points.len(), 3);
        assert_eq!(hist.min, 98.2);
        assert_eq!(hist.max, 105.5);
    }
}
